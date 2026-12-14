use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::civil::Date;
use serde::Serialize;

use super::publication_versions::lifecycle;
use super::{copyediting, editorial, journals, metadata, notifications, submissions};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct FinalizedUpload {
    #[validate(required, mimes("pdf"), max_kilobytes(20480))]
    manuscript_file: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PublicationMetadata {
    #[validate(required, max_length(255))]
    doi: String,
    #[validate(required, max_length(50))]
    volume: String,
    #[validate(required, max_length(50))]
    issue: String,
    #[validate(required, max_length(50))]
    page_range: String,
    publication_date: Date,
}

#[derive(db::FromRow, Serialize)]
struct Proof {
    id: i64,
    title: String,
    status: String,
    proof_version: i32,
}

#[derive(db::FromRow, Serialize)]
struct Correction {
    proof_version: i32,
    comments: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Approval {
    #[validate(min_value(0))]
    proof_version: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RequestCorrection {
    #[validate(min_value(0))]
    proof_version: i32,
    #[validate(required, max_length(6000))]
    comments: String,
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    let current = target(journal.id, id)
        .filter(col("status").eq("ready_for_publication") & col("current_publication_id").is_not_null())
        .value::<i64>("current_publication_id")
        .await?;
    let scheduled = lifecycle::first_release_date(id, current).await?;
    let final_copyedited = copyediting::handed_off(id).await?;
    let corrections: Vec<Correction> = db::table("proof_correction_requests")
        .filter(col("manuscript_id").eq(id))
        .select(["proof_version", "comments"])
        .order_by(col("proof_version").desc())
        .get()
        .await?;
    Ok(inertia::render(
        "Production",
        props! {
            journal => journal, manuscript => manuscript, scheduled => scheduled, today => laravel::now().date(),
            finalCopyedited => final_copyedited, corrections => corrections,
        },
    ))
}

pub async fn start_copyediting(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    editorial::manuscript(journal.id, id).await?;
    db::transaction(async |_| {
        let changed = target(journal.id, id)
            .filter(col("status").eq("accepted"))
            .update(values! { status: "in_copyediting", updated_at: laravel::now().timestamp() })
            .await?;
        require_transition(changed)?;
        notifications::to_author(
            journal.id,
            id,
            "status_change",
            "Copyediting started",
            "Copyediting has started for",
        )
        .await
    })
    .await?;
    Ok(Redirect::to(format!("/editor/manuscripts/{id}/copyediting")))
}

pub async fn upload(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<FinalizedUpload>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    editorial::manuscript(journal.id, id).await?;
    let manuscript = target(journal.id, id).filter(col("status").is_in(["in_production", "proof_changes_requested"]));
    if !manuscript.exists().await? {
        return Err(laravel::abort(409));
    }
    let path = form
        .manuscript_file
        .store(format!("manuscripts/finalized/{id}"))
        .await?;
    let now = laravel::now().timestamp();
    let result = db::transaction(async |_| {
        let changed = manuscript
            .update(values! {
                final_pdf_path: &path, final_manuscript_uploaded_at: now, status: "awaiting_author_approval",
                proof_version: col("proof_version") + 1, author_approval_date: None::<Date>, updated_at: now,
            })
            .await?;
        require_transition(changed)?;
        notifications::to_author(
            journal.id,
            id,
            "proof_ready",
            "Proof ready for approval",
            "Your publication proof is ready for",
        )
        .await
    })
    .await;
    if let Err(error) = result {
        if let Err(cleanup_error) = storage::delete(&path).await {
            tracing::error!(?cleanup_error, "failed to remove an unrecorded final manuscript");
        }
        return Err(error);
    }
    Ok(editor_redirect(id))
}

pub async fn author_proof(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Page> {
    submissions::require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let manuscript: Proof = submissions::owned(journal.id, user.id)
        .filter(col("id").eq(id) & col("final_pdf_path").is_not_null())
        .select(["id", "title", "status", "proof_version"])
        .first()
        .await?
        .or_abort(404)?;
    Ok(inertia::render(
        "ApproveProof",
        props! { journal => journal, manuscript => manuscript },
    ))
}

pub async fn download_proof(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<FileResponse> {
    submissions::require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let path = submissions::owned(journal.id, user.id)
        .filter(col("id").eq(id) & col("final_pdf_path").is_not_null())
        .value::<String>("final_pdf_path")
        .await?
        .or_abort(404)?;
    Ok(storage::response(&path)?
        .name("proof.pdf")
        .content_type("application/pdf"))
}

pub async fn approve(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<Approval>,
) -> laravel::Result<Redirect> {
    submissions::require_author(&user)?;
    let journal = journals::current(form.request()).await?.or_abort(404)?;
    let target = submissions::owned(journal.id, user.id).filter(col("id").eq(id));
    if !target.exists().await? {
        return Err(laravel::abort(404));
    }
    let now = laravel::now();
    db::transaction(async |_| {
        let version: i32 = target.clone().lock_for_update().value("proof_version").await?.or_abort(404)?;
        if form.proof_version.map_or(version > 1, |submitted| submitted != version) {
            laravel::validation::invalid!(proof_version => "Open the latest proof before approving it.");
        }
        let changed = target
            .filter(col("status").eq("awaiting_author_approval") & col("final_pdf_path").is_not_null() & col("proof_version").eq(version))
        .update(
            values! { status: "ready_for_publication", author_approval_date: now.date(), updated_at: now.timestamp() },
        )
        .await?;
        require_transition(changed)?;
        notifications::to_editors(
            journal.id,
            id,
            user.id,
            "proof_approved",
            "Publication proof approved",
            "The author approved the publication proof for",
        )
        .await
    })
    .await?;
    Ok(Redirect::to(format!("/author/manuscripts/{id}")))
}

pub async fn request_corrections(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<RequestCorrection>,
) -> laravel::Result<Redirect> {
    submissions::require_author(&user)?;
    let journal = journals::current(form.request()).await?.or_abort(404)?;
    db::transaction_with_attempts(3, async |_| {
        let manuscript = submissions::owned(journal.id, user.id).filter(col("id").eq(id));
        let (status, version, proof): (String, i32, Option<String>) = manuscript.clone()
            .select(["status", "proof_version", "final_pdf_path"]).lock_for_update().first().await?.or_abort(404)?;
        if status != "awaiting_author_approval" {
            return Err(laravel::abort(409));
        }
        if version != form.proof_version {
            laravel::validation::invalid!(proof_version => "Open the latest proof before requesting changes.");
        }
        let proof = proof.or_abort(409)?;
        let now = laravel::now().timestamp();
        db::table("proof_correction_requests").insert(values! {
            manuscript_id: id, proof_version: version, proof_path: proof, comments: &form.comments, created_at: now, updated_at: now,
        }).await?;
        manuscript.update(values! { status: "proof_changes_requested", updated_at: now }).await?;
        notifications::to_editors(journal.id, id, user.id, "proof_corrections",
            "Proof corrections requested", "The author requested proof corrections for").await
    }).await?;
    Ok(Redirect::to(format!("/author/manuscripts/{id}/approve")))
}

pub async fn publish(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<PublicationMetadata>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    editorial::manuscript(journal.id, id).await?;
    let Some(doi) = metadata::normalize_doi(&form.doi) else {
        laravel::validation::invalid!(doi => "Enter a valid DOI, such as 10.1234/article.");
    };
    let doi_exists = db::table("manuscripts")
        .filter(db::raw!("LOWER(doi) = {doi}") & col("id").ne(id))
        .exists()
        .await?;
    if doi_exists {
        laravel::validation::invalid!(doi => "This DOI is already assigned to a manuscript.");
    }
    db::transaction(async |_| {
        let ready = target(journal.id, id)
            .filter(col("status").eq("ready_for_publication") & col("final_pdf_path").is_not_null());
        let (current, proof): (Option<i64>, Option<String>) = ready.clone()
            .select(["current_publication_id", "final_pdf_path"]).lock_for_update().first().await?.or_abort(409)?;
        if lifecycle::first_release_date(id, current).await?.is_some() {
            laravel::validation::invalid!(publication_date => "Cancel the existing schedule before changing the release date.");
        }
        let now = laravel::now();
        ready.clone().update(values! {
            doi: &doi, volume: &form.volume, issue: &form.issue, page_range: &form.page_range,
            publication_date: form.publication_date, updated_at: now.timestamp(),
        }).await?;
        if form.publication_date > now.date() {
            let version = lifecycle::initial_draft(ready, id, current, proof).await?;
            return lifecycle::schedule_initial(id, version, form.publication_date).await;
        }
        lifecycle::release_initial(journal.id, id, form.publication_date).await
    })
    .await?;
    Ok(editor_redirect(id))
}

fn target(journal_id: i64, id: i64) -> db::Builder {
    db::table("manuscripts").filter(col("id").eq(id) & col("journal_id").eq(journal_id))
}

fn editor_redirect(id: i64) -> Redirect {
    Redirect::to(format!("/editor/manuscripts/{id}/prepare-publication"))
}

fn require_transition(rows: u64) -> laravel::Result<()> {
    if rows == 0 {
        return Err(laravel::abort(409));
    }
    Ok(())
}
