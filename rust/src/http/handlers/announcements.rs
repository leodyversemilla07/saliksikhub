use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use super::journals;

#[derive(db::FromRow, Serialize)]
struct Announcement {
    id: i64,
    title: String,
    slug: String,
    excerpt: Option<String>,
    is_pinned: bool,
    published_at: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
struct AnnouncementDetail {
    title: String,
    content: String,
    published_at: Option<Timestamp>,
    author: String,
}

#[laravel::query]
pub struct AnnouncementFilters {
    page: Option<u64>,
}

pub async fn index(Query(filters): Query<AnnouncementFilters>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = published(journal.id);
    let total = query.clone().count().await?;
    let announcements: Vec<Announcement> = query
        .select([
            "a.id",
            "a.title",
            "a.slug",
            "a.excerpt",
            "a.is_pinned",
            "a.published_at",
        ])
        .order_by(col("a.is_pinned").desc())
        .order_by(col("a.published_at").desc())
        .order_by(col("a.id").desc())
        .for_page(page, 10)
        .get()
        .await?;

    Ok(inertia::render(
        "Announcements",
        props! {
            journal => journal, announcements => announcements, page => page, lastPage => total.div_ceil(10).max(1),
        },
    ))
}

pub async fn show(Params(slug): Params<String>, request: Request) -> laravel::Result<Page> {
    let journal = journals::current(&request).await?.or_abort(404)?;
    let announcement: AnnouncementDetail = published(journal.id)
        .filter(col("a.slug").eq(slug))
        .join("users as u", col("u.id").eq(col("a.user_id")))
        .select(["a.title", "a.content", "a.published_at"])
        .add_select([col("u.name").alias("author")])
        .first()
        .await?
        .or_abort(404)?;

    Ok(inertia::render(
        "Announcement",
        props! { journal => journal, announcement => announcement },
    ))
}

fn published(journal_id: i64) -> db::Builder {
    db::table("announcements as a")
        .filter(col("a.journal_id").eq(journal_id) & col("a.is_published").eq(true))
        .filter(col("a.published_at").is_null() | col("a.published_at").le(laravel::now()))
        .filter(col("a.expires_at").is_null() | col("a.expires_at").gt(laravel::now()))
}
