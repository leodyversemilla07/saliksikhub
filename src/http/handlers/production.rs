use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::civil::Date;
use serde::Serialize;

use super::{editorial, journals, notifications, publication_versions, submissions};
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
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    Ok(inertia::render(
        "Production",
        props! { journal => journal, manuscript => manuscript },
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
    Ok(editor_redirect(id))
}

pub async fn upload(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<FinalizedUpload>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    editorial::manuscript(journal.id, id).await?;
    let manuscript = target(journal.id, id).filter(col("status").eq("in_copyediting"));
    if !manuscript.exists().await? {
        return Err(laravel::abort(409));
    }
    let path = form
        .manuscript_file
        .store(format!("manuscripts/finalized/{id}"))
        .await?;
    let now = laravel::now().timestamp();
    let result = db::transaction(async |_| {
        let changed = manuscript.update(values! {
            final_pdf_path: &path, final_manuscript_uploaded_at: now, status: "awaiting_author_approval", updated_at: now,
        }).await?;
        require_transition(changed)?;
        notifications::to_author(journal.id, id, "proof_ready", "Proof ready for approval",
            "Your publication proof is ready for").await
    }).await;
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
        .select(["id", "title", "status"])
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
    request: Request,
) -> laravel::Result<Redirect> {
    submissions::require_author(&user)?;
    let journal = journals::current(&request).await?.or_abort(404)?;
    let target = submissions::owned(journal.id, user.id).filter(col("id").eq(id));
    if !target.exists().await? {
        return Err(laravel::abort(404));
    }
    let now = laravel::now();
    db::transaction(async |_| {
        let changed = target
        .filter(col("status").eq("awaiting_author_approval") & col("final_pdf_path").is_not_null())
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

pub async fn publish(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<PublicationMetadata>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    editorial::manuscript(journal.id, id).await?;
    let doi_exists = db::table("manuscripts")
        .filter(col("doi").eq(&form.doi) & col("id").ne(id))
        .exists()
        .await?;
    if doi_exists {
        laravel::validation::invalid!(doi => "This DOI is already assigned to a manuscript.");
    }
    let now = laravel::now().timestamp();
    db::transaction(async |_| {
        let changed = target(journal.id, id)
            .filter(col("status").eq("ready_for_publication") & col("final_pdf_path").is_not_null())
            .update(values! {
                status: "published", doi: &form.doi, volume: &form.volume, issue: &form.issue,
                page_range: &form.page_range, publication_date: form.publication_date,
                published_at: now, updated_at: now,
            })
            .await?;
        require_transition(changed)?;
        publication_versions::record_initial(journal.id, id).await?;
        notifications::to_author(
            journal.id,
            id,
            "publication",
            "Manuscript published",
            "Publication is complete for",
        )
        .await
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
