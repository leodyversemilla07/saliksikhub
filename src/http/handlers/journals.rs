use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(db::FromRow, Serialize)]
pub struct Journal {
    pub id: i64,
    pub(super) name: String,
    slug: String,
    abbreviation: Option<String>,
    description: Option<String>,
    pub(super) issn: Option<String>,
    pub(super) eissn: Option<String>,
    institution: String,
    is_active: bool,
}

#[derive(db::FromRow, Serialize)]
struct JournalPage {
    id: i64,
    title: String,
    slug: String,
    meta_description: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct JournalSection {
    id: i64,
    #[serde(rename = "type")]
    section_type: String,
    content: Option<Value>,
}

pub(super) fn catalog() -> db::Builder {
    db::table("journals as j")
        .join("institutions as i", col("i.id").eq(col("j.institution_id")))
        .select([
            "j.id",
            "j.name",
            "j.slug",
            "j.abbreviation",
            "j.description",
            "j.issn",
            "j.eissn",
            "j.is_active",
        ])
        .add_select([col("i.name").alias("institution")])
}

fn active_journals() -> db::Builder {
    catalog().filter(col("j.is_active").eq(true))
}

pub(super) async fn by_id(id: i64) -> laravel::Result<Journal> {
    active_journals()
        .filter(col("j.id").eq(id))
        .first()
        .await?
        .or_abort(404)
}

pub async fn current(request: &Request) -> laravel::Result<Option<Journal>> {
    let host = request.host();
    let hosted = for_host(host.as_str()).await?;
    if hosted.is_some() {
        return Ok(hosted);
    }

    if let Some(id) = request.session()?.get::<i64>("selected_journal_id") {
        let selected = active_journals().filter(col("j.id").eq(id)).first().await?;
        if selected.is_some() {
            return Ok(selected);
        }
    }

    default_journal().await
}

pub(super) async fn for_host(host: &str) -> laravel::Result<Option<Journal>> {
    let institution_match = active_journals()
        .filter(col("i.domain").eq(host))
        .order_by("j.id")
        .first()
        .await?;
    if institution_match.is_some() {
        return Ok(institution_match);
    }

    if let Some((subdomain, _)) = host.split_once('.') {
        return active_journals()
            .filter(col("j.slug").eq(subdomain))
            .order_by("j.id")
            .first()
            .await;
    }
    Ok(None)
}

pub(super) async fn default_journal() -> laravel::Result<Option<Journal>> {
    active_journals().order_by("j.id").first().await
}

pub async fn index(request: Request) -> laravel::Result<Json<Value>> {
    let journals: Vec<Journal> = active_journals().order_by("j.name").order_by("j.id").get().await?;
    let current_id = current(&request).await?.map(|journal| journal.id);
    Ok(Json(json!({ "journals": journals, "current_journal_id": current_id })))
}

pub async fn switch(Params(journal): Params<i64>, session: Session) -> laravel::Result<Redirect> {
    let exists = active_journals().filter(col("j.id").eq(journal)).exists().await?;
    if !exists {
        return Err(laravel::abort(404));
    }

    session.put("selected_journal_id", journal);
    Ok(Redirect::to("/"))
}

pub async fn home(request: Request) -> laravel::Result<Page> {
    let journal = current(&request).await?;
    let page = match &journal {
        Some(journal) => {
            published_pages(journal.id)
                .filter(col("type").eq("home"))
                .order_by("id")
                .first()
                .await?
        }
        None => None,
    };
    render_page(journal, page).await
}

pub async fn show(Params(slug): Params<String>, request: Request) -> laravel::Result<Page> {
    let journal = current(&request).await?.or_abort(404)?;
    let page = published_pages(journal.id)
        .filter(col("slug").eq(slug))
        .first()
        .await?
        .or_abort(404)?;
    render_page(Some(journal), Some(page)).await
}

pub async fn named_page(request: Request, kind: &str, title: &str) -> laravel::Result<Page> {
    let journal = current(&request).await?.or_abort(404)?;
    let page = published_pages(journal.id)
        .filter(col("type").eq(kind))
        .order_by("id")
        .first()
        .await?
        .unwrap_or_else(|| JournalPage {
            id: 0,
            title: title.to_owned(),
            slug: kind.to_owned(),
            meta_description: None,
        });
    render_page(Some(journal), Some(page)).await
}

pub async fn presentation(request: &Request) -> laravel::Result<Option<Value>> {
    let path = request.path();
    if !matches!(
        path,
        "/" | "/current"
            | "/archives"
            | "/announcements"
            | "/search"
            | "/submissions"
            | "/editorial-board"
            | "/about/journal"
            | "/contact"
    ) && !["/page/", "/issues/", "/announcements/", "/manuscripts/"]
        .into_iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return Ok(None);
    }

    let Some(journal) = current(request).await? else {
        return Ok(None);
    };
    let navigation = super::menus::navigation(journal.id).await?;
    let theme = super::themes::presentation(journal.id).await?;
    let media = super::branding::presentation(journal.id).await?;
    Ok(Some(
        json!({ "journalId": journal.id, "navigation": navigation, "theme": theme, "media": media }),
    ))
}

pub(super) fn published_pages(journal_id: i64) -> db::Builder {
    db::table("journal_pages")
        .filter(col("journal_id").eq(journal_id) & col("is_published").eq(true))
        .select(["id", "title", "slug", "meta_description"])
}

async fn render_page(journal: Option<Journal>, page: Option<JournalPage>) -> laravel::Result<Page> {
    let (pages, sections, subscriptions) = match &journal {
        Some(journal) => {
            let pages: Vec<JournalPage> = published_pages(journal.id)
                .filter(col("show_in_menu").eq(true) & col("type").ne("home"))
                .order_by("menu_order")
                .order_by("id")
                .get()
                .await?;
            let sections: Vec<JournalSection> = match &page {
                Some(page) => {
                    db::table("journal_page_sections")
                        .filter(col("journal_page_id").eq(page.id) & col("is_visible").eq(true))
                        .select(["id", "content"])
                        .add_select([col("type").alias("section_type")])
                        .order_by("order")
                        .order_by("id")
                        .get()
                        .await?
                }
                None => Vec::new(),
            };
            let subscriptions = crate::payments::subscriptions::is_available(journal.id).await?;
            (pages, sections, subscriptions)
        }
        None => (Vec::new(), Vec::new(), false),
    };

    let journals: Vec<Journal> = active_journals().order_by("j.name").order_by("j.id").get().await?;
    Ok(inertia::render(
        "Journal",
        props! {
            journal => journal, page => page, sections => sections, pages => pages, journals => journals,
            subscriptionPlans => subscriptions,
        },
    ))
}
