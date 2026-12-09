use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;

use super::editorial;
use crate::models::User;

const ASSIGNABLE: [&str; 3] = ["accepted", "ready_for_publication", "published"];

#[derive(db::FromRow, Serialize)]
struct Issue {
    id: i64,
    issue_title: String,
    volume_number: i32,
    issue_number: i32,
    status: String,
    description: String,
    publication_date: Option<Date>,
    doi: Option<String>,
    theme: Option<String>,
    editorial_note: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct Article {
    id: i64,
    title: String,
    status: String,
}

#[laravel::query]
pub struct IssueFilters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct IssueDetails {
    #[validate(required, min_value(1))]
    volume_number: i32,
    #[validate(required, min_value(1))]
    issue_number: i32,
    #[validate(max_length(255))]
    issue_title: Option<String>,
    description: Option<String>,
    publication_date: Option<Date>,
    #[validate(required, one_of("draft", "in_review", "published", "archived"))]
    status: String,
    #[validate(max_length(255))]
    doi: Option<String>,
    #[validate(max_length(255))]
    theme: Option<String>,
    editorial_note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssignArticles {
    #[validate(required, min_items(1), max_items(100))]
    manuscript_ids: Vec<i64>,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<IssueFilters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let issues = catalog(journal.id);
    let count = issues.count().await?;
    let list: Vec<Issue> = issues
        .order_by(col("volume_number").desc())
        .order_by(col("issue_number").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "ManageIssues",
        props! {
            journal => journal, issues => list, page => page, lastPage => count.div_ceil(20).max(1),
        },
    ))
}

pub async fn create(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    Ok(inertia::render(
        "ManageIssue",
        props! {
            journal => journal, issue => None::<Issue>, available => Vec::<Article>::new(), assigned => Vec::<Article>::new(),
        },
    ))
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let issue: Issue = catalog(journal.id)
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    let manuscripts = db::table("manuscripts")
        .filter(col("journal_id").eq(journal.id))
        .select(["id", "title", "status"])
        .order_by("title")
        .order_by("id");
    let available: Vec<Article> = manuscripts
        .clone()
        .filter(col("issue_id").is_null() & col("status").is_in(ASSIGNABLE))
        .limit(100)
        .get()
        .await?;
    let assigned: Vec<Article> = manuscripts.filter(col("issue_id").eq(id)).get().await?;
    Ok(inertia::render(
        "ManageIssue",
        props! {
            journal => journal, issue => issue, available => available, assigned => assigned,
        },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    form: laravel::validation::ValidRequest<IssueDetails>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    check_available(journal.id, None, &form).await?;
    let now = laravel::now();
    let date = publication_date(&form, now.date());
    let id = db::table("issues").insert_get_id(values! {
        journal_id: journal.id, user_id: user.id, issue_title: title(&form),
        volume_number: form.volume_number, issue_number: form.issue_number,
        slug: format!("vol-{}-no-{}-{}", form.volume_number, form.issue_number, laravel::str::ulid().to_string().to_lowercase()),
        description: form.description.as_deref().unwrap_or(""), status: &form.status,
        publication_date: date, doi: form.doi.as_deref(), theme: form.theme.as_deref(), editorial_note: form.editorial_note.as_deref(),
        created_at: now.timestamp(), updated_at: now.timestamp(),
    }, "id").await?;
    Ok(issue_redirect(id))
}

pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<IssueDetails>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let target = catalog(journal.id).filter(col("id").eq(id));
    let issue: Issue = target.first().await?.or_abort(404)?;
    check_available(journal.id, Some(id), &form).await?;
    db::transaction(async |_| {
        let now = laravel::now();
        let date = publication_date(&form, now.date());
        target.update(values! {
            issue_title: title(&form), volume_number: form.volume_number, issue_number: form.issue_number,
            description: form.description.as_deref().unwrap_or(""), status: &form.status,
            publication_date: date, doi: form.doi.as_deref(), theme: form.theme.as_deref(),
            editorial_note: form.editorial_note.as_deref(), updated_at: now.timestamp(),
        }).await?;
        if issue.volume_number != form.volume_number || issue.issue_number != form.issue_number {
            db::table("manuscripts").filter(col("journal_id").eq(journal.id) & col("issue_id").eq(id))
                .update(values! { volume: form.volume_number.to_string(), issue: form.issue_number.to_string(), updated_at: now.timestamp() }).await?;
        }
        Ok(())
    }).await?;
    Ok(issue_redirect(id))
}

pub async fn assign(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<AssignArticles>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let issue: Issue = catalog(journal.id)
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    let mut ids = form.manuscript_ids.clone();
    ids.sort_unstable();
    ids.dedup();
    db::transaction(async |_| {
        let updated = db::table("manuscripts")
            .filter(col("journal_id").eq(journal.id) & col("id").is_in(&ids) & col("status").is_in(ASSIGNABLE)
                & (col("issue_id").is_null() | col("issue_id").eq(id)))
            .update(values! {
                issue_id: id, volume: issue.volume_number.to_string(), issue: issue.issue_number.to_string(),
                updated_at: laravel::now().timestamp(),
            }).await?;
        if updated != ids.len() as u64 {
            laravel::validation::invalid!(manuscript_ids => "Every manuscript must belong to this journal and be eligible for this issue.");
        }
        Ok(())
    }).await?;
    Ok(issue_redirect(id))
}

pub async fn unassign(
    user: Authenticated<User>,
    Params((issue, manuscript)): Params<(i64, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let rows = db::table("manuscripts")
        .filter(col("id").eq(manuscript) & col("journal_id").eq(journal.id) & col("issue_id").eq(issue))
        .update(values! { issue_id: None::<i64>, updated_at: laravel::now().timestamp() })
        .await?;
    if rows == 0 {
        return Err(laravel::abort(404));
    }
    Ok(issue_redirect(issue))
}

fn catalog(journal_id: i64) -> db::Builder {
    db::table("issues").filter(col("journal_id").eq(journal_id)).select([
        "id",
        "issue_title",
        "volume_number",
        "issue_number",
        "description",
        "status",
        "publication_date",
        "doi",
        "theme",
        "editorial_note",
    ])
}

async fn check_available(journal: i64, current_id: Option<i64>, data: &IssueDetails) -> laravel::Result<()> {
    let exclude_self = current_id.map(|id| col("id").ne(id));
    if catalog(journal)
        .filter(exclude_self.clone())
        .filter(col("volume_number").eq(data.volume_number) & col("issue_number").eq(data.issue_number))
        .exists()
        .await?
    {
        laravel::validation::invalid!(issue_number => "This journal already has an issue with that volume and number.");
    }
    if let Some(doi) = &data.doi {
        if db::table("issues")
            .filter(exclude_self)
            .filter(col("doi").eq(doi))
            .exists()
            .await?
        {
            laravel::validation::invalid!(doi => "This DOI is already assigned to an issue.");
        }
    }
    Ok(())
}

fn title(form: &IssueDetails) -> String {
    form.issue_title
        .clone()
        .unwrap_or_else(|| format!("Volume {}, Issue {}", form.volume_number, form.issue_number))
}

fn publication_date(form: &IssueDetails, today: Date) -> Option<Date> {
    form.publication_date
        .or_else(|| (form.status == "published").then_some(today))
}

fn issue_redirect(id: i64) -> Redirect {
    Redirect::to(format!("/editor/issues/{id}"))
}
