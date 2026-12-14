use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde::Serialize;

use super::journals::{self, Journal};
use super::notifications;
use crate::models::User;

const SCREENABLE: [&str; 2] = ["submitted", "under_screening"];
const EDITOR_ROLES: [&str; 4] = [
    "managing_editor",
    "editor_in_chief",
    "associate_editor",
    "language_editor",
];

#[derive(db::FromRow, Serialize)]
struct ManuscriptEntry {
    id: i64,
    title: String,
    status: String,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct Manuscript {
    id: i64,
    title: String,
    pub(super) status: String,
    authors: String,
    summary: String,
    keywords: String,
    pub(super) has_manuscript: bool,
}

#[laravel::query]
pub struct EditorialFilters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Screening {
    #[validate(required, min_value(0), max_value(100))]
    plagiarism_score: f64,
    #[validate(required, min_value(0), max_value(100))]
    grammar_score: f64,
    #[validate(required, min_length(10))]
    scope_assessment: String,
    #[validate(required, min_length(10))]
    initial_screening_notes: String,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<EditorialFilters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editing_journal(&user, &request).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = journal_manuscripts(journal.id);
    let total = query.count().await?;
    let manuscripts: Vec<ManuscriptEntry> = query
        .select(["id", "title", "status"])
        .order_by(col("id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "EditorialQueue",
        props! {
            journal => journal, manuscripts => manuscripts, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editing_journal(&user, &request).await?;
    let manuscript = manuscript(journal.id, id).await?;
    let can_screen = SCREENABLE.contains(&manuscript.status.as_str());
    Ok(inertia::render(
        "EditorialManuscript",
        props! {
            journal => journal, manuscript => manuscript, canScreen => can_screen,
        },
    ))
}

pub async fn download(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = editing_journal(&user, &request).await?;
    let path = journal_manuscripts(journal.id)
        .filter(col("id").eq(id) & col("manuscript_path").is_not_null())
        .value::<String>("manuscript_path")
        .await?
        .or_abort(404)?;
    Ok(storage::download(&path)?.name(super::submissions::download_name(&path)))
}

pub async fn screen(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editing_journal(&user, &request).await?;
    let manuscript = manuscript(journal.id, id).await?;
    if !SCREENABLE.contains(&manuscript.status.as_str()) {
        return Err(laravel::abort(409));
    }
    Ok(inertia::render(
        "Screening",
        props! { journal => journal, manuscript => manuscript },
    ))
}

pub async fn store_screening(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Screening>,
) -> laravel::Result<Redirect> {
    let journal = editing_journal(&user, form.request()).await?;
    let manuscript = manuscript(journal.id, id).await?;
    if !SCREENABLE.contains(&manuscript.status.as_str()) {
        return Err(laravel::abort(409));
    }

    let plagiarism = (form.plagiarism_score * 100.0).round() / 100.0;
    let grammar = (form.grammar_score * 100.0).round() / 100.0;
    let status = if plagiarism <= 30.0 && grammar >= 60.0 {
        "under_review"
    } else {
        "rejected"
    };
    let now = laravel::now().timestamp();
    db::transaction(async |_| {
        let rows = journal_manuscripts(journal.id)
            .filter(col("id").eq(id) & col("status").is_in(SCREENABLE))
            .update(values! {
                plagiarism_score: plagiarism, grammar_score: grammar,
                scope_assessment: &form.scope_assessment, initial_screening_notes: &form.initial_screening_notes,
                status: status, screened_by: user.id, screened_at: now, updated_at: now,
            })
            .await?;
        if rows == 0 {
            return Err(laravel::abort(409));
        }
        let message = if status == "under_review" {
            "Initial screening passed for"
        } else {
            "Initial screening ended in rejection for"
        };
        notifications::to_author(journal.id, id, "status_change", "Screening completed", message).await
    })
    .await?;

    Ok(Redirect::to(format!("/editor/manuscripts/{id}")))
}

pub(super) async fn editing_journal(user: &User, request: &Request) -> laravel::Result<Journal> {
    let journal = journals::current(request).await?.or_abort(404)?;
    if user.role == "super_admin" {
        return Ok(journal);
    }

    let can_edit = memberships(journal.id)
        .filter(col("user_id").eq(user.id))
        .exists()
        .await?;
    if !can_edit {
        return Err(laravel::abort(403));
    }

    Ok(journal)
}

pub(super) fn memberships(journal: i64) -> db::Builder {
    db::table("journal_user")
        .filter(col("journal_id").eq(journal) & col("is_active").eq(true) & col("role").is_in(EDITOR_ROLES))
}

pub(super) async fn manuscript(journal_id: i64, id: i64) -> laravel::Result<Manuscript> {
    journal_manuscripts(journal_id)
        .filter(col("id").eq(id))
        .select(["id", "title", "status", "authors", "keywords"])
        .add_select([
            col("abstract").alias("summary"),
            db::raw!("NULLIF(manuscript_path, '') IS NOT NULL").alias("has_manuscript"),
        ])
        .first()
        .await?
        .or_abort(404)
}

fn journal_manuscripts(journal_id: i64) -> db::Builder {
    db::table("manuscripts").filter(col("journal_id").eq(journal_id))
}
