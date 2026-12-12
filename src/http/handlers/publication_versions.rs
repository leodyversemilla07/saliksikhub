use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{editorial, galleys, notifications};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Version {
    id: i64,
    version_major: i64,
    version_minor: i64,
    status: String,
    version_stage: String,
    title: Option<String>,
    summary: Option<String>,
    keywords: Option<String>,
    date_published: Option<Date>,
}

#[derive(db::FromRow)]
struct PublicationState {
    current_publication_id: Option<i64>,
    final_pdf_path: Option<String>,
    page_range: Option<String>,
}

#[derive(db::FromRow)]
struct Snapshot {
    title: Option<String>,
    summary: Option<String>,
    keywords: Option<String>,
    date_published: Option<Date>,
    pages: Option<String>,
    final_pdf_path: Option<String>,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Metadata {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required, max_length(50_000))]
    summary: String,
    #[validate(required, max_length(4000))]
    keywords: String,
}

pub async fn index(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let item = editorial::manuscript(journal.id, id).await?;
    let (status, current): (String, Option<i64>) = publication_workspace(journal.id, id)
        .select(["status", "current_publication_id"])
        .first()
        .await?
        .or_abort(404)?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = versions(id).filter(col("deleted_at").is_null());
    let total = query.clone().count().await?;
    let entries: Vec<Version> = ordered(query)
        .select([
            "id",
            "version_major",
            "version_minor",
            "status",
            "version_stage",
            "title",
            "keywords",
            "date_published",
        ])
        .add_select([col("abstract").alias("summary")])
        .for_page(page, 20)
        .get()
        .await?;
    let galleys = galleys::editor_pdfs(entries.iter().map(|version| version.id).collect()).await?;
    Ok(inertia::render(
        "PublicationVersions",
        props! {
            journal => journal, manuscript => item, versions => entries, galleys => galleys,
            currentVersion => current, firstRelease => status == "ready_for_publication",
            page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn prepare_initial(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = publication_workspace(journal.id, id).filter(col("status").eq("ready_for_publication"));
    db::transaction(async |_| {
        let state: PublicationState = manuscript.clone().lock_for_update().first().await?.or_abort(404)?;
        if state.current_publication_id.is_none() {
            let now = laravel::now().timestamp();
            let version = db::table("publications")
                .insert_get_id(
                    values! {
                        manuscript_id: id, final_pdf_path: state.final_pdf_path, created_at: now, updated_at: now,
                    },
                    "id",
                )
                .await?;
            manuscript.update(values! { current_publication_id: version }).await?;
        }
        Ok(())
    })
    .await?;
    Ok(redirect!(index, id))
}

pub async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Metadata>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction(async |_| {
        let mut state = lock_manuscript(journal.id, id).await?;
        if state.current_publication_id.is_none() {
            record_initial(journal.id, id).await?;
            state = lock_manuscript(journal.id, id).await?;
        }
        let active = state.current_publication_id.or_abort(409)?;
        let (access, embargo): (String, Option<Date>) = versions(id)
            .filter(col("id").eq(active) & col("deleted_at").is_null())
            .select(["access_status", "embargo_date"])
            .first()
            .await?
            .or_abort(409)?;
        let (major, minor): (i64, i64) = ordered(versions(id))
            .select(["version_major", "version_minor"])
            .first()
            .await?
            .or_abort(409)?;
        let next = minor.checked_add(1).or_abort(409)?;
        let now = laravel::now().timestamp();
        let draft = db::table("publications")
            .insert_get_id(
                values! {
                    manuscript_id: id, version_major: major, version_minor: next, version_stage: "corrected",
                    status: "draft", access_status: access, embargo_date: embargo, title: &form.title,
                    abstract: &form.summary, keywords: &form.keywords, pages: state.page_range,
                    final_pdf_path: state.final_pdf_path, created_at: now, updated_at: now,
                },
                "id",
            )
            .await?;
        galleys::copy_approved(active, draft).await
    })
    .await?;
    Ok(redirect!(index, id))
}

pub async fn update(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<Metadata>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction(async |_| {
        lock_manuscript(journal.id, id).await?;
        let changed = draft(id, version).update(values! {
            title: &form.title, abstract: &form.summary, keywords: &form.keywords, updated_at: laravel::now().timestamp(),
        }).await?;
        (changed == 1).then_some(()).or_abort(409)
    }).await?;
    Ok(redirect!(index, id))
}

pub async fn publish(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    db::transaction(async |_| {
        lock_manuscript(journal.id, id).await?;
        let version_row = draft(id, version);
        let snapshot: Snapshot = version_row
            .clone()
            .select(["title", "keywords", "date_published", "final_pdf_path", "pages"])
            .add_select([col("abstract").alias("summary")])
            .first()
            .await?
            .or_abort(409)?;
        galleys::require_approved(version).await?;
        let now = laravel::now();
        version_row
            .update(values! {
                status: "published", date_published: now.date(), updated_at: now.timestamp(),
            })
            .await?;
        published_manuscript(journal.id, id)
            .update(values! {
                current_publication_id: version,
                title: snapshot.title.or_abort(409)?, abstract: snapshot.summary.or_abort(409)?,
                keywords: snapshot.keywords.or_abort(409)?, final_pdf_path: snapshot.final_pdf_path,
                page_range: snapshot.pages,
                updated_at: now.timestamp(),
            })
            .await?;
        notifications::to_author(
            journal.id,
            id,
            "publication",
            "Publication correction published",
            "An updated version is available for",
        )
        .await
    })
    .await?;
    Ok(redirect!(index, id))
}

pub(super) async fn record_initial(journal: i64, id: i64) -> laravel::Result<()> {
    let manuscript = published_manuscript(journal, id);
    let (current,): (Option<i64>,) = manuscript
        .clone()
        .select(["current_publication_id"])
        .first()
        .await?
        .or_abort(404)?;
    if let Some(current) = current {
        galleys::require_approved(current).await?;
        let snapshot: Snapshot = manuscript
            .select(["title", "keywords", "final_pdf_path"])
            .add_select([
                col("abstract").alias("summary"),
                col("publication_date").alias("date_published"),
                col("page_range").alias("pages"),
            ])
            .first()
            .await?
            .or_abort(404)?;
        let changed = versions(id)
            .filter(col("id").eq(current) & col("status").is_in(["draft", "queued"]) & col("deleted_at").is_null())
            .update(values! {
                status: "published", version_stage: "published", title: snapshot.title, abstract: snapshot.summary,
                keywords: snapshot.keywords, date_published: snapshot.date_published, pages: snapshot.pages,
                final_pdf_path: snapshot.final_pdf_path, updated_at: laravel::now().timestamp(),
            })
            .await?;
        return (changed == 1).then_some(()).or_abort(409);
    }
    let source = manuscript
        .clone()
        .filter(col("current_publication_id").is_null())
        .select([
            "id",
            "title",
            "abstract",
            "keywords",
            "publication_date",
            "page_range",
            "final_pdf_path",
            "published_at",
            "updated_at",
        ])
        .add_select([db::raw!("'published'"), db::raw!("'published'")]);
    db::table("publications")
        .insert_using(
            [
                "manuscript_id",
                "title",
                "abstract",
                "keywords",
                "date_published",
                "pages",
                "final_pdf_path",
                "created_at",
                "updated_at",
                "status",
                "version_stage",
            ],
            source,
        )
        .await?;
    let active = versions(id)
        .filter(col("version_major").eq(1_i64) & col("version_minor").eq(0_i64))
        .value::<i64>("id")
        .await?
        .or_abort(409)?;
    manuscript
        .filter(col("current_publication_id").is_null())
        .update(values! { current_publication_id: active })
        .await?;
    Ok(())
}

fn published_manuscript(journal: i64, id: i64) -> db::Builder {
    db::table("manuscripts")
        .filter(col("id").eq(id) & col("journal_id").eq(journal))
        .filter(col("status").is_in(["published", "published_online_first"]))
}

pub(super) fn publication_workspace(journal: i64, id: i64) -> db::Builder {
    db::table("manuscripts")
        .filter(col("id").eq(id) & col("journal_id").eq(journal))
        .filter(col("status").is_in(["ready_for_publication", "published", "published_online_first"]))
}

async fn lock_manuscript(journal: i64, id: i64) -> laravel::Result<PublicationState> {
    published_manuscript(journal, id)
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

pub(super) async fn lock_draft(journal: i64, id: i64, version: i64) -> laravel::Result<()> {
    publication_workspace(journal, id)
        .lock_for_update()
        .value::<i64>("id")
        .await?
        .or_abort(404)?;
    galley_draft(journal, id, version)
        .exists()
        .await?
        .then_some(())
        .or_abort(404)
}

pub(super) fn galley_draft(journal: i64, id: i64, version: i64) -> db::Builder {
    let correction = col("manuscripts.status").is_in(["published", "published_online_first"])
        & col("publications.status").eq("draft");
    let initial = col("manuscripts.status").eq("ready_for_publication")
        & col("manuscripts.current_publication_id").eq(version)
        & col("publications.status").is_in(["draft", "queued"]);
    versions(id)
        .filter(col("id").eq(version) & col("deleted_at").is_null())
        .filter(db::exists(
            publication_workspace(journal, id).filter(correction | initial),
        ))
}

pub(super) fn versions(id: i64) -> db::Builder {
    db::table("publications").filter(col("manuscript_id").eq(id))
}

fn ordered(query: db::Builder) -> db::Builder {
    query
        .order_by(col("version_major").desc())
        .order_by(col("version_minor").desc())
        .order_by(col("id").desc())
}

fn draft(id: i64, version: i64) -> db::Builder {
    versions(id).filter(col("id").eq(version) & col("status").eq("draft") & col("deleted_at").is_null())
}
