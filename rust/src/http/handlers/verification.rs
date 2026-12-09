use laravel::auth::{EmailVerification, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::prelude::*;

use super::session;
use crate::models::User;

#[laravel::auth::page(verification_notice)]
pub async fn notice(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(session::dashboard, ()).into_response();
    }
    inertia::render("VerifyEmail", props! { email => &user.email }).into_response()
}

pub async fn resend(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(session::dashboard, ()));
    }
    verification.send_link(&user).await?;
    Ok(Redirect::to("/verify-email").with("status", "A new verification link was sent."))
}

#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    verification.verify().await?;
    Ok(Redirect::intended(session::dashboard, ()))
}
