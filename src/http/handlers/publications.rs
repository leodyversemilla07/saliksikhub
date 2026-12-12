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

pub async fn article(Params(slug): Params<String>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let mut article: Article = catalog_articles(journal.id)
        .filter(visible_release() | col("current_publication_id").is_in(retracted_publications()))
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
    let galleys = match (article.current_publication_id, retraction.is_none()) {
        (Some(version), true) => galleys::reader_galleys(journal.id, &slug, version).await?,
        _ => Vec::new(),
    };
    if retraction.is_some() {
        article.has_pdf = false;
        article.summary.clear();
        article.keywords.clear();
    } else if !galleys.is_empty() {
        article.has_pdf = true;
    } else if article.has_pdf {
        article.has_pdf = readable_articles(journal.id)
            .filter(col("id").eq(article.id))
            .exists()
            .await?;
    }
    set_article_head(&journal, &article, slug, retraction.is_some())?;
    Ok(inertia::render(
        "Article",
        props! { journal => journal, article => article, galleys => galleys,
        version => version.map(|version| format!("{}.{}", version.version_major, version.version_minor)), retraction => retraction },
    ))
}

fn set_article_head(
    journal: &journals::Journal,
    article: &Article,
    slug: String,
    retracted: bool,
) -> laravel::Result<()> {
    let url = laravel::url::route(self::article, &slug)?;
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
    if article.has_pdf {
        head = head.meta("citation_pdf_url", laravel::url::route(pdf, slug)?);
    }
    head::merge(head.schema(schema));
    Ok(())
}

pub async fn pdf(Params(slug): Params<String>, request: Request) -> laravel::Result<Response> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let (proof, galley): (Option<String>, Option<String>) = readable_articles(journal.id)
        .filter(col("slug").eq(slug))
        .select(("final_pdf_path", galleys::primary_path().alias("galley_path")))
        .first()
        .await?
        .or_abort(404)?;
    if let Some(path) = galley {
        return galleys::serve(&path);
    }
    let path = proof.or_abort(404)?;
    Ok(storage::response(&path)?
        .name("article.pdf")
        .content_type("application/pdf")
        .with_header("cache-control", "private, no-store"))
}

pub async fn galley(Params((slug, galley)): Params<(String, i64)>, request: Request) -> laravel::Result<Response> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let path = galleys::public_pdfs(journal.id, &slug)
        .filter(col("id").eq(galley))
        .value::<String>("file_path")
        .await?
        .or_abort(404)?;
    galleys::serve(&path)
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
        .filter(col("journal_id").eq(journal_id) & col("status").eq("published"))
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

pub(super) fn articles(journal_id: i64) -> db::Builder {
    catalog_articles(journal_id).filter(visible_release())
}

fn visible_release() -> db::Condition {
    col("current_publication_id").is_null() | col("current_publication_id").is_in(active_publications())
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

pub(super) fn readable_articles(journal: i64) -> db::Builder {
    let open = active_publications().filter(
        col("access_status").eq("open")
            | (col("access_status").eq("embargo") & col("embargo_date").le(laravel::now().date())),
    );
    articles(journal).filter(col("current_publication_id").is_null() | col("current_publication_id").is_in(open))
}

fn page_number(page: Option<u64>) -> u64 {
    page.unwrap_or(1).clamp(1, 1_000_000)
}
