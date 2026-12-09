use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::civil::Date;
use serde::Serialize;

use super::journals;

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
    let article: Article = articles(journal.id)
        .filter(col("slug").eq(slug))
        .first()
        .await?
        .or_abort(404)?;
    Ok(inertia::render(
        "Article",
        props! { journal => journal, article => article },
    ))
}

pub async fn pdf(Params(slug): Params<String>, request: Request) -> laravel::Result<FileResponse> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let path = articles(journal.id)
        .filter(col("slug").eq(slug) & col("final_pdf_path").is_not_null())
        .value::<String>("final_pdf_path")
        .await?
        .or_abort(404)?;
    Ok(storage::response(&path)?
        .name("article.pdf")
        .content_type("application/pdf"))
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

fn issues(journal_id: i64) -> db::Builder {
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

fn articles(journal_id: i64) -> db::Builder {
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
        ])
        .add_select([
            col("abstract").alias("summary"),
            db::raw!("final_pdf_path IS NOT NULL").alias("has_pdf"),
        ])
}

fn page_number(page: Option<u64>) -> u64 {
    page.unwrap_or(1).clamp(1, 1_000_000)
}
