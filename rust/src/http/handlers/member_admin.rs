use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::administration;
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Member {
    id: i64,
    user_id: i64,
    name: String,
    email: String,
    role: String,
    is_active: bool,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Assignment {
    user_id: Option<u64>,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
    #[validate(
        required,
        one_of(
            "author",
            "reviewer",
            "associate_editor",
            "language_editor",
            "editor_in_chief",
            "managing_editor"
        )
    )]
    role: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditAssignment {
    #[validate(
        required,
        one_of(
            "author",
            "reviewer",
            "associate_editor",
            "language_editor",
            "editor_in_chief",
            "managing_editor"
        )
    )]
    role: String,
    #[serde(default)]
    is_active: bool,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = administration::current(&user, &request).await?;
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = members(journal.id);
    let total = query.count().await?;
    let members: Vec<Member> = query
        .order_by("u.name")
        .order_by("m.id")
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "AdminMembers",
        props! {
            journal => journal, members => members, page => page, lastPage => total.div_ceil(20).max(1),
        },
    ))
}

pub async fn store(user: Authenticated<User>, form: ValidRequest<Assignment>) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, form.request()).await?;
    let account: Option<i64> = match (form.user_id, form.email.as_deref()) {
        (Some(id), _) => db::table("users").filter(col("id").eq(id)).value("id").await?,
        (_, Some(email)) => db::table("users").filter(col("email").eq(email)).value("id").await?,
        (None, None) => None,
    };
    let Some(account) = account else {
        laravel::validation::invalid!(email => "Enter the email address of an existing account.");
    };
    let now = laravel::now().timestamp();
    let inserted = db::table("journal_user")
        .insert_or_ignore(values! {
            journal_id: journal.id, user_id: account, role: &form.role, is_active: true,
            assigned_at: now, created_at: now, updated_at: now,
        })
        .await?;
    if inserted == 0 {
        laravel::validation::invalid!(role => "This account already has that role in the journal.");
    }
    Ok(Redirect::to("/admin/journal-users"))
}

pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<EditAssignment>,
) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, form.request()).await?;
    let old: Member = members(journal.id)
        .filter(col("m.id").eq(id))
        .first()
        .await?
        .or_abort(404)?;
    let duplicate = membership(journal.id)
        .filter(col("id").ne(id) & col("role").eq(&form.role) & col("user_id").eq(old.user_id))
        .exists()
        .await?;
    if duplicate {
        laravel::validation::invalid!(role => "This account already has that role in the journal.");
    }
    let rows = membership(journal.id)
        .filter(col("id").eq(id))
        .update(values! {
            role: &form.role, is_active: form.is_active, updated_at: laravel::now().timestamp(),
        })
        .await?;
    if rows == 0 {
        return Err(laravel::abort(404));
    }
    Ok(Redirect::to("/admin/journal-users"))
}

pub async fn destroy(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let journal = administration::current(&user, &request).await?;
    if membership(journal.id).filter(col("id").eq(id)).delete().await? == 0 {
        return Err(laravel::abort(404));
    }
    Ok(Redirect::to("/admin/journal-users"))
}

pub(super) async fn can_review(user: &User, journal: i64) -> laravel::Result<bool> {
    Ok(membership(journal)
        .filter(col("user_id").eq(user.id) & col("role").eq("reviewer") & col("is_active").eq(true))
        .exists()
        .await?)
}

pub(super) async fn has_review_membership(user: &User) -> laravel::Result<bool> {
    Ok(db::table("journal_user")
        .filter(col("user_id").eq(user.id) & col("role").eq("reviewer") & col("is_active").eq(true))
        .exists()
        .await?)
}

fn membership(journal: i64) -> db::Builder {
    db::table("journal_user").filter(col("journal_id").eq(journal))
}

fn members(journal: i64) -> db::Builder {
    db::table("journal_user as m")
        .join("users as u", col("u.id").eq(col("m.user_id")))
        .filter(col("m.journal_id").eq(journal))
        .select(["m.id", "m.user_id", "u.name", "u.email", "m.role", "m.is_active"])
}
