use laravel::http::StatusCode;
use laravel::prelude::*;

use crate::{models::User, payments::paypal};

#[laravel::query]
pub struct Approval {
    token: Option<String>,
}

#[laravel::query]
pub struct Cancellation {
    reference: Option<String>,
}

pub async fn approve(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(input): Query<Approval>,
) -> laravel::Result<Redirect> {
    paypal::approved(user.id, id, input.token.as_deref().or_abort(404)?).await?;
    Ok(Redirect::to(format!("/payments?checkout=returned&payment={id}")))
}

pub async fn cancel(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(input): Query<Cancellation>,
) -> laravel::Result<Redirect> {
    paypal::cancelled(user.id, id, input.reference.as_deref().or_abort(404)?).await?;
    Ok(Redirect::to("/payments?checkout=cancelled"))
}

pub async fn webhook(request: Request) -> laravel::Result<StatusCode> {
    paypal::webhook(request).await?;
    Ok(StatusCode::NO_CONTENT)
}
