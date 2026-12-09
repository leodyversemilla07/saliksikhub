use std::collections::{HashMap, HashSet};

use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use super::{administration, journals};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct MenuItem {
    id: i64,
    parent_id: Option<i64>,
    label: String,
    url: Option<String>,
    journal_page_id: Option<i64>,
    location: String,
    position: i32,
    is_active: bool,
    open_in_new_tab: bool,
}

#[derive(db::FromRow, Serialize)]
struct LinkedPage {
    id: i64,
    title: String,
    slug: String,
    is_published: bool,
}

#[derive(db::FromRow)]
struct PublicMenuItem {
    id: i64,
    parent_id: Option<i64>,
    label: String,
    url: Option<String>,
    location: String,
    open_in_new_tab: bool,
    page_slug: Option<String>,
    page_kind: Option<String>,
}

#[derive(Clone, Serialize)]
struct Link {
    id: i64,
    label: String,
    url: Option<String>,
    open_in_new_tab: bool,
    children: Vec<Link>,
}

#[derive(Default, Serialize)]
pub struct Navigation {
    header: Vec<Link>,
    footer: Vec<Link>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Fields {
    #[validate(required, max_length(255))]
    label: String,
    #[validate(max_length(500))]
    url: Option<String>,
    journal_page_id: Option<i64>,
    parent_id: Option<i64>,
    #[validate(required, one_of("header", "footer", "both"))]
    location: String,
    #[validate(min_value(0))]
    position: Option<i32>,
    is_active: Option<bool>,
    #[serde(default)]
    open_in_new_tab: bool,
}

#[laravel::input]
pub struct Placement {
    id: i64,
    parent_id: Option<i64>,
    #[validate(min_value(0))]
    order: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Reordering {
    #[validate(required)]
    items: Vec<Placement>,
}

pub async fn index(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    let items = items(journal.id).await?;
    let pages: Vec<LinkedPage> = db::table("journal_pages")
        .filter(col("journal_id").eq(journal.id))
        .select(["id", "title", "slug", "is_published"])
        .order_by("title")
        .order_by("id")
        .get()
        .await?;
    Ok(inertia::render(
        "AdminMenus",
        props! { journal => journal, items => items, pages => pages },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<Fields>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    db::transaction(async |_| {
        lock(journal).await?;
        destination(journal, &form).await?;
        let menu = items(journal).await?;
        if let Some(parent) = form.parent_id
            && !menu.iter().any(|item| item.id == parent && item.parent_id.is_none())
        {
            laravel::validation::invalid!(parent_id => "Choose a top-level item in this journal.");
        }
        let position = form.position.unwrap_or_else(|| {
            menu.iter()
                .filter(|item| item.parent_id == form.parent_id)
                .map(|item| item.position)
                .max()
                .unwrap_or_default()
                .saturating_add(1)
        });
        let now = laravel::now().timestamp();
        rows(journal)
            .insert(values! {
                journal_id: journal, parent_id: form.parent_id, label: &form.label,
                url: form.url.as_deref(), journal_page_id: form.journal_page_id, location: &form.location,
                order: position, is_active: form.is_active.unwrap_or(true), open_in_new_tab: form.open_in_new_tab,
                created_at: now, updated_at: now,
            })
            .await?;
        Ok(())
    })
    .await?;
    Ok(redirect_to_menu(journal))
}

pub async fn update(
    user: Authenticated<User>,
    Params((journal, id)): Params<(i64, i64)>,
    Valid(form): Valid<Fields>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    db::transaction(async |_| {
        lock(journal).await?;
        let menu = items(journal).await?;
        let existing = menu.iter().find(|item| item.id == id).or_abort(404)?;
        destination(journal, &form).await?;
        // The edit form moves items through the reorder endpoint.
        rows(journal)
            .filter(col("id").eq(id))
            .update(values! {
                label: &form.label, url: form.url.as_deref(), journal_page_id: form.journal_page_id,
                location: &form.location, order: form.position.unwrap_or(existing.position),
                is_active: form.is_active.unwrap_or(existing.is_active), open_in_new_tab: form.open_in_new_tab,
                updated_at: laravel::now().timestamp(),
            })
            .await?;
        Ok(())
    })
    .await?;
    Ok(redirect_to_menu(journal))
}

pub async fn destroy(
    user: Authenticated<User>,
    Params((journal, id)): Params<(i64, i64)>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    db::transaction(async |_| {
        lock(journal).await?;
        if rows(journal).filter(col("id").eq(id)).delete().await? == 0 {
            return Err(laravel::abort(404));
        }
        Ok(())
    })
    .await?;
    Ok(redirect_to_menu(journal))
}

pub async fn reorder(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<Reordering>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    db::transaction(async |_| {
        lock(journal).await?;
        let mut parents: HashMap<_, _> = items(journal)
            .await?
            .into_iter()
            .map(|item| (item.id, item.parent_id))
            .collect();
        let mut seen = HashSet::new();
        for item in &form.items {
            if !seen.insert(item.id) || !parents.contains_key(&item.id) {
                laravel::validation::invalid!(items => "Each item must appear once and belong to this journal.");
            }
            parents.insert(item.id, item.parent_id);
        }
        for parent in parents.values().flatten() {
            if parents.get(parent) != Some(&None) {
                laravel::validation::invalid!(items => "Submenu items must point to a top-level item in this journal.");
            }
        }

        let now = laravel::now().timestamp();
        for item in form.items {
            rows(journal)
                .filter(col("id").eq(item.id))
                .update(values! {
                    parent_id: item.parent_id, order: item.order, updated_at: now,
                })
                .await?;
        }
        Ok(())
    })
    .await?;
    Ok(redirect_to_menu(journal))
}

pub async fn public_index(request: Request) -> laravel::Result<Json<Value>> {
    let navigation = match journals::current(&request).await? {
        Some(journal) => navigation(journal.id).await?,
        None => Navigation::default(),
    };
    Ok(Json(json!({ "menu": navigation.header })))
}

pub async fn navigation(journal: i64) -> laravel::Result<Navigation> {
    let items: Vec<PublicMenuItem> = db::table("journal_menus as m")
        .left_join(
            "journal_pages as p",
            col("p.id").eq(col("m.journal_page_id")) & col("p.journal_id").eq(journal) & col("p.is_published").eq(true),
        )
        .filter(col("m.journal_id").eq(journal) & col("m.is_active").eq(true))
        .select([
            "m.id",
            "m.parent_id",
            "m.label",
            "m.url",
            "m.location",
            "m.open_in_new_tab",
        ])
        .add_select([col("p.slug").alias("page_slug"), col("p.type").alias("page_kind")])
        .order_by("m.order")
        .order_by("m.id")
        .get()
        .await?;

    let mut children: HashMap<i64, Vec<Link>> = HashMap::new();
    let mut roots = Vec::new();
    for item in items {
        let url = item.url.filter(|url| allowed_url(url)).or_else(|| {
            item.page_slug.map(|slug| {
                if item.page_kind.as_deref() == Some("home") {
                    "/".to_owned()
                } else {
                    format!("/page/{slug}")
                }
            })
        });
        let link = Link {
            id: item.id,
            label: item.label,
            url,
            open_in_new_tab: item.open_in_new_tab,
            children: Vec::new(),
        };
        if let Some(parent) = item.parent_id {
            if link.url.is_some() {
                children.entry(parent).or_default().push(link);
            }
        } else {
            roots.push((item.location, link));
        }
    }

    let mut navigation = Navigation::default();
    for (location, mut root) in roots {
        root.children = children.remove(&root.id).unwrap_or_default();
        if root.url.is_none() && root.children.is_empty() {
            continue;
        }
        if location == "header" || location == "both" {
            navigation.header.push(root.clone());
        }
        if location == "footer" || location == "both" {
            navigation.footer.push(root);
        }
    }
    Ok(navigation)
}

async fn items(journal: i64) -> laravel::Result<Vec<MenuItem>> {
    Ok(rows(journal)
        .select([
            "id",
            "parent_id",
            "label",
            "url",
            "journal_page_id",
            "location",
            "is_active",
            "open_in_new_tab",
        ])
        .add_select([col("order").alias("position")])
        .order_by("order")
        .order_by("id")
        .get()
        .await?)
}

async fn destination(journal: i64, form: &Fields) -> laravel::Result<()> {
    match (&form.url, form.journal_page_id) {
        (None, None) => laravel::validation::invalid!(url => "Enter a URL or select a page."),
        (Some(url), _) if !allowed_url(url) => {
            laravel::validation::invalid!(url => "Enter an HTTP or HTTPS URL, an absolute site path, or a fragment.")
        }
        _ => {}
    }

    if let Some(page) = form.journal_page_id
        && !db::table("journal_pages")
            .filter(col("journal_id").eq(journal) & col("id").eq(page))
            .exists()
            .await?
    {
        laravel::validation::invalid!(journal_page_id => "Choose a page in this journal.");
    }
    Ok(())
}

pub(super) fn allowed_url(url: &str) -> bool {
    if url.is_empty() || url.trim() != url || url.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }
    url.starts_with('#')
        || (url.starts_with('/') && !url.starts_with("//"))
        || url
            .to_ascii_lowercase()
            .strip_prefix("https://")
            .is_some_and(|rest| !rest.is_empty())
        || url
            .to_ascii_lowercase()
            .strip_prefix("http://")
            .is_some_and(|rest| !rest.is_empty())
}

fn rows(journal: i64) -> db::Builder {
    db::table("journal_menus").filter(col("journal_id").eq(journal))
}

async fn lock(journal: i64) -> laravel::Result<()> {
    db::table("journals")
        .filter(col("id").eq(journal))
        .select(["id"])
        .lock_for_update()
        .first::<i64>()
        .await?
        .or_abort(404)?;
    Ok(())
}

fn redirect_to_menu(journal: i64) -> Redirect {
    Redirect::to(format!("/admin/journals/{journal}/cms/menus"))
}
