use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::civil::Date;
use laravel::validation::ValidRequest;

use super::{
    Snapshot, draft, index, lock_manuscript, publication_workspace, published_manuscript, record_initial, versions,
};
use crate::http::handlers::{editorial, galleys, notifications};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ReleaseDate {
    date_published: Date,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Retraction {
    #[validate(required, max_length(5000))]
    reason: String,
}

pub async fn schedule(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<ReleaseDate>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction(async |_| {
        let state = lock_manuscript(journal.id, id).await?;
        if form.date_published <= laravel::now().date() {
            laravel::validation::invalid!(date_published => "Choose a future release date in UTC.");
        }
        let target = draft(id, version);
        can_correct(id, state.current_publication_id, target.clone())
            .await?
            .then_some(())
            .or_abort(409)?;
        queue(target, version, form.date_published).await
    })
    .await?;
    Ok(redirect!(index, id))
}

pub async fn cancel(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    db::transaction(async |_| {
        let (status, current): (String, Option<i64>) = publication_workspace(journal.id, id)
            .select(["status", "current_publication_id"])
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        if status == "ready_for_publication" && current != Some(version) {
            return Err(laravel::abort(404));
        }
        let changed = clear_schedule(queued(id).filter(col("id").eq(version))).await?;
        (changed == 1).then_some(()).or_abort(409)
    })
    .await?;
    Ok(redirect!(index, id))
}

pub async fn retract(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<Retraction>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction(async |_| {
        let state = lock_manuscript(journal.id, id).await?;
        let now = laravel::now();
        let changed = versions(id)
            .filter(col("id").eq(version) & col("status").eq("published"))
            .filter(col("deleted_at").is_null() & col("version_stage").ne("retracted"))
            .update(values! {
                status: "declined", version_stage: "retracted", retraction_reason: form.reason.trim(),
                date_retracted: now.date(), updated_at: now.timestamp(),
            })
            .await?;
        (changed == 1).then_some(()).or_abort(409)?;
        if state.current_publication_id == Some(version) {
            clear_schedule(queued(id)).await?;
        }
        notifications::to_author(
            journal.id,
            id,
            "publication",
            "Publication version retracted",
            "The editorial team retracted a version of",
        )
        .await
    })
    .await?;
    Ok(redirect!(index, id))
}

pub(in crate::http::handlers) async fn initial_draft(
    manuscript: db::Builder,
    id: i64,
    current: Option<i64>,
    final_pdf_path: Option<String>,
) -> laravel::Result<i64> {
    if let Some(current) = current {
        return Ok(current);
    }
    let now = laravel::now().timestamp();
    let version = db::table("publications")
        .insert_get_id(
            values! { manuscript_id: id, final_pdf_path: final_pdf_path, created_at: now, updated_at: now },
            "id",
        )
        .await?;
    manuscript.update(values! { current_publication_id: version }).await?;
    Ok(version)
}

pub(in crate::http::handlers) async fn first_release_date(
    manuscript: i64,
    version: Option<i64>,
) -> laravel::Result<Option<Date>> {
    match version {
        Some(version) => {
            queued(manuscript)
                .filter(col("id").eq(version) & col("date_published").is_not_null())
                .value("date_published")
                .await
        }
        None => Ok(None),
    }
}

pub(in crate::http::handlers) async fn schedule_initial(id: i64, version: i64, date: Date) -> laravel::Result<()> {
    let target = versions(id)
        .filter(col("id").eq(version) & col("deleted_at").is_null() & col("version_stage").ne("retracted"))
        .filter(col("status").eq("draft") | (col("status").eq("queued") & col("date_published").is_null()));
    queue(target, version, date).await
}

pub(in crate::http::handlers) async fn release_initial(journal: i64, id: i64, date: Date) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let changed = publication_workspace(journal, id)
        .filter(col("status").eq("ready_for_publication") & col("final_pdf_path").is_not_null())
        .update(values! { status: "published", publication_date: date, published_at: now, updated_at: now })
        .await?;
    (changed == 1).then_some(()).or_abort(409)?;
    record_initial(journal, id).await?;
    notifications::to_author(
        journal,
        id,
        "publication",
        "Manuscript published",
        "Publication is complete for",
    )
    .await
}

pub(super) async fn can_correct(manuscript: i64, active: Option<i64>, target: db::Builder) -> laravel::Result<bool> {
    let Some(active) = active else { return Ok(false) };
    let version: Option<(i64, i64)> = versions(manuscript)
        .filter(col("id").eq(active) & col("status").eq("published"))
        .filter(col("version_stage").ne("retracted") & col("deleted_at").is_null())
        .select(["version_major", "version_minor"])
        .first()
        .await?;
    let Some((major, minor)) = version else {
        return Ok(false);
    };
    target
        .filter(col("version_major").gt(major) | (col("version_major").eq(major) & col("version_minor").gt(minor)))
        .exists()
        .await
}

pub(super) async fn release_correction(
    journal: i64,
    id: i64,
    version: i64,
    target: db::Builder,
    date: Date,
) -> laravel::Result<()> {
    let snapshot: Snapshot = target
        .clone()
        .select(["title", "keywords", "date_published", "final_pdf_path", "pages"])
        .add_select([col("abstract").alias("summary")])
        .first()
        .await?
        .or_abort(409)?;
    galleys::require_approved(version).await?;
    let now = laravel::now().timestamp();
    target
        .update(values! { status: "published", date_published: date, updated_at: now })
        .await?;
    published_manuscript(journal, id).update(values! {
        current_publication_id: version, title: snapshot.title.or_abort(409)?, abstract: snapshot.summary.or_abort(409)?,
        keywords: snapshot.keywords.or_abort(409)?, final_pdf_path: snapshot.final_pdf_path,
        page_range: snapshot.pages, updated_at: now,
    }).await?;
    notifications::to_author(
        journal,
        id,
        "publication",
        "Publication correction published",
        "An updated version is available for",
    )
    .await
}

pub async fn release_due() -> laravel::Result<()> {
    let today = laravel::now().date();
    let mut candidates = db::table("publications")
        .filter(col("status").eq("queued") & col("date_published").le(today) & col("deleted_at").is_null())
        .filter(col("version_stage").ne("retracted"))
        .select(["id", "manuscript_id"])
        .lazy_by_id::<(i64, i64)>(100, "id");
    let mut failure = None;
    while let Some((version, id)) = candidates.try_next().await? {
        if let Err(error) = release_scheduled(id, version, today).await {
            tracing::error!(
                publication_id = version,
                ?error,
                "scheduled publication could not be released"
            );
            failure = Some(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

async fn release_scheduled(id: i64, version: i64, today: Date) -> laravel::Result<()> {
    db::transaction(async |_| {
        let state: Option<(i64, String, Option<i64>)> = db::table("manuscripts")
            .filter(col("id").eq(id))
            .select(["journal_id", "status", "current_publication_id"])
            .lock_for_update()
            .first()
            .await?;
        let Some((journal, status, current)) = state else {
            return Ok(());
        };
        let target = queued(id).filter(col("id").eq(version) & col("date_published").le(today));
        let Some(date) = target.value::<Date>("date_published").await? else {
            return Ok(());
        };
        if status == "ready_for_publication" && current == Some(version) {
            return release_initial(journal, id, date).await;
        }
        if matches!(status.as_str(), "published" | "published_online_first")
            && can_correct(id, current, target.clone()).await?
        {
            return release_correction(journal, id, version, target, date).await;
        }
        clear_schedule(target).await?;
        Ok(())
    })
    .await
}

fn queued(id: i64) -> db::Builder {
    versions(id).filter(col("status").eq("queued") & col("deleted_at").is_null() & col("version_stage").ne("retracted"))
}

async fn queue(target: db::Builder, version: i64, date: Date) -> laravel::Result<()> {
    galleys::require_approved(version).await?;
    let changed = target
        .update(values! { status: "queued", date_published: date, updated_at: laravel::now().timestamp() })
        .await?;
    (changed == 1).then_some(()).or_abort(409)
}

async fn clear_schedule(target: db::Builder) -> laravel::Result<u64> {
    target
        .update(
            values! { status: "draft", date_published: Option::<Date>::None, updated_at: laravel::now().timestamp() },
        )
        .await
}
