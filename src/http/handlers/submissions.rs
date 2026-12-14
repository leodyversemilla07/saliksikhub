use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::str::Str;
use laravel::time::Timestamp;
use serde::Serialize;

use super::{decisions, journals, notifications, reviews::rounds};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Submission {
    id: i64,
    title: String,
    status: String,
    submission_date: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
struct SubmissionDetail {
    id: i64,
    title: String,
    status: String,
    authors: String,
    summary: String,
    keywords: String,
    submission_date: Option<Timestamp>,
    has_manuscript: bool,
}

#[derive(db::FromRow, Serialize)]
struct OpenReviewer {
    review_id: i64,
    name: String,
    review_round: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewSubmission {
    #[validate(required, min_length(10), max_length(255))]
    title: String,
    #[validate(required, min_length(3))]
    authors: String,
    #[validate(required, min_length(100))]
    abstract_text: String,
    #[validate(required, min_length(3))]
    keywords: String,
    #[validate(required, mimes("docx"), max_kilobytes(10240))]
    manuscript: UploadedFile,
}

#[laravel::query]
pub struct SubmissionFilters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Revision {
    #[validate(required, min_length(10))]
    revision_comments: String,
    #[validate(required, mimes("pdf"), max_kilobytes(10240))]
    revised_manuscript: UploadedFile,
}

const REVISION_REQUIRED: [&str; 2] = ["minor_revision_required", "major_revision_required"];

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<SubmissionFilters>,
    request: Request,
) -> laravel::Result<Page> {
    require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = owned(journal.id, user.id);
    let total = query.count().await?;
    let submissions: Vec<Submission> = query
        .select(["id", "title", "status", "submission_date"])
        .order_by(col("id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "Submissions",
        props! {
            journal => journal, submissions => submissions, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn create(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    Ok(inertia::render("NewSubmission", props! { journal => journal }))
}

pub async fn store(
    user: Authenticated<User>,
    form: laravel::validation::ValidRequest<NewSubmission>,
) -> laravel::Result<Redirect> {
    require_author(&user)?;
    let journal = journals::current(form.request()).await?.or_abort(404)?;
    let path = form.manuscript.store(format!("manuscripts/{}", user.id)).await?;
    let now = laravel::now().timestamp();
    let suffix = laravel::str::ulid().to_string().to_lowercase();
    let title_slug: String = form.title.slug().chars().take(200).collect();
    let result = db::transaction(async |_| {
        let id = db::table("manuscripts")
            .insert_get_id(
                values! {
                    user_id: user.id, journal_id: journal.id, title: &form.title,
                    slug: format!("{title_slug}-{suffix}"), authors: &form.authors,
                    "abstract": &form.abstract_text, keywords: &form.keywords, status: "submitted",
                    manuscript_path: &path, submission_date: now, created_at: now, updated_at: now,
                },
                "id",
            )
            .await?;
        notifications::to_editors(
            journal.id,
            id,
            user.id,
            "submission",
            "New manuscript",
            "A new submission is ready for screening for",
        )
        .await?;
        Ok(id)
    })
    .await;

    match result {
        Ok(id) => Ok(Redirect::to(format!("/author/manuscripts/{id}"))),
        Err(error) => {
            if let Err(cleanup_error) = storage::delete(&path).await {
                tracing::error!(error = ?cleanup_error, "failed to remove an unrecorded manuscript upload");
            }
            Err(error)
        }
    }
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let submission: SubmissionDetail = owned(journal.id, user.id)
        .filter(col("id").eq(id))
        .select(["id", "title", "status", "authors", "keywords", "submission_date"])
        .add_select([
            col("abstract").alias("summary"),
            db::raw!("manuscript_path IS NOT NULL").alias("has_manuscript"),
        ])
        .first()
        .await?
        .or_abort(404)?;
    let decision: Option<decisions::Decision> = decisions::finalized(id).first().await?;
    let open_reviewers: Vec<OpenReviewer> = db::table("reviews as r")
        .join(
            "review_rounds as rr",
            col("rr.manuscript_id").eq(col("r.manuscript_id")) & col("rr.number").eq(col("r.review_round")),
        )
        .join("users as u", col("u.id").eq(col("r.reviewer_id")))
        .filter(col("r.manuscript_id").eq(id) & col("r.deleted_at").is_null() & col("r.status").eq("completed"))
        .filter(col("rr.review_mode").eq("open") & col("rr.closed_at").is_not_null())
        .select(["u.name", "r.review_round"])
        .add_select([col("r.id").alias("review_id")])
        .order_by("r.review_round")
        .order_by("u.name")
        .get()
        .await?;
    let can_revise = REVISION_REQUIRED.contains(&submission.status.as_str());
    let fees = crate::payments::available(id, &submission.status).await?;
    Ok(inertia::render(
        "Submission",
        props! {
            journal => journal, submission => submission, decision => decision, canRevise => can_revise, fees => fees,
            openReviewers => open_reviewers,
        },
    ))
}

pub async fn download(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<FileResponse> {
    require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let path = owned(journal.id, user.id)
        .filter(col("id").eq(id) & col("manuscript_path").is_not_null())
        .value::<String>("manuscript_path")
        .await?
        .or_abort(404)?;
    Ok(storage::download(&path)?.name(download_name(&path)))
}

pub(super) fn require_author(user: &User) -> laravel::Result<()> {
    if user.role != "author" {
        return Err(laravel::abort(403));
    }
    Ok(())
}

pub(super) fn owned(journal_id: i64, author_id: u64) -> db::Builder {
    db::table("manuscripts").filter(col("journal_id").eq(journal_id) & col("user_id").eq(author_id))
}

pub(super) fn download_name(path: &str) -> &'static str {
    if path.to_ascii_lowercase().ends_with(".pdf") {
        "manuscript.pdf"
    } else {
        "manuscript.docx"
    }
}

pub async fn revise(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let manuscript: Submission = owned(journal.id, user.id)
        .filter(col("id").eq(id))
        .select(["id", "title", "status", "submission_date"])
        .first()
        .await?
        .or_abort(404)?;
    if !REVISION_REQUIRED.contains(&manuscript.status.as_str()) {
        return Err(laravel::abort(409));
    }
    let decision: Option<decisions::Decision> = decisions::finalized(id).first().await?;
    Ok(inertia::render(
        "Revision",
        props! { journal => journal, manuscript => manuscript, decision => decision },
    ))
}

#[derive(db::FromRow)]
struct PreviousRevision {
    status: String,
    manuscript_path: Option<String>,
}

pub async fn store_revision(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Revision>,
) -> laravel::Result<Redirect> {
    require_author(&user)?;
    let journal = journals::current(form.request()).await?.or_abort(404)?;
    let target = owned(journal.id, user.id).filter(col("id").eq(id));
    let previous: PreviousRevision = target
        .clone()
        .select(["status", "manuscript_path"])
        .first()
        .await?
        .or_abort(404)?;
    if !REVISION_REQUIRED.contains(&previous.status.as_str()) {
        return Err(laravel::abort(409));
    }
    let path = form
        .revised_manuscript
        .store(format!("manuscripts/{}", user.id))
        .await?;
    let result = db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let rows = target
            .filter(col("status").eq(&previous.status))
            .update(values! {
                manuscript_path: &path, status: "revision_submitted", revised_at: now, updated_at: now,
            })
            .await?;
        if rows == 0 {
            return Err(laravel::abort(409));
        }
        rounds::close(id, now).await?;
        let version = db::table("manuscript_revisions")
            .filter(col("manuscript_id").eq(id))
            .max::<i32>("version")
            .await?
            .unwrap_or_default()
            + 1;
        db::table("manuscript_revisions")
            .insert(values! {
                manuscript_id: id, user_id: user.id, version: version, previous_status: &previous.status,
                manuscript_path: previous.manuscript_path.as_deref(), comments: &form.revision_comments,
                submitted_at: now, created_at: now, updated_at: now,
            })
            .await?;
        notifications::to_editors(
            journal.id,
            id,
            user.id,
            "revision_submitted",
            "Revision submitted",
            "The author submitted a revision for",
        )
        .await?;
        Ok(())
    })
    .await;
    if let Err(error) = result {
        if let Err(cleanup_error) = storage::delete(&path).await {
            tracing::error!(error = ?cleanup_error, "failed to remove an unrecorded revision");
        }
        return Err(error);
    }
    Ok(Redirect::to(format!("/author/manuscripts/{id}")))
}
