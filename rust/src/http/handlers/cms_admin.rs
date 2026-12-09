use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Str;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::Value;

use super::administration;
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct CmsPage {
    id: i64,
    title: String,
    slug: String,
    kind: String,
    meta_description: Option<String>,
    meta_keywords: Option<String>,
    is_published: bool,
    show_in_menu: bool,
    menu_order: i32,
}

#[derive(db::FromRow, Serialize)]
struct Section {
    id: i64,
    name: String,
    kind: String,
    content: Option<Value>,
    settings: Option<Value>,
    position: i32,
    is_visible: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PageFields {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    #[validate(
        required,
        one_of("home", "about", "editorial_board", "submission_guidelines", "contact", "custom")
    )]
    kind: String,
    #[validate(max_length(500))]
    meta_description: Option<String>,
    #[validate(max_length(255))]
    meta_keywords: Option<String>,
    #[serde(default)]
    is_published: bool,
    #[serde(default)]
    show_in_menu: bool,
    #[validate(min_value(0))]
    menu_order: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SectionFields {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required, max_length(255))]
    kind: String,
    content: Option<String>,
    settings: Option<String>,
    #[validate(min_value(0))]
    position: Option<i32>,
    #[serde(default)]
    is_visible: bool,
}

pub async fn index(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    let pages: Vec<CmsPage> = pages(journal.id).order_by("menu_order").order_by("id").get().await?;
    Ok(inertia::render(
        "AdminCmsPages",
        props! { journal => journal, pages => pages },
    ))
}

pub async fn create(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    Ok(inertia::render(
        "AdminCmsPage",
        props! {
            journal => journal, page => None::<CmsPage>, sections => Vec::<Section>::new(),
        },
    ))
}

pub async fn edit(user: Authenticated<User>, Params((journal, page)): Params<(i64, i64)>) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    let page = find_page(journal.id, page).await?;
    let sections: Vec<Section> = sections(page.id).order_by("order").order_by("id").get().await?;
    Ok(inertia::render(
        "AdminCmsPage",
        props! { journal => journal, page => page, sections => sections },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    form: ValidRequest<PageFields>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    let slug = page_slug(&form)?;
    check_slug(journal.id, None, &slug).await?;
    let now = laravel::now().timestamp();
    let position = match form.menu_order {
        Some(position) => position,
        None => pages(journal.id)
            .max::<i32>("menu_order")
            .await?
            .unwrap_or_default()
            .saturating_add(1),
    };
    let id = pages(journal.id)
        .insert_get_id(
            values! {
                journal_id: journal.id, title: &form.title, slug: slug, type: &form.kind,
                meta_description: form.meta_description.as_deref(), meta_keywords: form.meta_keywords.as_deref(),
                is_published: form.is_published, show_in_menu: form.show_in_menu, menu_order: position,
                created_at: now, updated_at: now,
            },
            "id",
        )
        .await?;
    Ok(page_redirect(journal.id, id))
}

pub async fn update(
    user: Authenticated<User>,
    Params((journal, page)): Params<(i64, i64)>,
    form: ValidRequest<PageFields>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    let existing = find_page(journal.id, page).await?;
    let slug = if form.slug.is_some() {
        page_slug(&form)?
    } else {
        existing.slug
    };
    check_slug(journal.id, Some(page), &slug).await?;
    let updated = pages(journal.id)
        .filter(col("id").eq(page))
        .update(values! {
            title: &form.title, slug: slug, type: &form.kind,
            meta_description: form.meta_description.as_deref(), meta_keywords: form.meta_keywords.as_deref(),
            is_published: form.is_published, show_in_menu: form.show_in_menu,
            menu_order: form.menu_order.unwrap_or(existing.menu_order), updated_at: laravel::now().timestamp(),
        })
        .await?;
    if updated == 0 {
        return Err(laravel::abort(404));
    }
    Ok(page_redirect(journal.id, page))
}

pub async fn destroy(
    user: Authenticated<User>,
    Params((journal, page)): Params<(i64, i64)>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    let existing = find_page(journal.id, page).await?;
    if existing.kind == "home" {
        return Err(laravel::abort(409));
    }
    let changed = pages(journal.id)
        .filter(col("id").eq(page) & col("type").ne("home"))
        .delete()
        .await?;
    if changed == 0 {
        return Err(laravel::abort(409));
    }
    Ok(Redirect::to(format!("/admin/journals/{}/cms/pages", journal.id)))
}

pub async fn store_section(
    user: Authenticated<User>,
    Params((journal, page)): Params<(i64, i64)>,
    form: ValidRequest<SectionFields>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    find_page(journal.id, page).await?;
    let content = json_object(form.content.as_deref(), "content")?;
    let settings = json_object(form.settings.as_deref(), "settings")?;
    let position = match form.position {
        Some(position) => position,
        None => sections(page)
            .max::<i32>("order")
            .await?
            .unwrap_or_default()
            .saturating_add(1),
    };
    let now = laravel::now().timestamp();
    sections(page)
        .insert(values! {
            journal_page_id: page, name: &form.name, type: &form.kind, content: db::Value::json(content),
            settings: db::Value::json(settings), order: position, is_visible: form.is_visible,
            created_at: now, updated_at: now,
        })
        .await?;
    Ok(page_redirect(journal.id, page))
}

pub async fn update_section(
    user: Authenticated<User>,
    Params((journal, page, section)): Params<(i64, i64, i64)>,
    form: ValidRequest<SectionFields>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    find_page(journal.id, page).await?;
    let target = sections(page).filter(col("id").eq(section));
    let existing: Section = target.first().await?.or_abort(404)?;
    let content = json_object(form.content.as_deref(), "content")?;
    let settings = json_object(form.settings.as_deref(), "settings")?;
    let changed = target
        .update(values! {
            name: &form.name, type: &form.kind, content: db::Value::json(content),
            settings: db::Value::json(settings), order: form.position.unwrap_or(existing.position),
            is_visible: form.is_visible, updated_at: laravel::now().timestamp(),
        })
        .await?;
    if changed == 0 {
        return Err(laravel::abort(404));
    }
    Ok(page_redirect(journal.id, page))
}

pub async fn destroy_section(
    user: Authenticated<User>,
    Params((journal, page, section)): Params<(i64, i64, i64)>,
) -> laravel::Result<Redirect> {
    let journal = administration::for_journal(&user, journal).await?;
    find_page(journal.id, page).await?;
    if sections(page).filter(col("id").eq(section)).delete().await? == 0 {
        return Err(laravel::abort(404));
    }
    Ok(page_redirect(journal.id, page))
}

fn pages(journal: i64) -> db::Builder {
    db::table("journal_pages")
        .filter(col("journal_id").eq(journal))
        .select([
            "id",
            "title",
            "slug",
            "meta_description",
            "meta_keywords",
            "is_published",
            "show_in_menu",
            "menu_order",
        ])
        .add_select([col("type").alias("kind")])
}

fn sections(page: i64) -> db::Builder {
    db::table("journal_page_sections")
        .filter(col("journal_page_id").eq(page))
        .select(["id", "name", "content", "settings", "is_visible"])
        .add_select([col("type").alias("kind"), col("order").alias("position")])
}

async fn find_page(journal: i64, page: i64) -> laravel::Result<CmsPage> {
    pages(journal).filter(col("id").eq(page)).first().await?.or_abort(404)
}

fn page_slug(form: &PageFields) -> laravel::Result<String> {
    let slug: String = form
        .slug
        .as_deref()
        .unwrap_or(&form.title)
        .slug()
        .chars()
        .take(255)
        .collect();
    if slug.is_empty() {
        laravel::validation::invalid!(slug => "Enter a URL slug with letters or numbers.");
    }
    Ok(slug)
}

async fn check_slug(journal: i64, current: Option<i64>, slug: &str) -> laravel::Result<()> {
    if pages(journal)
        .filter(col("slug").eq(slug))
        .filter(current.map(|id| col("id").ne(id)))
        .exists()
        .await?
    {
        laravel::validation::invalid!(slug => "This journal already has a page with that slug.");
    }
    Ok(())
}

fn json_object(json: Option<&str>, field: &str) -> laravel::Result<Value> {
    let Some(json) = json else {
        return Ok(Value::Null);
    };
    match serde_json::from_str::<Value>(json) {
        Ok(value) if value.is_object() || value.is_null() => Ok(value),
        _ => {
            let mut errors = InvalidInput::new();
            errors.add(field, "Enter a JSON object or null.");
            Err(errors.into())
        }
    }
}

fn page_redirect(journal: i64, page: i64) -> Redirect {
    Redirect::to(format!("/admin/journals/{journal}/cms/pages/{page}"))
}
