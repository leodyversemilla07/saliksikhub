use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::Value;

use super::super::editorial;
use super::{ASSIGNABLE, files, forms};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
pub(super) struct Round {
    pub(super) number: i32,
    pub(super) closed: bool,
    has_file: bool,
    anonymized: bool,
    review_mode: String,
    review_form: Option<Value>,
}

#[derive(db::FromRow)]
pub(super) struct Submission {
    pub(super) status: String,
    manuscript_path: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct OpenRound {
    #[validate(min_value(1))]
    review_round: i32,
    #[validate(one_of("double_anonymous", "single_anonymous", "open"))]
    review_mode: Option<String>,
    #[validate(min_value(1))]
    review_form_id: Option<i64>,
    #[validate(mimes("pdf", "docx"), max_kilobytes(10240))]
    anonymized_manuscript: Option<UploadedFile>,
    #[validate(bail, max_items(4), mimes("pdf", "docx", "png", "jpg"), max_kilobytes(10240))]
    supplements: Option<Vec<UploadedFile>>,
}

pub async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<OpenRound>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let source: Submission = manuscript_row(journal.id, id)
        .select(["status", "manuscript_path"])
        .first()
        .await?
        .or_abort(404)?;
    if !can_open(&source.status) {
        return Err(laravel::abort(409));
    }
    let directory = format!("reviews/rounds/{id}");
    let mut manuscript_upload = None;
    let mut supplements = Vec::new();
    let result = async {
        if let Some(file) = &form.anonymized_manuscript {
            manuscript_upload = Some(file.store(&directory).await?);
        }
        for file in form.supplements.as_deref().unwrap_or_default() {
            supplements.push(file.store(&directory).await?);
        }

        db::transaction_with_attempts(3, async |_| {
            let manuscript = lock_submission(journal.id, id).await?;
            if !can_open(&manuscript.status) {
                return Err(laravel::abort(409));
            }
            if let Some(active) = active_number(id).await? {
                if active == form.review_round {
                    return Ok(false);
                }
                laravel::validation::invalid!(review_round => "A review round is already open. Refresh the workspace to continue.");
            }
            if next_number(id).await? != form.review_round || manuscript.manuscript_path != source.manuscript_path {
                laravel::validation::invalid!(review_round => "The review round or manuscript changed. Refresh the workspace to continue.");
            }
            let mode = journal_mode(journal.id).await?;
            if form.review_mode.as_deref().is_some_and(|expected| expected != mode) {
                laravel::validation::invalid!(review_mode => "The journal changed its review mode. Check the current mode before opening this round.");
            }
            let snapshot = match form.review_form_id {
                Some(id) => Some(forms::snapshot(journal.id, id).await?),
                None => None,
            };
            open(id, form.review_round, &manuscript, manuscript_upload.as_deref(), &mode, snapshot.as_ref()).await?;
            files::attach(id, form.review_round, &supplements).await?;
            manuscript_row(journal.id, id)
                .update(values! { status: "under_review", updated_at: laravel::now().timestamp() })
                .await?;
            Ok(true)
        }).await
    }.await;
    if !matches!(result, Ok(true)) {
        for path in manuscript_upload.iter().chain(&supplements) {
            if let Err(error) = storage::delete(path).await {
                tracing::error!(?error, "failed to remove an unrecorded review round upload");
            }
        }
    }
    result?;
    Ok(Redirect::to(format!("/editor/manuscripts/{id}/reviews")))
}

pub async fn download(
    user: Authenticated<User>,
    Params((id, number)): Params<(i64, i32)>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscripts = manuscript_row(journal.id, id).select(["id"]);
    let path = rounds(id)
        .filter(col("number").eq(number) & col("manuscript_id").is_in(manuscripts))
        .filter(col("manuscript_path").is_not_null())
        .value::<String>("manuscript_path")
        .await?
        .or_abort(404)?;
    Ok(storage::download(&path)?.name(super::super::submissions::download_name(&path)))
}

pub(super) fn can_open(status: &str) -> bool {
    ASSIGNABLE.contains(&status) || status == "revision_submitted"
}

pub(super) async fn list(id: i64) -> laravel::Result<Vec<Round>> {
    rounds(id)
        .select(["number", "anonymized", "review_mode", "review_form"])
        .add_select([
            db::raw!("closed_at IS NOT NULL").alias("closed"),
            db::raw!("manuscript_path IS NOT NULL").alias("has_file"),
        ])
        .order_by(col("number").desc())
        .get()
        .await
}

pub(super) async fn lock_submission(journal: i64, id: i64) -> laravel::Result<Submission> {
    manuscript_row(journal, id)
        .lock_for_update()
        .select(["status", "manuscript_path"])
        .first()
        .await?
        .or_abort(404)
}

pub(super) async fn active_number(id: i64) -> laravel::Result<Option<i32>> {
    rounds(id).filter(col("closed_at").is_null()).value("number").await
}

pub(super) async fn next_number(id: i64) -> laravel::Result<i32> {
    rounds(id)
        .max::<i32>("number")
        .await?
        .unwrap_or_default()
        .checked_add(1)
        .or_abort(409)
}

pub(super) async fn journal_mode(id: i64) -> laravel::Result<String> {
    db::table("journals")
        .filter(col("id").eq(id))
        .value("review_mode")
        .await?
        .or_abort(404)
}

pub(super) async fn open(
    id: i64,
    number: i32,
    manuscript: &Submission,
    anonymized: Option<&str>,
    mode: &str,
    form: Option<&forms::Snapshot>,
) -> laravel::Result<()> {
    if mode == "double_anonymous" && anonymized.is_none() {
        laravel::validation::invalid!(anonymized_manuscript => "Upload an anonymized manuscript to open a double-anonymous round.");
    }
    let Some(path) = manuscript.manuscript_path.as_deref().filter(|path| !path.is_empty()) else {
        laravel::validation::invalid!(review_round => "A manuscript file is required to open a review round.");
    };
    let now = laravel::now().timestamp();
    db::table("review_rounds")
        .insert(values! {
            manuscript_id: id, number: number, manuscript_path: anonymized.unwrap_or(path),
            anonymized: anonymized.is_some(), review_mode: mode, review_form: form.map_or(db::Value::Json(None), db::Value::json),
            created_at: now, updated_at: now,
        })
        .await?;
    Ok(())
}

pub(in crate::http::handlers) async fn close(id: i64, now: Timestamp) -> laravel::Result<()> {
    let open = rounds(id).filter(col("closed_at").is_null());
    db::table("reviews")
        .filter(col("manuscript_id").eq(id) & col("review_round").is_in(open.clone().select(["number"])))
        .filter(col("status").is_in(["invited", "accepted", "in_progress"]) & col("deleted_at").is_null())
        .update(values! { status: "cancelled", updated_at: now })
        .await?;
    open.update(values! { closed_at: now, updated_at: now }).await?;
    Ok(())
}

fn rounds(id: i64) -> db::Builder {
    db::table("review_rounds").filter(col("manuscript_id").eq(id))
}

pub(super) fn manuscript_row(journal: i64, id: i64) -> db::Builder {
    db::table("manuscripts").filter(col("id").eq(id) & col("journal_id").eq(journal))
}
