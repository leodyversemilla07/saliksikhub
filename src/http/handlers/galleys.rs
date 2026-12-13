use laravel::db::{self, col, values};
use laravel::http::{IntoResponse, Response, UploadedFile};
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::ValidRequest;
use serde::{Serialize, Serializer};

use super::{editorial, journals, publication_versions, publications};
use crate::http::middleware::record_usage::Usage;
use crate::models::User;

pub mod external;
mod xml;

const PDF: &str = "application/pdf";
const HTML: &str = "text/html";
const XHTML: &str = "application/xhtml+xml";
const XML: &str = "application/xml";
const EPUB: &str = "application/epub+zip";
const MOBI: &str = "application/x-mobipocket-ebook";
const FORMATS: [&str; 7] = [PDF, HTML, XHTML, XML, "text/xml", EPUB, MOBI];
const HTML_POLICY: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(db::FromRow, Serialize)]
pub(super) struct EditorGalley {
    id: i64,
    publication_id: i64,
    label: String,
    locale: String,
    is_approved: bool,
    mime_type: String,
    remote_url: Option<String>,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct ReaderGalley {
    id: i64,
    label: String,
    locale: String,
    mime_type: String,
    #[serde(rename = "external_host", serialize_with = "serialize_external_host")]
    remote_url: Option<String>,
}

impl ReaderGalley {
    pub(super) fn is_local_pdf(&self) -> bool {
        self.mime_type == PDF && self.remote_url.is_none()
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, max_length(50))]
    label: String,
    #[validate(required, max_kilobytes(20480))]
    file: UploadedFile,
}

#[laravel::query]
pub struct Delivery {
    pub(super) download: Option<bool>,
}

pub async fn store(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let draft = publication_versions::galley_draft(journal.id, id, version);
    let locale = draft.value::<String>("language").await?.or_abort(404)?;
    let Some(format) = upload_format(&form.file).await? else {
        laravel::validation::invalid!(file => "Upload a PDF, UTF-8 HTML, XHTML or XML document, EPUB, or MOBI file.");
    };
    let path = form.file.store(upload_directory(version)).disk("local").await?;
    let result = db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let sequence = next_sequence(version).await?;
        let now = laravel::now().timestamp();
        let filename: String = form.file.client_name().chars().take(255).collect();
        db::table("galleys")
            .insert(values! {
                publication_id: version, label: form.label.trim(), locale: locale, file_path: &path,
                mime_type: format, file_size: i64::try_from(form.file.size())?, original_filename: filename,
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
    Query(options): Query<Delivery>,
    request: Request,
) -> laravel::Result<Response> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let versions = publication_versions::versions(id)
        .filter(col("deleted_at").is_null())
        .filter(col("manuscript_id").is_in(publication_versions::publication_workspace(journal.id, id).select(["id"])));
    let (path, mime, remote): (String, String, Option<String>) = version_galley(version, galley)
        .filter(col("publication_id").is_in(versions.select(["id"])))
        .select(["file_path", "mime_type", "remote_url"])
        .first()
        .await?
        .or_abort(404)?;
    match remote {
        Some(url) => external::redirect_input(&url),
        None => local_response(&path, &mime, options.download.unwrap_or_default()).await,
    }
}

pub async fn approve(
    user: Authenticated<User>,
    Params((id, version, galley)): Params<(i64, i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let galley = version_galley(version, galley);
        let (remote,): (Option<String>,) = galley.clone().select(["remote_url"]).first().await?.or_abort(404)?;
        if remote.as_deref().is_some_and(|url| external::url(url).is_none()) {
            laravel::validation::invalid!(galleys => "Update the galley link to a valid HTTPS URL before approving it.");
        }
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
        let galley = version_galley(version, galley);
        let (path, remote): (String, Option<String>) = galley
            .clone()
            .select(["file_path", "remote_url"])
            .first()
            .await?
            .or_abort(404)?;
        let now = laravel::now().timestamp();
        galley.update(values! { deleted_at: now, updated_at: now }).await?;
        let owned = remote.is_none() && path.starts_with(&format!("{}/", upload_directory(version)));
        if !owned {
            return Ok(None);
        }
        let shared = db::table("galleys")
            .filter(col("file_path").eq(&path) & col("deleted_at").is_null())
            .exists()
            .await?;
        Ok((!shared).then_some(path))
    })
    .await?;
    if let Some(path) = remove {
        remove_file(&path).await;
    }
    Ok(redirect!(publication_versions::index, id))
}

pub(super) async fn editor_files(versions: Vec<i64>) -> laravel::Result<Vec<EditorGalley>> {
    ordered(galleys().filter(col("publication_id").is_in(versions)))
        .select([
            "id",
            "publication_id",
            "label",
            "locale",
            "is_approved",
            "mime_type",
            "remote_url",
        ])
        .get()
        .await
}

pub(super) async fn reader_galleys(
    journal: i64,
    slug: &str,
    version: i64,
    subscriber: bool,
) -> laravel::Result<Vec<ReaderGalley>> {
    let files: Vec<ReaderGalley> = public_files(journal, slug, subscriber)
        .filter(col("publication_id").eq(version))
        .select(["id", "label", "locale", "mime_type", "remote_url"])
        .get()
        .await?;
    Ok(files
        .into_iter()
        .filter(|file| {
            file.remote_url
                .as_deref()
                .is_none_or(|url| external::url(url).is_some())
        })
        .collect())
}

pub(super) fn public_files(journal: i64, slug: &str, subscriber: bool) -> db::Builder {
    ordered(accessible_galleys(journal, Some(slug), subscriber))
}

pub async fn view(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    linked_file(id, &request, false).await
}

pub async fn download(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    linked_file(id, &request, true).await
}

async fn linked_file(id: i64, request: &Request, download: bool) -> laravel::Result<Response> {
    let journal = journals::current(request).await?.or_abort(404)?;
    let subscriber = crate::subscriptions::can_read(journal.id, request).await?;
    public_response(accessible_galleys(journal.id, None, subscriber), id, download).await
}

pub(super) async fn public_response(query: db::Builder, galley: i64, download: bool) -> laravel::Result<Response> {
    let manuscript = db::table("publications")
        .filter(col("publications.id").eq(col("galleys.publication_id")))
        .select(["manuscript_id"]);
    let (path, mime, manuscript, remote): (String, String, i64, Option<String>) = query
        .filter(col("id").eq(galley))
        .select((
            "file_path",
            "mime_type",
            manuscript.alias("manuscript_id"),
            "remote_url",
        ))
        .first()
        .await?
        .or_abort(404)?;
    if let Some(url) = remote {
        return external::redirect_input(&url);
    }
    Ok(Usage::FullText {
        manuscript,
        galley: Some(galley),
    }
    .response(local_response(&path, &mime, download).await?))
}

pub(super) fn primary(column: &str) -> db::Builder {
    ordered(approved_galleys().filter(
        col("mime_type").eq(PDF)
            & col("remote_url").is_null()
            & col("publication_id").eq(col("manuscripts.current_publication_id")),
    ))
    .select([column])
    .limit(1)
}

pub(super) fn serve(path: &str) -> laravel::Result<Response> {
    file_response(path, PDF, false)
}

async fn local_response(path: &str, mime: &str, download: bool) -> laravel::Result<Response> {
    if !download
        && matches!(mime, XML | "text/xml")
        && let Some(html) = xml::preview(path).await?
    {
        return Ok(html);
    }
    file_response(path, mime, download)
}

fn file_response(path: &str, mime: &str, download: bool) -> laravel::Result<Response> {
    let filename = match mime {
        PDF => "article.pdf",
        HTML => "article.html",
        XHTML => "article.xhtml",
        EPUB => "article.epub",
        MOBI => "article.mobi",
        XML | "text/xml" => "article.xml",
        _ => return Err(laravel::abort(404)),
    };
    let html = matches!(mime, HTML | XHTML);
    let inline = !download && (mime == PDF || html);
    let content_type = if html && inline {
        "text/html; charset=utf-8"
    } else {
        mime
    };
    let disk = storage::disk("local")?;
    let file = if inline {
        disk.response(path)?
    } else {
        disk.download(path)?
    };
    let mut file = file
        .name(filename)
        .content_type(content_type)
        .with_header("cache-control", "private, no-store")
        .with_header("x-content-type-options", "nosniff");
    if html {
        file = file
            .with_header("content-security-policy", HTML_POLICY)
            .with_header("referrer-policy", "no-referrer");
    }
    Ok(file)
}

pub(super) async fn copy_approved(active: i64, draft: i64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let source = approved_galleys()
        .filter(col("publication_id").eq(active))
        .select([db::raw!("{draft}")])
        .add_select([
            "label",
            "locale",
            "file_path",
            "mime_type",
            "file_size",
            "original_filename",
            "remote_url",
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
                "remote_url",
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
    if galleys()
        .filter(col("publication_id").eq(version) & col("is_approved").eq(false))
        .exists()
        .await?
    {
        laravel::validation::invalid!(galleys => "Approve or remove each pending galley before publishing.");
    }
    Ok(())
}

fn ordered(query: db::Builder) -> db::Builder {
    query.order_by("sequence").order_by("id")
}

fn galleys() -> db::Builder {
    let local = col("mime_type").is_in(FORMATS) & col("remote_url").is_null() & col("file_path").ne("");
    let external = col("remote_url").is_not_null();
    db::table("galleys").filter(col("deleted_at").is_null() & (local | external))
}

fn approved_galleys() -> db::Builder {
    galleys().filter(col("is_approved").eq(true))
}

fn version_galley(version: i64, galley: i64) -> db::Builder {
    galleys().filter(col("publication_id").eq(version) & col("id").eq(galley))
}

fn accessible_galleys(journal: i64, slug: Option<&str>, subscriber: bool) -> db::Builder {
    let versions = |access| {
        publications::readable_articles(journal, access)
            .when_some(slug, |query, slug| query.filter(col("slug").eq(slug)))
            .select(["current_publication_id"])
    };
    let files = approved_galleys().filter(col("publication_id").is_in(versions(subscriber)));
    if subscriber {
        return files.filter(col("remote_url").is_null() | col("publication_id").is_in(versions(false)));
    }
    files
}

fn serialize_external_host<S: Serializer>(url: &Option<String>, serializer: S) -> Result<S::Ok, S::Error> {
    url.as_deref()
        .and_then(external::url)
        .and_then(|url| url.host_str().map(str::to_owned))
        .serialize(serializer)
}

async fn next_sequence(version: i64) -> laravel::Result<i64> {
    db::table("galleys")
        .filter(col("publication_id").eq(version))
        .max::<i64>("sequence")
        .await?
        .unwrap_or(0)
        .checked_add(1)
        .or_abort(409)
}

async fn upload_format(file: &UploadedFile) -> laravel::Result<Option<&'static str>> {
    match file.content_type() {
        Some(PDF) => return Ok(Some(PDF)),
        Some(EPUB) => return Ok(Some(EPUB)),
        Some(MOBI) => return Ok(Some(MOBI)),
        _ => {}
    }
    let extension = file.client_extension().unwrap_or_default().to_ascii_lowercase();
    if !matches!(extension.as_str(), "html" | "htm" | "xhtml" | "xml") {
        return Ok(None);
    }
    let contents = file.bytes().await?;
    let Ok(text) = std::str::from_utf8(&contents) else {
        return Ok(None);
    };
    let text = text.trim_start_matches('\u{feff}');
    let format = match extension.as_str() {
        "html" | "htm" if text.trim_start().starts_with('<') && !text.contains('\0') => Some(HTML),
        "xhtml" if xml_document(text, Some("html")) => Some(XHTML),
        "xml" if xml_document(text, None) => Some(XML),
        _ => None,
    };
    Ok(format)
}

fn xml_document(text: &str, expected_root: Option<&str>) -> bool {
    use xmlparser::{ElementEnd, Token, Tokenizer};

    let mut elements = Vec::new();
    let mut root_seen = false;
    for token in Tokenizer::from(text) {
        match token {
            Ok(Token::ElementStart { prefix, local, .. }) => {
                if !root_seen && expected_root.is_some_and(|root| local.as_str() != root) {
                    return false;
                }
                root_seen = true;
                elements.push((prefix.as_str(), local.as_str()));
            }
            Ok(Token::ElementEnd {
                end: ElementEnd::Close(prefix, local),
                ..
            }) => {
                if elements.pop() != Some((prefix.as_str(), local.as_str())) {
                    return false;
                }
            }
            Ok(Token::ElementEnd {
                end: ElementEnd::Empty, ..
            }) => {
                elements.pop();
            }
            Err(_) => return false,
            _ => {}
        }
    }
    root_seen && elements.is_empty()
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
