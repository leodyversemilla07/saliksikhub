use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::{
    Timestamp,
    civil::{Date, Time},
};
use serde::Serialize;

use super::{editorial, journals, member_admin, notifications};
use crate::models::User;

const ASSIGNABLE: [&str; 4] = [
    "under_review",
    "awaiting_reviewer_selection",
    "awaiting_reviewer_assignment",
    "in_review",
];
const ACTIVE: [&str; 2] = ["accepted", "in_progress"];

#[derive(db::FromRow, Serialize)]
struct ReviewEntry {
    id: i64,
    title: String,
    status: String,
    review_round: i32,
    due_date: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
struct Review {
    id: i64,
    title: String,
    status: String,
    review_round: i32,
    due_date: Option<Timestamp>,
    extension_requested: bool,
    summary: String,
    recommendation: Option<String>,
    author_comments: Option<String>,
    confidential_comments: Option<String>,
    quality_rating: Option<i32>,
    originality_rating: Option<i32>,
    methodology_rating: Option<i32>,
    significance_rating: Option<i32>,
    has_manuscript: bool,
    has_annotation: bool,
}

#[derive(db::FromRow, Serialize)]
struct Reviewer {
    id: i64,
    name: String,
}

#[derive(db::FromRow, Serialize)]
struct EditorialReview {
    id: i64,
    name: String,
    status: String,
    review_round: i32,
    recommendation: Option<String>,
    author_comments: Option<String>,
    confidential_comments: Option<String>,
    due_date: Option<Timestamp>,
    extension_reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Assignment {
    #[validate(required, min_items(1), max_items(20))]
    reviewer_ids: Vec<i64>,
    #[validate(required, min_value(1), max_value(100))]
    review_round: i32,
    due_date: Date,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decline {
    #[validate(max_length(1000))]
    reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Extension {
    new_due_date: Date,
    #[validate(required, min_length(20), max_length(500))]
    reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Report {
    #[validate(required, one_of("accept", "minor_revision", "major_revision", "reject"))]
    recommendation: String,
    #[validate(required, min_length(100))]
    author_comments: String,
    confidential_comments: Option<String>,
    #[validate(required, min_value(1), max_value(10))]
    quality_rating: i32,
    #[validate(required, min_value(1), max_value(10))]
    originality_rating: i32,
    #[validate(required, min_value(1), max_value(10))]
    methodology_rating: i32,
    #[validate(required, min_value(1), max_value(10))]
    significance_rating: i32,
    #[validate(mimes("pdf"), max_kilobytes(10240))]
    annotated_file: Option<UploadedFile>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Draft {
    #[validate(one_of("accept", "minor_revision", "major_revision", "reject"))]
    recommendation: Option<String>,
    author_comments: Option<String>,
    confidential_comments: Option<String>,
    #[validate(min_value(1), max_value(10))]
    quality_rating: Option<i32>,
    #[validate(min_value(1), max_value(10))]
    originality_rating: Option<i32>,
    #[validate(min_value(1), max_value(10))]
    methodology_rating: Option<i32>,
    #[validate(min_value(1), max_value(10))]
    significance_rating: Option<i32>,
}

#[laravel::query]
pub struct ReviewFilters {
    page: Option<u64>,
}

pub async fn assignments(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    let can_assign = ASSIGNABLE.contains(&manuscript.status.as_str());
    let reviewers: Vec<Reviewer> = eligible_reviewers(journal.id, id).order_by("u.name").get().await?;
    let reviews: Vec<EditorialReview> = db::table("reviews as r")
        .join("users as u", col("u.id").eq(col("r.reviewer_id")))
        .filter(col("r.manuscript_id").eq(id) & col("r.deleted_at").is_null())
        .select([
            "r.id",
            "u.name",
            "r.status",
            "r.review_round",
            "r.recommendation",
            "r.author_comments",
            "r.confidential_comments",
            "r.due_date",
            "r.extension_reason",
        ])
        .order_by(col("r.review_round").desc())
        .order_by("r.id")
        .get()
        .await?;
    Ok(inertia::render(
        "ReviewAssignments",
        props! {
            journal => journal, manuscript => manuscript, reviewers => reviewers, reviews => reviews, canAssign => can_assign,
        },
    ))
}

pub async fn assign(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Assignment>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    editorial::manuscript(journal.id, id).await?;
    let due = future_due_date(form.due_date, "due_date")?;
    let now = laravel::now().timestamp();
    let mut reviewers = form.reviewer_ids.clone();
    reviewers.sort_unstable();
    reviewers.dedup();
    db::transaction(async |_| {
        let updated = db::table("manuscripts")
            .filter(col("id").eq(id) & col("journal_id").eq(journal.id) & col("status").is_in(ASSIGNABLE))
            .update(values! { status: "in_review", updated_at: now })
            .await?;
        if updated == 0 {
            return Err(laravel::abort(409));
        }
        let allowed = eligible_reviewers(journal.id, id)
            .filter(col("u.id").is_in(&reviewers))
            .count()
            .await?;
        if allowed != reviewers.len() as u64 {
            laravel::validation::invalid!(reviewer_ids => "Every reviewer must be an active member of this journal and cannot be the submitting author.");
        }
        for reviewer in reviewers {
            let inserted = db::table("reviews")
                .insert_or_ignore(values! {
                    manuscript_id: id, reviewer_id: reviewer, review_round: form.review_round,
                    due_date: due, invitation_sent_at: now, created_at: now, updated_at: now,
                })
                .await?;
            if inserted != 0 {
                let review_id: i64 = db::table("reviews").filter(col("manuscript_id").eq(id)
                    & col("reviewer_id").eq(reviewer) & col("review_round").eq(form.review_round))
                    .value("id").await?.or_abort(404)?;
                let title = db::table("manuscripts").filter(col("id").eq(id)).value::<String>("title").await?.or_abort(404)?;
                let message = format!("You were invited to review “{title}”.");
                notifications::to_user(reviewer, journal.id, "review_invitation", "Peer review invitation",
                    &message, &format!("/reviewer/reviews/{review_id}")).await?;
            }
        }
        Ok(())
    })
    .await?;
    Ok(Redirect::to(format!("/editor/manuscripts/{id}/reviews")))
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<ReviewFilters>,
    request: Request,
) -> laravel::Result<Page> {
    listing(user, filters, request, false).await
}

pub async fn history(
    user: Authenticated<User>,
    Query(filters): Query<ReviewFilters>,
    request: Request,
) -> laravel::Result<Page> {
    listing(user, filters, request, true).await
}

async fn listing(
    user: Authenticated<User>,
    filters: ReviewFilters,
    request: Request,
    history: bool,
) -> laravel::Result<Page> {
    let journal = reviewer_journal(&user, &request).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let terminal = col("r.status").is_in(["completed", "declined"]);
    let reviews = owned(journal.id, user.id).filter(if history { terminal } else { !terminal });
    let total = reviews.count().await?;
    let reviews: Vec<ReviewEntry> = reviews
        .select(["r.id", "m.title", "r.status", "r.review_round", "r.due_date"])
        .order_by(col("r.id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "Reviews",
        props! {
            journal => journal, reviews => reviews, history => history, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = reviewer_journal(&user, &request).await?;
    let review: Review = review_query(journal.id, user.id, id)
        .select([
            "r.id",
            "m.title",
            "r.status",
            "r.review_round",
            "r.due_date",
            "r.extension_requested",
            "r.recommendation",
            "r.author_comments",
            "r.confidential_comments",
            "r.quality_rating",
            "r.originality_rating",
            "r.methodology_rating",
            "r.significance_rating",
        ])
        .add_select([
            col("m.abstract").alias("summary"),
            db::raw!("m.manuscript_path IS NOT NULL").alias("has_manuscript"),
            db::raw!("r.annotated_file_path IS NOT NULL").alias("has_annotation"),
        ])
        .first()
        .await?
        .or_abort(404)?;
    Ok(inertia::render(
        "Review",
        props! { journal => journal, review => review },
    ))
}

pub async fn accept(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Redirect> {
    let journal = reviewer_journal(&user, &request).await?;
    let query = update_query(journal.id, user.id, id).await?;
    let now = laravel::now().timestamp();
    ensure_updated(
        query
            .filter(col("status").eq("invited"))
            .update(values! {
                status: "accepted", invitation_response: "accepted", response_date: now, updated_at: now,
            })
            .await?,
    )?;
    Ok(review_redirect(id))
}

pub async fn decline(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Decline>,
) -> laravel::Result<Redirect> {
    let journal = reviewer_journal(&user, form.request()).await?;
    let query = update_query(journal.id, user.id, id).await?;
    let now = laravel::now().timestamp();
    ensure_updated(
        query
            .filter(col("status").is_in(["invited", "accepted"]))
            .update(values! {
                status: "declined", invitation_response: "declined", response_date: now,
                decline_reason: form.reason.as_deref(), updated_at: now,
            })
            .await?,
    )?;
    Ok(Redirect::to("/reviewer/reviews"))
}

pub async fn draft(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Draft>,
) -> laravel::Result<Redirect> {
    let journal = reviewer_journal(&user, form.request()).await?;
    let query = update_query(journal.id, user.id, id).await?;
    ensure_updated(query.filter(col("status").is_in(ACTIVE)).update(values! {
        status: "in_progress", recommendation: form.recommendation.as_deref(),
        author_comments: form.author_comments.as_deref(), confidential_comments: form.confidential_comments.as_deref(),
        quality_rating: form.quality_rating, originality_rating: form.originality_rating,
        methodology_rating: form.methodology_rating, significance_rating: form.significance_rating,
        updated_at: laravel::now().timestamp(),
    }).await?)?;
    Ok(review_redirect(id))
}

pub async fn extension(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Extension>,
) -> laravel::Result<Redirect> {
    let journal = reviewer_journal(&user, form.request()).await?;
    let due = future_due_date(form.new_due_date, "new_due_date")?;
    let query = update_query(journal.id, user.id, id).await?;
    db::transaction(async |_| {
        ensure_updated(
            query
                .filter(col("status").is_in(ACTIVE))
                .update(values! {
                    due_date: due, extension_requested: true, extension_reason: &form.reason,
                    updated_at: laravel::now().timestamp(),
                })
                .await?,
        )?;
        let manuscript = review_query(journal.id, user.id, id)
            .value::<i64>("m.id")
            .await?
            .or_abort(404)?;
        notifications::to_editors(
            journal.id,
            manuscript,
            user.id,
            "review_extension",
            "Review extension requested",
            "A reviewer requested more time for",
        )
        .await
    })
    .await?;
    Ok(review_redirect(id))
}

pub async fn submit(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Report>,
) -> laravel::Result<Redirect> {
    let journal = reviewer_journal(&user, form.request()).await?;
    let query = update_query(journal.id, user.id, id)
        .await?
        .filter(col("status").is_in(ACTIVE));
    if !query.exists().await? {
        return Err(laravel::abort(409));
    }
    let annotation = match &form.annotated_file {
        Some(file) => Some(file.store("reviews/annotated").await?),
        None => None,
    };
    let now = laravel::now().timestamp();
    let submitted = db::transaction(async |_| {
        let updated = query
            .update(values! {
                status: "completed", recommendation: &form.recommendation,
                author_comments: &form.author_comments, confidential_comments: form.confidential_comments.as_deref(),
                quality_rating: form.quality_rating, originality_rating: form.originality_rating,
                methodology_rating: form.methodology_rating, significance_rating: form.significance_rating,
                annotated_file_path: annotation.as_deref(), review_submitted_at: now, updated_at: now,
            })
            .await?;
        ensure_updated(updated)?;
        let manuscript = review_query(journal.id, user.id, id)
            .value::<i64>("m.id")
            .await?
            .or_abort(404)?;
        notifications::to_editors(
            journal.id,
            manuscript,
            user.id,
            "review_submitted",
            "Peer review submitted",
            "A completed peer review is available for",
        )
        .await
    })
    .await;
    if let Err(error) = submitted {
        if let Some(path) = annotation {
            if let Err(cleanup_error) = storage::delete(&path).await {
                tracing::error!(?cleanup_error, "failed to remove an unrecorded review attachment");
            }
        }
        return Err(error);
    }
    Ok(Redirect::to("/reviewer/reviews/history"))
}

pub async fn download(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = reviewer_journal(&user, &request).await?;
    let path = review_query(journal.id, user.id, id)
        .filter(
            col("r.status").is_in(["accepted", "in_progress", "completed"]) & col("m.manuscript_path").is_not_null(),
        )
        .value::<String>("m.manuscript_path")
        .await?
        .or_abort(404)?;
    Ok(storage::download(&path)?.name(super::submissions::download_name(&path)))
}

fn eligible_reviewers(journal_id: i64, manuscript_id: i64) -> db::Builder {
    let submitter = db::table("manuscripts")
        .filter(col("id").eq(manuscript_id))
        .select(["user_id"]);
    db::table("users as u")
        .join("journal_user as membership", col("membership.user_id").eq(col("u.id")))
        .filter(
            col("membership.journal_id").eq(journal_id)
                & col("membership.role").eq("reviewer")
                & col("membership.is_active").eq(true)
                & col("u.email_verified_at").is_not_null()
                & col("u.id").ne(submitter),
        )
        .select(["u.id", "u.name"])
}

async fn reviewer_journal(user: &User, request: &Request) -> laravel::Result<journals::Journal> {
    let journal = journals::current(request).await?.or_abort(404)?;
    if !member_admin::can_review(user, journal.id).await? {
        return Err(laravel::abort(403));
    }
    Ok(journal)
}

fn owned(journal_id: i64, user_id: u64) -> db::Builder {
    db::table("reviews as r")
        .join("manuscripts as m", col("m.id").eq(col("r.manuscript_id")))
        .filter(col("r.reviewer_id").eq(user_id) & col("m.journal_id").eq(journal_id) & col("r.deleted_at").is_null())
}

fn review_query(journal_id: i64, user_id: u64, id: i64) -> db::Builder {
    owned(journal_id, user_id).filter(col("r.id").eq(id))
}

async fn update_query(journal_id: i64, user_id: u64, id: i64) -> laravel::Result<db::Builder> {
    if !review_query(journal_id, user_id, id).exists().await? {
        return Err(laravel::abort(404));
    }
    let manuscripts = db::table("manuscripts")
        .filter(col("journal_id").eq(journal_id))
        .select(["id"]);
    Ok(db::table("reviews").filter(
        col("id").eq(id)
            & col("reviewer_id").eq(user_id)
            & col("deleted_at").is_null()
            & col("manuscript_id").is_in(manuscripts),
    ))
}

fn future_due_date(date: Date, field: &str) -> laravel::Result<Timestamp> {
    if date <= laravel::now().date() {
        let mut errors = laravel::validation::InvalidInput::new();
        errors.add(field, "Choose a date after today.");
        return Err(errors.into());
    }
    Ok(date.to_datetime(Time::MAX).in_tz("UTC")?.timestamp())
}

fn ensure_updated(rows: u64) -> laravel::Result<()> {
    if rows == 0 {
        return Err(laravel::abort(409));
    }
    Ok(())
}

fn review_redirect(id: i64) -> Redirect {
    Redirect::to(format!("/reviewer/reviews/{id}"))
}
