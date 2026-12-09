use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::url;

use super::{journals, publications};

const SITEMAP_LIMIT: u64 = 50_000;
const JOURNAL_PATHS: &[&str] = &[
    "/current",
    "/archives",
    "/announcements",
    "/about/journal",
    "/editorial-board",
    "/submissions",
    "/contact",
];

pub async fn robots() -> Response {
    let rules = if laravel::config().app.env.is_production() {
        "Disallow: /admin\nDisallow: /author\nDisallow: /editor\nDisallow: /reviewer\nDisallow: /profile\nDisallow: /dashboard\nDisallow: /install\nDisallow: /notifications\n"
    } else {
        "Disallow: /\n"
    };
    format!("User-agent: *\n{rules}\nSitemap: {}\n", url::to("/sitemap.xml"))
        .with_header("content-type", "text/plain; charset=utf-8")
}

pub async fn sitemap(request: Request) -> laravel::Result<Response> {
    let journal = match journals::for_host(request.host().as_str()).await? {
        Some(journal) => Some(journal),
        None => journals::default_journal().await?,
    };
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    append_url(&mut xml, &url::to("/"), None);
    if let Some(journal) = journal {
        for path in JOURNAL_PATHS {
            append_url(&mut xml, &url::to(path), None);
        }

        let mut remaining = SITEMAP_LIMIT - 1 - JOURNAL_PATHS.len() as u64;
        for (query, make_url) in [
            (
                publications::articles(journal.id),
                article_url as fn(String) -> laravel::Result<String>,
            ),
            (publications::issues(journal.id), issue_url),
        ] {
            let rows: Vec<(String, Option<Date>)> = slugs(query, remaining)
                .select(["slug", "publication_date"])
                .get()
                .await?;
            remaining -= rows.len() as u64;
            for (slug, date) in rows {
                append_url(&mut xml, &make_url(slug)?, date);
            }
        }
        let pages: Vec<(String,)> = slugs(journals::published_pages(journal.id), remaining)
            .select(["slug"])
            .get()
            .await?;
        for (slug,) in pages {
            append_url(&mut xml, &url::route(journals::show, slug)?, None);
        }
    }
    xml.push_str("</urlset>\n");
    Ok(xml.with_header("content-type", "application/xml; charset=utf-8"))
}

fn slugs(query: db::Builder, limit: u64) -> db::Builder {
    query
        .filter(col("slug").is_not_null() & col("slug").ne(""))
        .order_by("id")
        .limit(limit)
}

fn article_url(slug: String) -> laravel::Result<String> {
    Ok(url::route(publications::article, slug)?)
}

fn issue_url(slug: String) -> laravel::Result<String> {
    Ok(url::route(publications::issue, slug)?)
}

fn append_url(xml: &mut String, url: &str, date: Option<Date>) {
    xml.push_str("  <url><loc>");
    for character in url.chars() {
        match character {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\'' => xml.push_str("&apos;"),
            character => xml.push(character),
        }
    }
    xml.push_str("</loc>");
    if let Some(date) = date {
        xml.push_str(&format!("<lastmod>{date}</lastmod>"));
    }
    xml.push_str("</url>\n");
}
