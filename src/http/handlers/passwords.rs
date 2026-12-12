use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::session;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ResetRequest {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewPassword {
    #[validate(required, max_length(255))]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required, min_length(8), confirmed)]
    password: Password,
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

pub async fn request() -> Page {
    inertia::render("ResetPassword", props! { email => "", token => None::<String> })
}

pub async fn send(passwords: Passwords<User>, Valid(form): Valid<ResetRequest>) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&form.email).await?;
    Ok(redirect!(request).with(
        "status",
        "If this address has an account, we sent a password reset link.",
    ))
}

#[laravel::auth::page(reset_password)]
pub async fn edit(
    passwords: Passwords<User>,
    Params(token): Params<String>,
    Query(ResetLink { email }): Query<ResetLink>,
) -> laravel::Result<Response> {
    if passwords.validate(&email, &token).await?.is_none() {
        return Ok(redirect!(request)
            .with(
                "status",
                "This reset link is invalid or has expired. Request a new one below.",
            )
            .into_response());
    }

    Ok(
        inertia::render("ResetPassword", props! { email => email, token => token })
            .with_header("cache-control", "private, no-store")
            .with_header("referrer-policy", "no-referrer")
            .into_response(),
    )
}

pub async fn update(passwords: Passwords<User>, Valid(form): Valid<NewPassword>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;
    Ok(redirect!(session::show).with("status", "Your password has been reset."))
}
