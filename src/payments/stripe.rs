use hmac::{Hmac, KeyInit, Mac};
use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::prelude::*;
use serde::Deserialize;
use sha2::Sha256;

use super::Checkout;
use crate::config::services::Stripe;

const SESSIONS: &str = "https://api.stripe.com/v1/checkout/sessions";

#[derive(Deserialize)]
pub(crate) struct Event {
    #[serde(rename = "type")]
    kind: String,
    data: EventData,
}

#[derive(Deserialize)]
struct EventData {
    object: serde_json::Value,
}

#[derive(Deserialize)]
struct CheckoutSession {
    id: String,
    mode: String,
    client_reference_id: Option<String>,
    amount_total: Option<i64>,
    currency: Option<String>,
    status: Option<String>,
    payment_status: String,
    payment_intent: Option<String>,
    customer: Option<String>,
    url: Option<String>,
}

pub(super) async fn start(config: &Stripe, checkout: &Checkout) -> laravel::Result<Option<String>> {
    let secret = config.secret.as_deref().or_abort(404)?;
    let session = if checkout.stripe_session_id.is_some() {
        refresh(secret, checkout).await?
    } else {
        (checkout.expires_at > laravel::now().timestamp())
            .then_some(())
            .or_abort(409)?;
        let origin = laravel::config().app.url.trim_end_matches('/').to_owned();
        let success = format!("{origin}/payments?checkout=returned&payment={}", checkout.id);
        let cancel = format!("{origin}/payments?checkout=cancelled");
        let amount = checkout.amount_minor.to_string();
        let currency = checkout.currency.to_ascii_lowercase();
        let expires = checkout.expires_at.as_second().to_string();
        let mut fields = vec![
            ("mode", "payment"),
            ("success_url", &success),
            ("cancel_url", &cancel),
            ("expires_at", &expires),
            ("client_reference_id", &checkout.transaction_id),
            ("payment_method_types[0]", "card"),
            ("line_items[0][quantity]", "1"),
            ("line_items[0][price_data][unit_amount]", &amount),
            ("line_items[0][price_data][currency]", &currency),
            ("line_items[0][price_data][product_data][name]", &checkout.description),
        ];
        if super::renewals::save_card(checkout).await? {
            fields.extend([
                ("customer_creation", "always"),
                ("payment_intent_data[setup_future_usage]", "off_session"),
            ]);
        }
        let response = client::post(SESSIONS)
            .token(secret)
            .header("Idempotency-Key", &checkout.transaction_id)
            .timeout(10.seconds())
            .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
            .form(fields)
            .await
            .map_err(|_| laravel::abort(502))?;
        confirmed_response(response, checkout).await?
    };
    if session.status.as_deref() != Some("open") {
        return Ok(None);
    }

    let url = session.url.or_abort(502)?;
    let destination = url::Url::parse(&url).ok().or_abort(502)?;
    (destination.scheme() == "https"
        && destination.host_str() == Some("checkout.stripe.com")
        && destination.port().is_none()
        && destination.username().is_empty()
        && destination.password().is_none())
    .then_some(url)
    .map(Some)
    .or_abort(502)
}

pub(super) async fn reconcile(secret: &str, checkout: &Checkout) -> laravel::Result<()> {
    refresh(secret, checkout).await?;
    Ok(())
}

async fn refresh(secret: &str, checkout: &Checkout) -> laravel::Result<CheckoutSession> {
    let id = checkout
        .stripe_session_id
        .as_deref()
        .filter(|value| stripe_identifier(value, "cs_"))
        .or_abort(502)?;
    let response = client::get(format!("{SESSIONS}/{id}"))
        .token(secret)
        .timeout(5.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
        .await
        .map_err(|_| laravel::abort(502))?;
    confirmed_response(response, checkout).await
}

async fn confirmed_response(response: client::Response, checkout: &Checkout) -> laravel::Result<CheckoutSession> {
    if !response.successful() {
        tracing::warn!(payment_id = checkout.id, status = %response.status(), "Stripe rejected a Checkout request");
        return Err(laravel::abort(502));
    }
    let session: CheckoutSession = response.json().map_err(|_| laravel::abort(502))?;
    if session.client_reference_id.as_deref() != Some(&checkout.transaction_id) || !session.matches(checkout) {
        return Err(laravel::abort(502));
    }
    record(&session).await?;
    Ok(session)
}

pub(crate) fn signature_is_valid(payload: &[u8], signature: &str, secret: &str) -> bool {
    let mut time = None;
    let mut signatures = Vec::new();
    for part in signature.split(',') {
        match part.trim().split_once('=') {
            Some(("t", value)) if time.is_none() => time = Some(value),
            Some(("t", _)) => return false,
            Some(("v1", value)) => signatures.push(value),
            _ => {}
        }
    }
    let Some(time) = time else {
        return false;
    };
    let Ok(timestamp) = time.parse::<i64>() else {
        return false;
    };
    if laravel::now().timestamp().as_second().abs_diff(timestamp) > 300 {
        return false;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(time.as_bytes());
    mac.update(b".");
    mac.update(payload);
    signatures.iter().any(|signature| {
        let mut bytes = [0; 32];
        hex::decode_to_slice(signature, &mut bytes).is_ok() && mac.clone().verify_slice(&bytes).is_ok()
    })
}

pub(crate) async fn handle(event: Event) -> laravel::Result<()> {
    if matches!(
        event.kind.as_str(),
        "checkout.session.completed" | "checkout.session.expired"
    ) {
        let session = serde_json::from_value::<CheckoutSession>(event.data.object)?;
        record(&session).await?;
    } else if matches!(
        event.kind.as_str(),
        "refund.created" | "refund.updated" | "refund.failed"
    ) {
        super::refunds::changed(event.data.object).await?;
    }
    Ok(())
}

async fn record(session: &CheckoutSession) -> laravel::Result<()> {
    let Some(reference) = session
        .client_reference_id
        .as_deref()
        .filter(|reference| reference.starts_with("SH-"))
    else {
        return Ok(());
    };
    let entry = db::table("payments")
        .filter(col("transaction_id").eq(reference) & col("payment_gateway").eq("stripe"))
        .filter(col("checkout_key").is_not_null() | col("stripe_session_id").eq(&session.id));
    let card = if session.status.as_deref() == Some("complete")
        && session.payment_status == "paid"
        && let Some(customer) = session.customer.as_deref()
        && let Some(intent) = session.payment_intent.as_deref()
        && let Some(checkout) = entry.clone().first::<Checkout>().await?
        && checkout.status == "pending"
        && session.matches(&checkout)
    {
        super::renewals::checkout_card(&checkout, intent, customer).await?
    } else {
        None
    };
    db::transaction(async |_| {
        let Some(checkout) = entry.clone().lock_for_update().first::<Checkout>().await? else {
            return Ok(());
        };
        if !session.matches(&checkout) {
            tracing::warn!(
                payment_id = checkout.id,
                "Checkout session did not agree with its payment record"
            );
            return Ok(());
        }
        if checkout.status != "pending" {
            return Ok(());
        }

        let now = laravel::now().timestamp();
        match session.status.as_deref() {
            Some("complete") if session.payment_status == "paid" => {
                let intent = session
                    .payment_intent
                    .as_deref()
                    .filter(|id| stripe_identifier(id, "pi_"))
                    .or_abort(502)?;
                entry.clone().update(values! { stripe_session_id: &session.id }).await?;
                super::complete(entry, &checkout, intent, "card").await?;
                if let Some(card) = &card {
                    super::renewals::attach(&checkout, card).await?;
                }
            }
            Some("expired") if session.payment_status == "unpaid" => {
                entry
                    .update(values! {
                        status: "cancelled", stripe_session_id: &session.id,
                        checkout_key: None::<String>, updated_at: now,
                    })
                    .await?;
            }
            Some("open") if checkout.stripe_session_id.is_none() => {
                entry
                    .update(values! { stripe_session_id: &session.id, updated_at: now })
                    .await?;
            }
            _ => {}
        }
        Ok(())
    })
    .await
}

impl CheckoutSession {
    fn matches(&self, checkout: &Checkout) -> bool {
        stripe_identifier(&self.id, "cs_")
            && self.mode == "payment"
            && self.amount_total == Some(checkout.amount_minor)
            && self
                .currency
                .as_ref()
                .is_some_and(|currency| currency.eq_ignore_ascii_case(&checkout.currency))
            && checkout.stripe_session_id.as_ref().is_none_or(|id| id == &self.id)
    }
}

pub(super) fn stripe_identifier(value: &str, prefix: &str) -> bool {
    value.starts_with(prefix)
        && value.len() <= 180
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
