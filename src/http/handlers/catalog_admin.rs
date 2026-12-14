use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Str;
use serde::Serialize;

use super::{administration, branding, reviews::DEFAULT_MODE};
use crate::models::{User, UserPolicy};

#[derive(db::FromRow, Serialize)]
struct Institution {
    id: i64,
    name: String,
    slug: String,
    domain: Option<String>,
    abbreviation: Option<String>,
    address: Option<String>,
    contact_email: Option<String>,
    website: Option<String>,
    is_active: bool,
}

#[derive(db::FromRow, Serialize)]
struct Journal {
    id: i64,
    institution_id: i64,
    name: String,
    slug: String,
    abbreviation: Option<String>,
    description: Option<String>,
    issn: Option<String>,
    eissn: Option<String>,
    submission_guidelines: Option<String>,
    review_policy: Option<String>,
    review_mode: String,
    review_reminders: bool,
    publication_frequency: Option<String>,
    is_active: bool,
}

#[derive(db::FromRow, Serialize)]
struct InstitutionChoice {
    id: i64,
    name: String,
    is_active: bool,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authorize(UserPolicy::manage_platform_catalog))]
pub struct InstitutionFields {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(50))]
    abbreviation: Option<String>,
    #[transform(lowercase)]
    #[validate(max_length(253), regex(r"\A[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?\z"))]
    domain: Option<String>,
    #[validate(max_length(500))]
    address: Option<String>,
    #[validate(max_length(255), email)]
    contact_email: Option<String>,
    #[validate(max_length(255), url, regex(r"\Ahttps?://"))]
    website: Option<String>,
    is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct JournalFields {
    institution_id: Option<i64>,
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(50))]
    abbreviation: Option<String>,
    #[validate(max_length(2000))]
    description: Option<String>,
    #[validate(max_length(20))]
    issn: Option<String>,
    #[validate(max_length(20))]
    eissn: Option<String>,
    submission_guidelines: Option<String>,
    review_policy: Option<String>,
    #[validate(one_of("double_anonymous", "single_anonymous", "open"))]
    review_mode: Option<String>,
    review_reminders: Option<bool>,
    #[validate(max_length(100))]
    publication_frequency: Option<String>,
    is_active: Option<bool>,
}

pub async fn institutions(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = institution_details();
    let total = query.count().await?;
    let institutions: Vec<Institution> = query.order_by("name").order_by("id").for_page(page, 15).get().await?;
    Ok(inertia::render(
        "AdminInstitutions",
        props! {
            institutions => institutions, page => page, lastPage => total.div_ceil(15).max(1),
        },
    ))
}

pub async fn new_institution(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    Ok(inertia::render(
        "AdminInstitution",
        props! { institution => None::<Institution> },
    ))
}

pub async fn institution(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let institution: Institution = institution_details()
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    Ok(inertia::render(
        "AdminInstitution",
        props! { institution => institution },
    ))
}

pub async fn store_institution(Valid(form): Valid<InstitutionFields>) -> laravel::Result<Redirect> {
    validate_domain(form.domain.as_deref(), None).await?;
    let slug = unique_slug(db::table("institutions"), &form.name).await?;
    let now = laravel::now().timestamp();
    let id = db::table("institutions").insert_get_id(values! {
        name: &form.name, slug: slug, abbreviation: form.abbreviation.as_deref(), domain: form.domain.as_deref(),
        address: form.address.as_deref(), contact_email: form.contact_email.as_deref(), website: form.website.as_deref(),
        is_active: form.is_active.unwrap_or(true), created_at: now, updated_at: now,
    }, "id").await?;
    Ok(institution_redirect(id))
}

pub async fn update_institution(
    Params(id): Params<i64>,
    Valid(form): Valid<InstitutionFields>,
) -> laravel::Result<Redirect> {
    validate_domain(form.domain.as_deref(), Some(id)).await?;
    let query = institution_details().filter(col("id").eq(id));
    let existing: Institution = query.first().await?.or_abort(404)?;
    let updated = query.update(values! {
        name: &form.name, abbreviation: form.abbreviation.as_deref(), domain: form.domain.as_deref(),
        address: form.address.as_deref(), contact_email: form.contact_email.as_deref(), website: form.website.as_deref(),
        is_active: form.is_active.unwrap_or(existing.is_active), updated_at: laravel::now().timestamp(),
    }).await?;
    if updated == 0 {
        return Err(laravel::abort(404));
    }
    Ok(institution_redirect(id))
}

pub async fn destroy_institution(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let logo = db::transaction(async |_| {
        let target = db::table("institutions").filter(col("id").eq(id));
        let (logo,) = target
            .clone()
            .lock_for_update()
            .select(["logo_path"])
            .first::<(Option<String>,)>()
            .await?
            .or_abort(404)?;
        if db::table("journals")
            .filter(col("institution_id").eq(id))
            .exists()
            .await?
        {
            return Err(laravel::abort(409));
        }
        if db::table("subscriptions")
            .filter(col("institution_id").eq(id))
            .exists()
            .await?
        {
            return Err(laravel::abort(409));
        }
        target.delete().await?;
        Ok(logo)
    })
    .await?;
    branding::remove("public", logo.as_deref(), "institutions/logos/").await;
    Ok(Redirect::to("/admin/institutions"))
}

pub async fn journals(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Page> {
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = administration::manageable(&user);
    let total = query.count().await?;
    let can_create = user.can(UserPolicy::manage_platform_catalog, ()).await?;
    if total == 0 && !can_create {
        return Err(laravel::abort(403));
    }
    let journals: Vec<super::journals::Journal> = query
        .order_by("j.name")
        .order_by("j.id")
        .for_page(page, 15)
        .get()
        .await?;
    Ok(inertia::render(
        "AdminJournals",
        props! {
            journals => journals, page => page, lastPage => total.div_ceil(15).max(1), canCreate => can_create,
        },
    ))
}

pub async fn new_journal(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let institutions = institution_choices(None).await?;
    Ok(inertia::render(
        "AdminJournal",
        props! {
            record => None::<Journal>, institutions => institutions, canMove => true,
        },
    ))
}

pub async fn journal(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    administration::for_journal(&user, id).await?;
    let record: Journal = journal_details()
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    let can_move = user.can(UserPolicy::manage_platform_catalog, ()).await?;
    let institutions = if can_move {
        institution_choices(Some(record.institution_id)).await?
    } else {
        Vec::new()
    };
    Ok(inertia::render(
        "AdminJournal",
        props! { record => record, institutions => institutions, canMove => can_move },
    ))
}

pub async fn store_journal(user: Authenticated<User>, Valid(form): Valid<JournalFields>) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let institution = check_institution(form.institution_id, None).await?;
    let slug = unique_slug(
        db::table("journals").filter(col("institution_id").eq(institution)),
        &form.name,
    )
    .await?;
    let now = laravel::now().timestamp();
    let id = db::table("journals").insert_get_id(values! {
        institution_id: institution, name: &form.name, slug: slug, abbreviation: form.abbreviation.as_deref(),
        description: form.description.as_deref(), issn: form.issn.as_deref(), eissn: form.eissn.as_deref(),
        submission_guidelines: form.submission_guidelines.as_deref(), review_policy: form.review_policy.as_deref(),
        review_mode: form.review_mode.as_deref().unwrap_or(DEFAULT_MODE), review_reminders: form.review_reminders.unwrap_or(false),
        publication_frequency: form.publication_frequency.as_deref(), is_active: form.is_active.unwrap_or(true),
        created_at: now, updated_at: now,
    }, "id").await?;
    Ok(journal_redirect(id))
}

pub async fn update_journal(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<JournalFields>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, id).await?;
    let query = journal_details().filter(col("id").eq(id));
    let existing: Journal = query.first().await?.or_abort(404)?;
    let institution_id = form.institution_id.unwrap_or(existing.institution_id);
    if institution_id != existing.institution_id {
        user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
        check_institution(Some(institution_id), None).await?;
        if db::table("journals")
            .filter(col("id").ne(id) & col("institution_id").eq(institution_id) & col("slug").eq(&existing.slug))
            .exists()
            .await?
        {
            laravel::validation::invalid!(institution_id => "This institution already has a journal with that slug.");
        }
    }

    let updated = query.update(values! {
        institution_id: institution_id, name: &form.name, abbreviation: form.abbreviation.as_deref(),
        description: form.description.as_deref(), issn: form.issn.as_deref(), eissn: form.eissn.as_deref(),
        submission_guidelines: form.submission_guidelines.as_deref(), review_policy: form.review_policy.as_deref(),
        review_mode: form.review_mode.as_deref().unwrap_or(&existing.review_mode),
        review_reminders: form.review_reminders.unwrap_or(existing.review_reminders),
        publication_frequency: form.publication_frequency.as_deref(), is_active: form.is_active.unwrap_or(existing.is_active),
        updated_at: laravel::now().timestamp(),
    }).await?;
    if updated == 0 {
        return Err(laravel::abort(404));
    }
    Ok(journal_redirect(id))
}

pub async fn toggle_journal(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    administration::for_journal(&user, id).await?;
    db::table("journals")
        .filter(col("id").eq(id))
        .update(values! {
            is_active: db::raw!("NOT is_active"), updated_at: laravel::now().timestamp(),
        })
        .await?;
    Ok(journal_redirect(id))
}

pub async fn destroy_journal(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    let (logo, cover) = db::transaction(async |_| {
        let target = db::table("journals").filter(col("id").eq(id));
        let assets: (Option<String>, Option<String>) = target
            .clone()
            .lock_for_update()
            .select(["logo_path", "cover_image_path"])
            .first()
            .await?
            .or_abort(404)?;
        for table in ["manuscripts", "issues", "subscription_types"] {
            if db::table(table).filter(col("journal_id").eq(id)).exists().await? {
                return Err(laravel::abort(409));
            }
        }
        target.delete().await?;
        Ok(assets)
    })
    .await?;
    branding::remove("public", logo.as_deref(), "journals/logos/").await;
    branding::remove("public", cover.as_deref(), "journals/covers/").await;
    Ok(Redirect::to("/admin/journals"))
}

async fn validate_domain(domain: Option<&str>, ignore: Option<i64>) -> laravel::Result<()> {
    if let Some(domain) = domain {
        if domain
            .split('.')
            .any(|label| label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-'))
        {
            laravel::validation::invalid!(domain => "Enter a valid host name without a scheme or path.");
        }
        if db::table("institutions")
            .filter(col("domain").eq(domain))
            .filter(ignore.map(|id| col("id").ne(id)))
            .exists()
            .await?
        {
            laravel::validation::invalid!(domain => "This host name already belongs to an institution.");
        }
    }
    Ok(())
}

async fn unique_slug(query: db::Builder, name: &str) -> laravel::Result<String> {
    let stem: String = name.slug().chars().take(220).collect();
    if stem.is_empty() {
        laravel::validation::invalid!(name => "Enter a name with letters or numbers.");
    }
    if query.filter(col("slug").eq(&stem)).exists().await? {
        return Ok(format!("{stem}-{}", laravel::str::ulid().to_string().to_lowercase()));
    }
    Ok(stem)
}

async fn check_institution(id: Option<i64>, current: Option<i64>) -> laravel::Result<i64> {
    if let Some(id) = id
        && (current == Some(id)
            || db::table("institutions")
                .filter(col("id").eq(id) & col("is_active").eq(true))
                .exists()
                .await?)
    {
        return Ok(id);
    }
    laravel::validation::invalid!(institution_id => "Choose an active institution.");
}

async fn institution_choices(current: Option<i64>) -> laravel::Result<Vec<InstitutionChoice>> {
    let active = col("is_active").eq(true);
    let condition = match current {
        Some(id) => active | col("id").eq(id),
        None => active,
    };
    db::table("institutions")
        .filter(condition)
        .select(["id", "name", "is_active"])
        .order_by("name")
        .order_by("id")
        .get()
        .await
}

fn institution_details() -> db::Builder {
    db::table("institutions").select([
        "id",
        "name",
        "slug",
        "domain",
        "abbreviation",
        "address",
        "contact_email",
        "website",
        "is_active",
    ])
}

fn journal_details() -> db::Builder {
    db::table("journals").select([
        "id",
        "institution_id",
        "name",
        "slug",
        "abbreviation",
        "description",
        "issn",
        "eissn",
        "submission_guidelines",
        "review_policy",
        "review_mode",
        "review_reminders",
        "publication_frequency",
        "is_active",
    ])
}

fn institution_redirect(id: i64) -> Redirect {
    Redirect::to(format!("/admin/institutions/{id}/edit"))
}

fn journal_redirect(id: i64) -> Redirect {
    Redirect::to(format!("/admin/journals/{id}/edit"))
}
