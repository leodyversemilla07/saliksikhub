use laravel::http::{IntoResponse, Response};
use laravel::inertia;
use laravel::prelude::*;

use super::journals;
use crate::{
    models::User,
    payments::subscriptions::{self, Review},
};

pub(crate) async fn store(
    user: Authenticated<User>,
    Params((journal, plan)): Params<(i64, i64)>,
    Valid(review): Valid<Review>,
) -> laravel::Result<Response> {
    journals::by_id(journal).await?;
    match subscriptions::start(journal, plan, user.id, review).await? {
        Some(url) => Ok(inertia::location(url)?.into_response()),
        None => Ok(Redirect::to(format!("/journals/{journal}/subscriptions")).into_response()),
    }
}
