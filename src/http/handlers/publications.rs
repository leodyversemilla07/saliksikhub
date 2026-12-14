use laravel::db::{self, col};
use laravel::head::{self, Head, OgType, schema::Thing};
use laravel::http::{IntoResponse, Response};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::json;

use super::{galleys, journals};
use crate::http::middleware::record_usage::Usage;
use crate::subscriptions;

#[derive(db::FromRow, Serialize)]
struct Issue {
    id: i64,
    slug: Option<String>,
    issue_title: String,
    volume_number: i64,
    issue_number: i64,
    description: String,
    publication_date: Option<Date>,
    doi: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct Article {
    id: i64,
    #[serde(skip)]
    current_publication_id: Option<i64>,
    slug: Option<String>,
    title: String,
    authors: String,
    #[serde(rename = "abstract")]
    summary: String,
    keywords: String,
    publication_date: Option<Date>,
    doi: Option<String>,
    page_range: Option<String>,
    has_pdf: bool,
}

#[derive(db::FromRow)]
struct ArticleVersion {
    version_major: i64,
    version_minor: i64,
    version_stage: String,
    access_status: String,
    date_retracted: Option<Date>,
    retraction_reason: Option<String>,
}

#[derive(Serialize)]
struct RetractionNotice {
    date: Option<Date>,
    reason: Option<String>,
}

#[laravel::query]
pub struct ArchiveFilters {
    page: Option<u64>,
}

#[laravel::query]
pub struct SearchFilters {
    q: Option<String>,
    page: Option<u64>,
}

pub async fn archives(Query(filters): Query<ArchiveFilters>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let page = page_number(filters.page);
    let query = issues(journal.id);
    let total = query.count().await?;
    let issues: Vec<Issue> = query
        .order_by(col("volume_number").desc())
        .order_by(col("issue_number").desc())
        .order_by(col("id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "Archive",
        props! {
            journal => journal, issues => issues, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn current(request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let issue = issues(journal.id)
        .order_by(db::raw!("CASE WHEN publication_date IS NULL THEN 1 ELSE 0 END"))
        .order_by(col("publication_date").desc())
        .order_by(col("id").desc())
        .first()
        .await?;
    render_issue(journal, issue).await
}

pub async fn issue(Params(slug): Params<String>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let issue = issues(journal.id)
        .filter(col("slug").eq(slug))
        .first()
        .await?
        .or_abort(404)?;
    render_issue(journal, Some(issue)).await
}

pub async fn article(Params(slug): Params<String>, request: Request) -> laravel::Result<Response> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    render_article(journal, slug, None, &request).await
}

pub async fn permanent_article(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    let (journal, slug) = publication_location(id).await?;
    render_article(journal, slug, Some(id), &request).await
}

async fn render_article(
    journal: journals::Journal,
    slug: String,
    permanent: Option<i64>,
    request: &Request,
) -> laravel::Result<Response> {
    let mut article: Article = discovery_articles(journal.id)
        .filter(col("slug").eq(&slug))
        .first()
        .await?
        .or_abort(404)?;
    let version = if let Some(current) = article.current_publication_id {
        db::table("publications")
            .filter(col("id").eq(current) & col("manuscript_id").eq(article.id))
            .select([
                "version_major",
                "version_minor",
                "version_stage",
                "access_status",
                "date_retracted",
                "retraction_reason",
            ])
            .first::<ArticleVersion>()
            .await?
    } else {
        None
    };
    let retraction = version
        .as_ref()
        .filter(|version| version.version_stage == "retracted")
        .map(|version| RetractionNotice {
            date: version.date_retracted,
            reason: version.retraction_reason.clone(),
        });
    let subscriber_article = retraction.is_none()
        && version
            .as_ref()
            .is_some_and(|version| version.access_status == "subscription");
    let subscriber = subscriber_article && subscriptions::can_read(journal.id, request).await?;
    let requires_subscription = subscriber_article && !subscriber;
    let show_plans = requires_subscription && crate::payments::subscriptions::is_available(journal.id).await?;
    let show_sign_in = requires_subscription && request.user::<crate::models::User>().await?.is_none();
    let galleys = match (article.current_publication_id, retraction.is_none()) {
        (Some(version), true) => galleys::reader_galleys(journal.id, &slug, version, subscriber).await?,
        _ => Vec::new(),
    };
    if retraction.is_some() {
        article.has_pdf = false;
        article.summary.clear();
        article.keywords.clear();
    } else if galleys.iter().any(galleys::ReaderGalley::is_local_pdf) {
        article.has_pdf = true;
    } else if article.has_pdf {
        article.has_pdf = readable_articles(journal.id, subscriber)
            .filter(col("id").eq(article.id))
            .exists()
            .await?;
    }
    let pdf_base = permanent.map(|id| format!("/publications/{id}"));
    set_article_head(
        &journal,
        &article,
        slug,
        permanent,
        retraction.is_some(),
        !subscriber_article,
    )?;
    let usage = retraction.is_none().then_some(Usage::Article(article.id));
    let page = inertia::render(
        "Article",
        props! { journal => journal, article => article, galleys => galleys,
        version => version.map(|version| format!("{}.{}", version.version_major, version.version_minor)),
        retraction => retraction, pdfBase => pdf_base,
        requiresSubscription => requires_subscription, showSubscriptionSignIn => show_sign_in,
        showSubscriptionPlans => show_plans },
    );
    let mut response = match usage {
        Some(usage) => usage.response(page),
        None => page.into_response(),
    };
    if subscriber_article {
        response
            .headers_mut()
            .insert("cache-control", "private, no-store".parse().expect("valid header"));
    }
    Ok(response)
}

fn set_article_head(
    journal: &journals::Journal,
    article: &Article,
    slug: String,
    permanent: Option<i64>,
    retracted: bool,
    index_pdf: bool,
) -> laravel::Result<()> {
    let url = match permanent {
        Some(id) => super::metadata::resource_url(id),
        None => laravel::url::route(self::article, &slug)?,
    };
    let description: String = article
        .summary
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect();
    let title = if retracted {
        format!("Retracted: {}", article.title)
    } else {
        article.title.clone()
    };
    let mut head = Head::new()
        .exact_title(format!("{title} · {}", journal.name))
        .canonical_url(&url)
        .og_type(OgType::Article)
        .meta("citation_title", &article.title)
        .meta("citation_journal_title", &journal.name);
    let mut schema = Thing::new("ScholarlyArticle")
        .set("headline", &article.title)
        .set("url", &url)
        .set("isPartOf", json!({ "@type": "Periodical", "name": journal.name }));
    if !description.is_empty() {
        head = head.description(&description);
        schema = schema.set("description", description);
    }
    let author_names =
        serde_json::from_str::<Vec<String>>(&article.authors).unwrap_or_else(|_| vec![article.authors.clone()]);
    let author_names: Vec<_> = author_names
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    if let [name] = author_names.as_slice() {
        head = head.meta("citation_author", *name);
    }
    if !author_names.is_empty() {
        let authors: Vec<_> = author_names
            .iter()
            .map(|name| json!({ "@type": "Person", "name": name }))
            .collect();
        schema = schema.set("author", authors);
    }
    if let Some(date) = article.publication_date {
        let date = date.to_string();
        head = head.meta("citation_publication_date", date.replace('-', "/"));
        schema = schema.set("datePublished", date);
    }
    if let Some(doi) = article.doi.as_deref().filter(|doi| !doi.is_empty()) {
        head = head.meta("citation_doi", doi);
        schema = schema.set("identifier", doi);
    }
    if let Some(issn) = journal.issn.as_deref().or(journal.eissn.as_deref()) {
        head = head.meta("citation_issn", issn);
    }
    if article.has_pdf && index_pdf {
        let pdf_url = match permanent {
            Some(id) => format!("{}/pdf", super::metadata::resource_url(id)),
            None => laravel::url::route(pdf, slug)?,
        };
        head = head.meta("citation_pdf_url", pdf_url);
    }
    head::merge(head.schema(schema));
    Ok(())
}

pub async fn pdf(Params(slug): Params<String>, request: Request) -> laravel::Result<Response> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    article_pdf(journal.id, slug, &request).await
}

pub async fn permanent_pdf(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    let (journal, slug) = publication_location(id).await?;
    article_pdf(journal.id, slug, &request).await
}

async fn article_pdf(journal: i64, slug: String, request: &Request) -> laravel::Result<Response> {
    let subscriber = subscriptions::can_read(journal, request).await?;
    let (manuscript, proof, galley_path, galley): (i64, Option<String>, Option<String>, Option<i64>) =
        readable_articles(journal, subscriber)
            .filter(col("slug").eq(slug))
            .select((
                "id",
                "final_pdf_path",
                galleys::primary("file_path").alias("galley_path"),
                galleys::primary("id").alias("galley_id"),
            ))
            .first()
            .await?
            .or_abort(404)?;
    let usage = Usage::FullText { manuscript, galley };
    if let Some(path) = galley_path {
        return Ok(usage.response(galleys::serve(&path)?));
    }
    let path = proof.or_abort(404)?;
    Ok(usage.response(
        storage::response(&path)?
            .name("article.pdf")
            .content_type("application/pdf")
            .with_header("cache-control", "private, no-store"),
    ))
}

pub async fn galley(
    Params((slug, galley)): Params<(String, i64)>,
    Query(options): Query<galleys::Delivery>,
    request: Request,
) -> laravel::Result<Response> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    article_galley(
        journal.id,
        &slug,
        galley,
        options.download.unwrap_or_default(),
        &request,
    )
    .await
}

pub async fn permanent_galley(
    Params((id, galley)): Params<(i64, i64)>,
    Query(options): Query<galleys::Delivery>,
    request: Request,
) -> laravel::Result<Response> {
    let (journal, slug) = publication_location(id).await?;
    article_galley(
        journal.id,
        &slug,
        galley,
        options.download.unwrap_or_default(),
        &request,
    )
    .await
}

async fn article_galley(
    journal: i64,
    slug: &str,
    galley: i64,
    download: bool,
    request: &Request,
) -> laravel::Result<Response> {
    let subscriber = subscriptions::can_read(journal, request).await?;
    galleys::public_response(galleys::public_files(journal, slug, subscriber), galley, download).await
}

async fn publication_location(id: i64) -> laravel::Result<(journals::Journal, String)> {
    let (journal, slug): (i64, String) = db::table("manuscripts")
        .filter(col("id").eq(id) & col("journal_id").is_not_null() & col("slug").is_not_null())
        .select(["journal_id", "slug"])
        .first()
        .await?
        .or_abort(404)?;
    Ok((journals::by_id(journal).await?, slug))
}

pub async fn search(Query(filters): Query<SearchFilters>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let term: String = filters.q.as_deref().unwrap_or("").trim().chars().take(250).collect();
    let page = page_number(filters.page);
    let (total, articles) = if term.is_empty() {
        (0, Vec::new())
    } else {
        let query = articles(journal.id).filter(
            col("title").contains(&term)
                | col("authors").contains(&term)
                | col("abstract").contains(&term)
                | col("keywords").contains(&term),
        );
        let total = query.count().await?;
        let articles: Vec<Article> = query
            .order_by(db::raw!("CASE WHEN publication_date IS NULL THEN 1 ELSE 0 END"))
            .order_by(col("publication_date").desc())
            .order_by(col("id").desc())
            .for_page(page, 20)
            .get()
            .await?;
        (total, articles)
    };

    Ok(inertia::render(
        "Search",
        props! {
            journal => journal, articles => articles, term => term, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

async fn render_issue(journal: journals::Journal, issue: Option<Issue>) -> laravel::Result<Page> {
    let articles: Vec<Article> = match &issue {
        Some(issue) => {
            articles(journal.id)
                .filter(col("issue_id").eq(issue.id))
                .order_by("id")
                .get()
                .await?
        }
        None => Vec::new(),
    };

    Ok(inertia::render(
        "Issue",
        props! { journal => journal, issue => issue, articles => articles },
    ))
}

pub(super) fn issues(journal_id: i64) -> db::Builder {
    db::table("issues")
        .filter(col("journal_id").eq(journal_id) & released_issue("status", "publication_date"))
        .select([
            "id",
            "slug",
            "issue_title",
            "volume_number",
            "issue_number",
            "description",
            "publication_date",
            "doi",
        ])
}

pub(super) fn released_issue(status: &str, publication_date: &str) -> db::Condition {
    col(status).eq("published") & (col(publication_date).is_null() | col(publication_date).le(laravel::now().date()))
}

pub(super) fn articles(journal_id: i64) -> db::Builder {
    catalog_articles(journal_id).filter(visible_release())
}

pub(super) fn discovery_articles(journal_id: i64) -> db::Builder {
    catalog_articles(journal_id)
        .filter(visible_release() | col("current_publication_id").is_in(retracted_publications()))
}

pub(super) fn released_article() -> db::Condition {
    col("manuscripts.status").is_in(["published", "published_online_first"])
        & (visible_release() | col("manuscripts.current_publication_id").is_in(retracted_publications()))
}

fn visible_release() -> db::Condition {
    col("manuscripts.current_publication_id").is_null()
        | col("manuscripts.current_publication_id").is_in(active_publications())
}

fn catalog_articles(journal_id: i64) -> db::Builder {
    db::table("manuscripts")
        .filter(col("journal_id").eq(journal_id) & col("status").is_in(["published", "published_online_first"]))
        .select([
            "id",
            "slug",
            "title",
            "authors",
            "keywords",
            "publication_date",
            "doi",
            "page_range",
            "current_publication_id",
        ])
        .add_select([
            col("abstract").alias("summary"),
            db::raw!("final_pdf_path IS NOT NULL").alias("has_pdf"),
        ])
}

fn active_publications() -> db::Builder {
    db::table("publications")
        .filter(col("manuscript_id").eq(col("manuscripts.id")) & col("status").eq("published"))
        .filter(col("deleted_at").is_null() & col("version_stage").ne("retracted"))
        .select(["id"])
}

fn retracted_publications() -> db::Builder {
    db::table("publications")
        .filter(col("manuscript_id").eq(col("manuscripts.id")) & col("version_stage").eq("retracted"))
        .filter(col("deleted_at").is_null())
        .select(["id"])
}

pub(super) fn readable_articles(journal: i64, subscriber: bool) -> db::Builder {
    let mut access = col("access_status").eq("open")
        | (col("access_status").eq("embargo") & col("embargo_date").le(laravel::now().date()));
    if subscriber {
        access |= col("access_status").eq("subscription");
    }
    let readable = active_publications().filter(access);
    articles(journal).filter(col("current_publication_id").is_null() | col("current_publication_id").is_in(readable))
}

fn page_number(page: Option<u64>) -> u64 {
    page.unwrap_or(1).clamp(1, 1_000_000)
}
