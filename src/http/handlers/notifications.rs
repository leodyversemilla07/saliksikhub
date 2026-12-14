use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::User;

const USER_TYPE: &str = "App\\Models\\User";

#[derive(db::FromRow)]
struct Entry {
    id: String,
    data: Value,
    read_at: Option<Timestamp>,
    created_at: Option<Timestamp>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Notification {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    title: String,
    message: String,
    time: Option<Timestamp>,
    read: bool,
    action_url: Option<String>,
    action_label: &'static str,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

pub async fn index(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Page> {
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = owned(user.id);
    let total = query.count().await?;
    let unread_count = query.clone().filter(col("read_at").is_null()).count().await?;
    let entries: Vec<Entry> = sorted(query).for_page(page, 15).get().await?;
    let notifications: Vec<_> = entries.into_iter().map(view).collect();

    Ok(inertia::render(
        "Notifications",
        props! {
            notifications => notifications, unreadCount => unread_count, page => page, lastPage => total.div_ceil(15).max(1),
        },
    ))
}

pub(super) async fn unread_count(user: u64) -> laravel::Result<u64> {
    owned(user).filter(col("read_at").is_null()).count().await
}

pub async fn recent(user: Authenticated<User>) -> laravel::Result<Json<Value>> {
    let query = owned(user.id);
    let unread_count = query.clone().filter(col("read_at").is_null()).count().await?;
    let entries: Vec<Entry> = sorted(query).limit(5).get().await?;
    let notifications: Vec<_> = entries.into_iter().map(view).collect();
    Ok(Json(
        json!({ "notifications": notifications, "unreadCount": unread_count }),
    ))
}

pub async fn read(
    user: Authenticated<User>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let notification = owned(user.id).filter(col("id").eq(id));
    if !notification.exists().await? {
        return Err(laravel::abort(404));
    }
    mark_read(notification).await?;
    Ok(read_response(&request))
}

pub async fn read_all(user: Authenticated<User>, request: Request) -> laravel::Result<Response> {
    mark_read(owned(user.id)).await?;
    Ok(read_response(&request))
}

pub async fn open(
    user: Authenticated<User>,
    Params(id): Params<String>,
    session: Session,
) -> laravel::Result<Redirect> {
    let query = owned(user.id).filter(col("id").eq(id));
    let entry: Entry = query
        .clone()
        .select(["id", "data", "read_at", "created_at"])
        .first()
        .await?
        .or_abort(404)?;
    let path = action_url(&entry.data).or_abort(404)?;
    if let Some(journal) = entry.data["journal_id"].as_i64() {
        let active = db::table("journals")
            .filter(col("id").eq(journal) & col("is_active").eq(true))
            .exists()
            .await?;
        if !active {
            return Err(laravel::abort(404));
        }
        session.put("selected_journal_id", journal);
    }
    mark_read(query).await?;
    Ok(Redirect::to(path))
}

pub(crate) async fn to_user(
    user: i64,
    journal: i64,
    kind: &str,
    title: &str,
    message: &str,
    path: &str,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::table("notifications")
        .insert(values! {
            id: laravel::str::uuid().to_string(), type: kind, notifiable_type: USER_TYPE,
            notifiable_id: user, data: db::Value::json(json!({
                "type": kind, "title": title, "message": message, "action_url": path, "journal_id": journal,
            })),
            created_at: now, updated_at: now,
        })
        .await?;
    Ok(())
}

pub(super) async fn to_author(
    journal: i64,
    manuscript: i64,
    kind: &str,
    title: &str,
    message: &str,
) -> laravel::Result<()> {
    let (author, manuscript_title): (i64, String) = db::table("manuscripts")
        .filter(col("id").eq(manuscript) & col("journal_id").eq(journal))
        .select(["user_id", "title"])
        .first()
        .await?
        .or_abort(404)?;
    let path = format!("/author/manuscripts/{manuscript}");
    let message = format!("{message} “{manuscript_title}”.");
    to_user(author, journal, kind, title, &message, &path).await
}

pub(super) async fn to_editors(
    journal: i64,
    manuscript: i64,
    actor: u64,
    kind: &str,
    title: &str,
    message: &str,
) -> laravel::Result<()> {
    let assignments = db::table("journal_user")
        .filter(
            col("journal_id").eq(journal)
                & col("is_active").eq(true)
                & col("role").is_in(["managing_editor", "editor_in_chief", "associate_editor"]),
        )
        .select(["user_id"]);
    let editors: Vec<i64> = db::table("users")
        .filter(
            col("email_verified_at").is_not_null()
                & col("id").ne(actor)
                & (col("role").eq("super_admin") | col("id").is_in(assignments)),
        )
        .select(["id"])
        .get()
        .await?;
    if editors.is_empty() {
        return Ok(());
    }
    let manuscript_title = db::table("manuscripts")
        .filter(col("id").eq(manuscript) & col("journal_id").eq(journal))
        .value::<String>("title")
        .await?
        .or_abort(404)?;
    let path = format!("/editor/manuscripts/{manuscript}");
    let message = format!("{message} “{manuscript_title}”.");
    for editor in editors {
        to_user(editor, journal, kind, title, &message, &path).await?;
    }
    Ok(())
}

fn owned(user: u64) -> db::Builder {
    db::table("notifications").filter(col("notifiable_type").eq(USER_TYPE) & col("notifiable_id").eq(user))
}

fn sorted(query: db::Builder) -> db::Builder {
    query
        .select(["id", "data", "read_at", "created_at"])
        .order_by(col("created_at").desc())
        .order_by(col("id").desc())
}

async fn mark_read(query: db::Builder) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    query
        .filter(col("read_at").is_null())
        .update(values! { read_at: now, updated_at: now })
        .await?;
    Ok(())
}

fn read_response(request: &Request) -> Response {
    if request.headers().contains_key("x-inertia") {
        Redirect::to("/notifications").into_response()
    } else {
        Json(json!({ "success": true })).into_response()
    }
}

fn view(entry: Entry) -> Notification {
    let action = action_url(&entry.data);
    let kind = entry.data["type"].as_str().unwrap_or("system");
    let default_title = match kind {
        "status_change" => "Manuscript status changed",
        "revision_submitted" => "Revised manuscript submitted",
        "subscription_renewal_reminder" => "Journal subscription renewal reminder",
        _ => "Journal notification",
    };
    Notification {
        id: entry.id,
        kind: kind.to_owned(),
        title: entry.data["title"].as_str().unwrap_or(default_title).to_owned(),
        message: entry.data["message"]
            .as_str()
            .unwrap_or("You have a new notification.")
            .to_owned(),
        time: entry.created_at,
        read: entry.read_at.is_some(),
        action_url: action,
        action_label: if kind == "subscription_renewal_reminder" {
            "View subscriptions"
        } else {
            "View details"
        },
    }
}

fn action_url(data: &Value) -> Option<String> {
    if data["type"].as_str() == Some("subscription_renewal_reminder") {
        return Some(match data["journal_id"].as_u64() {
            Some(journal) => format!("/journals/{journal}/subscriptions"),
            None => "/my/subscriptions".to_owned(),
        });
    }
    data["action_url"]
        .as_str()
        .filter(|url| {
            let standard = ["/author/manuscripts/", "/editor/manuscripts/", "/reviewer/reviews/"]
                .iter()
                .any(|prefix| url.strip_prefix(prefix).is_some_and(|id| id.parse::<u64>().is_ok()));
            standard
                || (data["type"].as_str() == Some("copyediting_assigned")
                    && url
                        .strip_prefix("/editor/manuscripts/")
                        .and_then(|path| path.strip_suffix("/copyediting"))
                        .is_some_and(|id| id.parse::<u64>().is_ok()))
                || (data["type"].as_str() == Some("review_discussion")
                    && url
                        .strip_prefix("/reviewer/reviews/")
                        .and_then(|path| path.strip_suffix("/conversation"))
                        .is_some_and(|id| id.parse::<u64>().is_ok()))
                || (data["type"].as_str() == Some("stage_discussion")
                    && ["/author/manuscripts/", "/editor/manuscripts/"].iter().any(|prefix| {
                        url.strip_prefix(prefix)
                            .and_then(|path| path.split_once("/discussions/"))
                            .is_some_and(|(id, thread)| id.parse::<u64>().is_ok() && thread.parse::<u64>().is_ok())
                    }))
        })
        .map(str::to_owned)
}
