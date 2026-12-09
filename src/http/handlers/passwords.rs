use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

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
    Ok(Redirect::to("/forgot-password").with(
        "status",
        "If this address has an account, we sent a password reset link.",
    ))
}

#[laravel::auth::page(reset_password)]
pub async fn edit(Params(token): Params<String>, Query(ResetLink { email }): Query<ResetLink>) -> Page {
    inertia::render("ResetPassword", props! { email => email, token => token })
}

pub async fn update(passwords: Passwords<User>, Valid(form): Valid<NewPassword>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;
    Ok(Redirect::to("/login").with("status", "Your password has been reset."))
}
