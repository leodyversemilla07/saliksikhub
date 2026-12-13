use laravel::db::{self, col, values};
use laravel::http::{IntoResponse, Response, UploadedFile};
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{editorial, journals, publication_versions, publications};
use crate::http::middleware::record_usage::Usage;
use crate::models::User;

const PDF: &str = "application/pdf";

#[derive(db::FromRow, Serialize)]
pub(super) struct EditorGalley {
    id: i64,
    publication_id: i64,
    label: String,
    locale: String,
    is_approved: bool,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct ReaderGalley {
    id: i64,
    label: String,
    locale: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, max_length(50))]
    label: String,
    #[validate(required, mimes("pdf"), max_kilobytes(20480))]
    file: UploadedFile,
}

pub async fn store(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let draft = publication_versions::galley_draft(journal.id, id, version);
    let locale = draft.value::<String>("language").await?.or_abort(404)?;
    let path = form.file.store(upload_directory(version)).disk("local").await?;
    let result = db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let sequence = db::table("galleys")
            .filter(col("publication_id").eq(version))
            .max::<i64>("sequence")
            .await?
            .unwrap_or(0)
            .checked_add(1)
            .or_abort(409)?;
        let now = laravel::now().timestamp();
        let filename: String = form.file.client_name().chars().take(255).collect();
        db::table("galleys")
            .insert(values! {
                publication_id: version, label: form.label.trim(), locale: locale, file_path: &path,
                mime_type: PDF, file_size: i64::try_from(form.file.size())?, original_filename: filename,
                sequence: sequence, created_at: now, updated_at: now,
            })
            .await?;
        Ok(())
    })
    .await;
    if let Err(error) = result {
        remove_file(&path).await;
        return Err(error);
    }
    Ok(redirect!(publication_versions::index, id))
}

pub async fn preview(
    user: Authenticated<User>,
    Params((id, version, galley)): Params<(i64, i64, i64)>,
    request: Request,
) -> laravel::Result<Response> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let versions = publication_versions::versions(id)
        .filter(col("deleted_at").is_null())
        .filter(col("manuscript_id").is_in(publication_versions::publication_workspace(journal.id, id).select(["id"])));
    let path = version_pdf(version, galley)
        .filter(col("publication_id").is_in(versions.select(["id"])))
        .value::<String>("file_path")
        .await?
        .or_abort(404)?;
    serve(&path)
}

pub async fn approve(
    user: Authenticated<User>,
    Params((id, version, galley)): Params<(i64, i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let galley = version_pdf(version, galley);
        galley.clone().exists().await?.then_some(()).or_abort(404)?;
        galley
            .filter(col("is_approved").eq(false))
            .update(values! { is_approved: true, updated_at: laravel::now().timestamp() })
            .await?;
        Ok(())
    })
    .await?;
    Ok(redirect!(publication_versions::index, id))
}

pub async fn destroy(
    user: Authenticated<User>,
    Params((id, version, galley)): Params<(i64, i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let remove = db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let galley = version_pdf(version, galley);
        let path = galley.clone().value::<String>("file_path").await?.or_abort(404)?;
        let now = laravel::now().timestamp();
        galley.update(values! { deleted_at: now, updated_at: now }).await?;
        let owned = path.starts_with(&format!("{}/", upload_directory(version)));
        let shared = db::table("galleys")
            .filter(col("file_path").eq(&path) & col("deleted_at").is_null())
            .exists()
            .await?;
        Ok((owned && !shared).then_some(path))
    })
    .await?;
    if let Some(path) = remove {
        remove_file(&path).await;
    }
    Ok(redirect!(publication_versions::index, id))
}

pub(super) async fn editor_pdfs(versions: Vec<i64>) -> laravel::Result<Vec<EditorGalley>> {
    ordered(pdfs().filter(col("publication_id").is_in(versions)))
        .select(["id", "publication_id", "label", "locale", "is_approved"])
        .get()
        .await
}

pub(super) async fn reader_galleys(
    journal: i64,
    slug: &str,
    version: i64,
    subscriber: bool,
) -> laravel::Result<Vec<ReaderGalley>> {
    public_pdfs(journal, slug, subscriber)
        .filter(col("publication_id").eq(version))
        .select(["id", "label", "locale"])
        .get()
        .await
}

pub(super) fn public_pdfs(journal: i64, slug: &str, subscriber: bool) -> db::Builder {
    let active = publications::readable_articles(journal, subscriber)
        .filter(col("slug").eq(slug))
        .select(["current_publication_id"]);
    ordered(approved_pdfs().filter(col("publication_id").is_in(active)))
}

pub async fn view(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    linked_pdf(id, &request, false).await
}

pub async fn download(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    linked_pdf(id, &request, true).await
}

async fn linked_pdf(id: i64, request: &Request, download: bool) -> laravel::Result<Response> {
    let journal = journals::current(request).await?.or_abort(404)?;
    let subscriber = crate::subscriptions::can_read(journal.id, request).await?;
    let active = publications::readable_articles(journal.id, subscriber).select(["current_publication_id"]);
    public_response(
        approved_pdfs().filter(col("publication_id").is_in(active)),
        id,
        download,
    )
    .await
}

pub(super) async fn public_response(query: db::Builder, galley: i64, download: bool) -> laravel::Result<Response> {
    let manuscript = db::table("publications")
        .filter(col("publications.id").eq(col("galleys.publication_id")))
        .select(["manuscript_id"]);
    let (path, manuscript): (String, i64) = query
        .filter(col("id").eq(galley))
        .select(("file_path", manuscript.alias("manuscript_id")))
        .first()
        .await?
        .or_abort(404)?;
    Ok(Usage::Pdf {
        manuscript,
        galley: Some(galley),
    }
    .response(file_response(&path, download)?))
}

pub(super) fn primary(column: &str) -> db::Builder {
    ordered(approved_pdfs().filter(col("publication_id").eq(col("manuscripts.current_publication_id"))))
        .select([column])
        .limit(1)
}

pub(super) fn serve(path: &str) -> laravel::Result<Response> {
    file_response(path, false)
}

fn file_response(path: &str, download: bool) -> laravel::Result<Response> {
    let disk = storage::disk("local")?;
    let file = if download {
        disk.download(path)?
    } else {
        disk.response(path)?
    };
    Ok(file
        .name("article.pdf")
        .content_type(PDF)
        .with_header("cache-control", "private, no-store"))
}

pub(super) async fn copy_approved(active: i64, draft: i64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let source = approved_pdfs()
        .filter(col("publication_id").eq(active))
        .select([db::raw!("{draft}")])
        .add_select([
            "label",
            "locale",
            "file_path",
            "mime_type",
            "file_size",
            "original_filename",
            "is_approved",
            "sequence",
        ])
        .add_select([db::raw!("{now}"), db::raw!("{now}")]);
    db::table("galleys")
        .insert_using(
            [
                "publication_id",
                "label",
                "locale",
                "file_path",
                "mime_type",
                "file_size",
                "original_filename",
                "is_approved",
                "sequence",
                "created_at",
                "updated_at",
            ],
            source,
        )
        .await?;
    Ok(())
}

pub(super) async fn require_approved(version: i64) -> laravel::Result<()> {
    if pdfs()
        .filter(col("publication_id").eq(version) & col("is_approved").eq(false))
        .exists()
        .await?
    {
        laravel::validation::invalid!(galleys => "Approve or remove each pending PDF before publishing.");
    }
    Ok(())
}

fn ordered(query: db::Builder) -> db::Builder {
    query.order_by("sequence").order_by("id")
}

fn pdfs() -> db::Builder {
    db::table("galleys")
        .filter(col("mime_type").eq(PDF) & col("remote_url").is_null())
        .filter(col("deleted_at").is_null() & col("file_path").ne(""))
}

fn approved_pdfs() -> db::Builder {
    pdfs().filter(col("is_approved").eq(true))
}

fn version_pdf(version: i64, galley: i64) -> db::Builder {
    pdfs().filter(col("publication_id").eq(version) & col("id").eq(galley))
}

fn upload_directory(version: i64) -> String {
    format!("galleys/versions/{version}")
}

async fn remove_file(path: &str) {
    let removed = async { storage::disk("local")?.delete(path).await }.await;
    if let Err(error) = removed {
        tracing::error!(?error, "failed to clean up a galley file");
    }
}
