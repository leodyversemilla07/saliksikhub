use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::journals::{self, Journal};
use crate::models::User;

const ADMIN_ROLES: [&str; 2] = ["managing_editor", "editor_in_chief"];

pub(super) fn manageable(user: &User) -> db::Builder {
    let journals = journals::catalog();
    if user.role == "super_admin" {
        return journals;
    }
    let memberships = db::table("journal_user")
        .filter(col("user_id").eq(user.id) & col("is_active").eq(true) & col("role").is_in(ADMIN_ROLES))
        .select(["journal_id"]);
    journals.filter(col("j.id").is_in(memberships))
}

pub(super) async fn for_journal(user: &User, id: i64) -> laravel::Result<Journal> {
    manageable(user).filter(col("j.id").eq(id)).first().await?.or_abort(404)
}

pub(super) async fn current(user: &User, request: &Request) -> laravel::Result<Journal> {
    if let Some(id) = request.session()?.get::<i64>("admin_journal_id") {
        return for_journal(user, id).await;
    }
    let journal = journals::current(request).await?.or_abort(404)?;
    for_journal(user, journal.id).await
}

pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let journals: Vec<Journal> = manageable(&user).order_by("j.name").order_by("j.id").get().await?;
    if journals.is_empty() && user.role != "super_admin" {
        return Err(laravel::abort(403));
    }
    let selected = request.session()?.get::<i64>("admin_journal_id");
    let default = journals::current(&request).await?.map(|journal| journal.id);
    let current = selected
        .or(default)
        .and_then(|id| journals.iter().find(|journal| journal.id == id));
    Ok(inertia::render(
        "Administration",
        props! { journals => &journals, journal => current, isSuperAdmin => user.role == "super_admin" },
    ))
}

pub async fn select(user: Authenticated<User>, Params(id): Params<i64>, session: Session) -> laravel::Result<Redirect> {
    for_journal(&user, id).await?;
    session.put("admin_journal_id", id);
    Ok(Redirect::to("/admin"))
}
