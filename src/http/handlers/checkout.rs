use laravel::http::{IntoResponse, Response};
use laravel::inertia;
use laravel::prelude::*;

use super::{journals, submissions};
use crate::{
    models::User,
    payments::{self, Fee},
};

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmFee {
    #[validate(min_value(1))]
    amount_minor: i64,
    #[validate(required, one_of("USD", "PHP"))]
    currency: String,
    #[validate(one_of("stripe", "paypal"))]
    gateway: Option<String>,
}

pub async fn store(
    user: Authenticated<User>,
    Params((manuscript, kind)): Params<(i64, String)>,
    form: laravel::validation::ValidRequest<ConfirmFee>,
) -> laravel::Result<Response> {
    submissions::require_author(&user)?;
    let journal = journals::current(form.request()).await?.or_abort(404)?;
    let fee = Fee::parse(&kind).or_abort(404)?;
    let checkout = payments::start(
        manuscript,
        journal.id,
        user.id,
        fee,
        (form.amount_minor, &form.currency),
        form.gateway.as_deref(),
    )
    .await?;
    match checkout {
        Some(url) => Ok(inertia::location(url)?.into_response()),
        None => Ok(Redirect::to("/payments").into_response()),
    }
}
