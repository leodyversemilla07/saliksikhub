use laravel::http::StatusCode;
use laravel::prelude::*;

use crate::{config::services::Stripe, payments::stripe};

pub async fn store(request: Request) -> laravel::Result<StatusCode> {
    let config = laravel::config();
    let secret = config
        .section::<Stripe>()
        .webhook_secret
        .as_deref()
        .filter(|key| !key.is_empty())
        .or_abort(404)?;
    let content = request.content().or_abort(400)?;
    let signature = request.header("stripe-signature").or_abort(400)?;
    stripe::signature_is_valid(content, signature, secret)
        .then_some(())
        .or_abort(400)?;
    let event = serde_json::from_slice(content).map_err(|_| laravel::abort(400))?;
    stripe::handle(event).await?;
    Ok(StatusCode::NO_CONTENT)
}
