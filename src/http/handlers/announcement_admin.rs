use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Str;
use laravel::time::{Timestamp, civil::DateTime};
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::administration;
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Announcement {
    id: i64,
    slug: String,
    title: String,
    content: String,
    excerpt: Option<String>,
    kind: String,
    is_pinned: bool,
    is_published: bool,
    published_at: Option<Timestamp>,
    expires_at: Option<Timestamp>,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Fields {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    content: String,
    #[validate(max_length(500))]
    excerpt: Option<String>,
    #[validate(required, one_of("general", "call_for_papers", "event", "maintenance", "policy"))]
    kind: String,
    #[serde(default)]
    is_pinned: bool,
    #[serde(default)]
    is_published: bool,
    published_at: Option<DateTime>,
    expires_at: Option<DateTime>,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = administration::current(&user, &request).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = announcements(journal.id);
    let total = query.count().await?;
    let announcements: Vec<Announcement> = query
        .order_by(col("is_pinned").desc())
        .order_by(col("published_at").desc())
        .order_by(col("id").desc())
        .for_page(page, 15)
        .get()
        .await?;
    Ok(inertia::render(
        "AdminAnnouncements",
        props! {
            journal => journal, announcements => announcements, page => page, lastPage => total.div_ceil(15).max(1),
        },
    ))
}

pub async fn create(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let journal = administration::current(&user, &request).await?;
    Ok(inertia::render(
        "AdminAnnouncement",
        props! { journal => journal, announcement => None::<Announcement> },
    ))
}

pub async fn edit(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = administration::current(&user, &request).await?;
    let announcement: Announcement = announcements(journal.id)
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    Ok(inertia::render(
        "AdminAnnouncement",
        props! { journal => journal, announcement => announcement },
    ))
}

pub async fn store(user: Authenticated<User>, form: ValidRequest<Fields>) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, form.request()).await?;
    let now = laravel::now().timestamp();
    let (published, expires) = dates(&form, None, now)?;
    let stem: String = form.title.slug().chars().take(180).collect();
    let slug = format!("{stem}-{}", laravel::str::ulid().to_string().to_lowercase());
    announcements(journal.id)
        .insert(values! {
            journal_id: journal.id, user_id: user.id, slug: slug, title: &form.title,
            content: &form.content, excerpt: form.excerpt.as_deref(), type: &form.kind,
            is_pinned: form.is_pinned, is_published: form.is_published, published_at: published,
            expires_at: expires, created_at: now, updated_at: now,
        })
        .await?;
    Ok(Redirect::to("/admin/announcements"))
}

pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Fields>,
) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, form.request()).await?;
    let target = announcements(journal.id).filter(col("id").eq(id));
    let old: Announcement = target.first().await?.or_abort(404)?;
    let now = laravel::now().timestamp();
    let (published, expires) = dates(&form, old.published_at, now)?;
    let updated = target
        .update(values! {
            title: &form.title, content: &form.content, excerpt: form.excerpt.as_deref(), type: &form.kind,
            is_pinned: form.is_pinned, is_published: form.is_published, published_at: published,
            expires_at: expires, updated_at: now,
        })
        .await?;
    if updated == 0 {
        return Err(laravel::abort(404));
    }
    Ok(Redirect::to("/admin/announcements"))
}

pub async fn destroy(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, &request).await?;
    if announcements(journal.id).filter(col("id").eq(id)).delete().await? == 0 {
        return Err(laravel::abort(404));
    }
    Ok(Redirect::to("/admin/announcements"))
}

fn announcements(journal: i64) -> db::Builder {
    db::table("announcements")
        .filter(col("journal_id").eq(journal))
        .select([
            "id",
            "slug",
            "title",
            "content",
            "excerpt",
            "is_pinned",
            "is_published",
            "published_at",
            "expires_at",
        ])
        .add_select([col("type").alias("kind")])
}

fn dates(
    form: &Fields,
    previous: Option<Timestamp>,
    now: Timestamp,
) -> laravel::Result<(Option<Timestamp>, Option<Timestamp>)> {
    let utc = |date: DateTime| date.in_tz("UTC").map(|value| value.timestamp());
    let published = form
        .published_at
        .map(utc)
        .transpose()?
        .or(previous)
        .or_else(|| form.is_published.then_some(now));
    let expires = form.expires_at.map(utc).transpose()?;
    if expires
        .zip(published)
        .is_some_and(|(expires, published)| expires <= published)
    {
        laravel::validation::invalid!(expires_at => "Expiry must be after the publish date.");
    }
    Ok((published, expires))
}
