use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;

use crate::models::User;

use super::{administration, member_admin, notifications};

#[laravel::input]
#[validate(anyone)]
pub struct Credentials {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show() -> Page {
    inertia::render("Login", props! {})
}

pub async fn store(auth: Auth<User>, credentials: ValidRequest<Credentials>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", credentials.email, credentials.request().ip());
    rate_limit::check(&key, limit).await??;

    if let Err(error) = auth
        .attempt(&credentials.email, &credentials.password)
        .remember(credentials.remember)
        .await
    {
        rate_limit::hit(&key, limit).await?;
        return Err(error);
    }

    rate_limit::clear(&key).await?;
    Ok(Redirect::intended(dashboard, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia.clear_history();
    Ok(Redirect::to("/"))
}

#[laravel::auth::page(home)]
pub async fn dashboard(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let administers_journal = user.role == "super_admin" || administration::manageable(&user).exists().await?;
    let edits_journal = user.role == "super_admin"
        || db::table("journal_user")
            .filter(
                db::col("user_id").eq(user.id)
                    & db::col("is_active").eq(true)
                    & db::col("role").is_in([
                        "managing_editor",
                        "editor_in_chief",
                        "associate_editor",
                        "language_editor",
                    ]),
            )
            .exists()
            .await?;
    let unread_notifications = notifications::unread_count(user.id).await?;
    let reviews_journal = member_admin::has_review_membership(&user).await?;
    Ok(inertia::render(
        "Dashboard",
        props! {
            name => user.name, role => user.role, administersJournal => administers_journal, editsJournal => edits_journal, reviewsJournal => reviews_journal, unreadNotifications => unread_notifications,
        },
    ))
}
