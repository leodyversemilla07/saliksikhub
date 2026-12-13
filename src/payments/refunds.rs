use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::{checkout_config, stripe::stripe_identifier};

const REFUNDS: &str = "https://api.stripe.com/v1/refunds";
const INTENTS: &str = "https://api.stripe.com/v1/payment_intents";
const IN_PROGRESS: [&str; 3] = ["requesting", "pending", "requires_action"];

#[derive(db::FromRow)]
pub(crate) struct Payment {
    pub id: i64,
    pub journal_id: Option<i64>,
    pub amount_minor: i64,
    pub refunded_amount_minor: Option<i64>,
    pub currency: String,
    pub transaction_id: Option<String>,
    gateway_transaction_id: String,
}

#[derive(db::FromRow, Serialize)]
pub(crate) struct Refund {
    pub id: i64,
    pub amount_minor: i64,
    pub status: String,
    pub reason: Option<String>,
    created_at: Option<Timestamp>,
    #[serde(skip)]
    request_key: Option<String>,
    #[serde(skip)]
    stripe_refund_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub(crate) struct RefundRequest {
    #[validate(max_length(11))]
    amount: Option<String>,
    expected_refunded_minor: Option<i64>,
    #[validate(one_of("requested_by_customer", "duplicate"))]
    reason: Option<String>,
    resume: Option<i64>,
}

#[derive(Deserialize)]
struct GatewayRefund {
    id: String,
    amount: i64,
    currency: String,
    payment_intent: Option<String>,
    status: String,
    reason: Option<String>,
    #[serde(default)]
    metadata: RefundMetadata,
}

#[derive(Default, Deserialize)]
struct RefundMetadata {
    saliksikhub_refund: Option<String>,
}

#[derive(Deserialize)]
struct RefundPage {
    data: Vec<GatewayRefund>,
    has_more: bool,
}

#[derive(Deserialize)]
struct GatewayPayment {
    id: String,
    amount: i64,
    currency: String,
}

pub(crate) fn managed() -> db::Builder {
    db::table("payments")
        .filter(col("payment_gateway").eq("stripe") & col("stripe_session_id").is_not_null())
        .filter(col("gateway_transaction_id").is_not_null() & col("status").is_in(["completed", "refunded"]))
}

pub(crate) fn enabled() -> bool {
    checkout_config().is_some()
}

pub(crate) fn history(payment: i64) -> db::Builder {
    db::table("payment_refunds").filter(col("payment_id").eq(payment))
}

pub(crate) async fn submit(payment: i64, operator: u64, input: RefundRequest) -> laravel::Result<()> {
    let config = checkout_config().or_abort(404)?;
    let secret = config.secret.as_deref().or_abort(404)?;
    let (payment, refund) = db::transaction(async |_| {
        let payment = managed()
            .filter(col("id").eq(payment))
            .lock_for_update()
            .first::<Payment>()
            .await?
            .or_abort(404)?;
        let refund = match input.resume {
            Some(id) => history(payment.id)
                .filter(col("id").eq(id) & col("status").is_in(IN_PROGRESS))
                .first::<Refund>()
                .await?
                .or_abort(404)?,
            None => prepare(&payment, operator, input).await?,
        };
        Ok((payment, refund))
    })
    .await?;

    if let Some(id) = &refund.stripe_refund_id {
        let current = retrieve(secret, id).await?;
        return record(&payment, current, Some(&refund)).await;
    }
    let issued = refund.created_at.or_abort(409)?;
    if laravel::now().timestamp().as_second() - issued.as_second() >= 23 * 3600 {
        return reconcile_unconfirmed(secret, &payment, &refund).await;
    }
    let key = refund.request_key.as_deref().or_abort(409)?;
    let amount = refund.amount_minor.to_string();
    let response = client::post(REFUNDS)
        .token(secret)
        .header("Idempotency-Key", key)
        .timeout(10.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
        .form([
            ("payment_intent", payment.gateway_transaction_id.as_str()),
            ("amount", &amount),
            ("reason", refund.reason.as_deref().unwrap_or("requested_by_customer")),
            ("metadata[saliksikhub_refund]", key),
        ])
        .await
        .map_err(|_| laravel::abort(502))?;
    if !response.successful() {
        tracing::warn!(payment_id = payment.id, status = %response.status(), "Stripe rejected a refund request");
        return Err(laravel::abort(502));
    }
    let current = response.json::<GatewayRefund>().map_err(|_| laravel::abort(502))?;
    record(&payment, current, Some(&refund)).await
}

pub(super) async fn changed(event: serde_json::Value) -> laravel::Result<()> {
    let id = event
        .get("id")
        .and_then(serde_json::Value::as_str)
        .filter(|id| stripe_identifier(id, "re_"));
    let intent = event
        .get("payment_intent")
        .and_then(serde_json::Value::as_str)
        .filter(|id| stripe_identifier(id, "pi_"));
    let (Some(id), Some(intent)) = (id, intent) else {
        return Ok(());
    };
    let Some(payment) = managed()
        .filter(col("gateway_transaction_id").eq(intent))
        .first::<Payment>()
        .await?
    else {
        return Ok(());
    };
    let config = laravel::config();
    let secret = config
        .section::<crate::config::services::Stripe>()
        .secret
        .as_deref()
        .or_abort(503)?;
    record(&payment, retrieve(secret, id).await?, None).await
}

async fn prepare(payment: &Payment, operator: u64, input: RefundRequest) -> laravel::Result<Refund> {
    let refunded = payment.refunded_amount_minor.unwrap_or(0);
    let remaining = payment.amount_minor - refunded;
    let amount = match input.amount.as_deref() {
        Some(text) => parse_amount(text),
        None => Some(remaining),
    };
    let Some(amount) = amount.filter(|amount| (1..=remaining).contains(amount)) else {
        laravel::validation::invalid!(amount => "Enter an amount within the refundable balance.");
    };
    if input.expected_refunded_minor != Some(refunded) {
        laravel::validation::invalid!(amount => "The refundable balance changed. Refresh the page and review it.");
    }
    if history(payment.id)
        .filter(col("status").is_in(IN_PROGRESS))
        .exists()
        .await?
    {
        laravel::validation::invalid!(amount => "Check the refund already in progress before starting another.");
    }
    stripe_identifier(&payment.gateway_transaction_id, "pi_")
        .then_some(())
        .or_abort(409)?;
    let now = laravel::now().timestamp();
    let id = db::table("payment_refunds")
        .insert_get_id(
            values! {
                payment_id: payment.id, requested_by: operator, amount_minor: amount, status: "requesting",
                reason: input.reason.unwrap_or_else(|| "requested_by_customer".to_owned()),
                request_key: format!("SH-REFUND-{}", laravel::str::ulid()), created_at: now, updated_at: now,
            },
            "id",
        )
        .await?;
    history(payment.id)
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(409)
}

async fn retrieve(secret: &str, id: &str) -> laravel::Result<GatewayRefund> {
    stripe_identifier(id, "re_").then_some(()).or_abort(502)?;
    let refund: GatewayRefund = get(secret, &format!("{REFUNDS}/{id}")).await?;
    (refund.id == id).then_some(refund).or_abort(502)
}

async fn reconcile_unconfirmed(secret: &str, payment: &Payment, attempt: &Refund) -> laravel::Result<()> {
    let key = attempt.request_key.as_deref().or_abort(409)?;
    let intent = &payment.gateway_transaction_id;
    stripe_identifier(intent, "pi_").then_some(()).or_abort(502)?;
    let original: GatewayPayment = get(secret, &format!("{INTENTS}/{intent}")).await?;
    (original.id == *intent
        && original.amount == payment.amount_minor
        && original.currency.eq_ignore_ascii_case(&payment.currency))
    .then_some(())
    .or_abort(502)?;

    let mut url = url::Url::parse(REFUNDS).ok().or_abort(502)?;
    url.query_pairs_mut()
        .append_pair("payment_intent", intent)
        .append_pair("limit", "100");
    let mut page_url = url.clone();
    loop {
        let page: RefundPage = get(secret, page_url.as_str()).await?;
        let next = page.data.last().map(|refund| refund.id.clone());
        if let Some(refund) = page
            .data
            .into_iter()
            .find(|refund| refund.metadata.saliksikhub_refund.as_deref() == Some(key))
        {
            return record(payment, refund, Some(attempt)).await;
        }
        if !page.has_more {
            break;
        }
        let next = next
            .as_deref()
            .filter(|id| stripe_identifier(id, "re_"))
            .or_abort(502)?;
        let mut next_page = url.clone();
        next_page.query_pairs_mut().append_pair("starting_after", next);
        (page_url != next_page).then_some(()).or_abort(502)?;
        page_url = next_page;
    }

    history(payment.id)
        .filter(col("id").eq(attempt.id) & col("status").eq("requesting") & col("stripe_refund_id").is_null())
        .update(values! { status: "not_found", updated_at: laravel::now().timestamp() })
        .await?;
    Ok(())
}

async fn get<T: serde::de::DeserializeOwned>(secret: &str, url: &str) -> laravel::Result<T> {
    let response = client::get(url)
        .token(secret)
        .timeout(5.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
        .await
        .map_err(|_| laravel::abort(502))?;
    response.successful().then_some(()).or_abort(502)?;
    response.json().map_err(|_| laravel::abort(502))
}

async fn record(payment: &Payment, gateway: GatewayRefund, expected: Option<&Refund>) -> laravel::Result<()> {
    let key = gateway.metadata.saliksikhub_refund.as_deref();
    if !stripe_identifier(&gateway.id, "re_")
        || gateway.payment_intent.as_deref() != Some(&payment.gateway_transaction_id)
        || !gateway.currency.eq_ignore_ascii_case(&payment.currency)
        || !(1..=payment.amount_minor).contains(&gateway.amount)
        || !matches!(
            gateway.status.as_str(),
            "succeeded" | "failed" | "canceled" | "pending" | "requires_action"
        )
        || expected.is_some_and(|refund| {
            refund.amount_minor != gateway.amount
                || refund.request_key.as_deref() != key
                || refund.stripe_refund_id.as_ref().is_some_and(|id| id != &gateway.id)
        })
    {
        return Err(laravel::abort(502));
    }

    db::transaction(async |_| {
        let tracked = managed().filter(col("id").eq(payment.id));
        let payment = tracked
            .clone()
            .lock_for_update()
            .first::<Payment>()
            .await?
            .or_abort(404)?;
        let mut identity = col("stripe_refund_id").eq(&gateway.id);
        if let Some(key) = key {
            identity |= col("request_key").eq(key);
        }
        let refunds = history(payment.id);
        let now = laravel::now().timestamp();
        if let Some(refund) = refunds.clone().filter(identity).first::<Refund>().await? {
            if refund.amount_minor != gateway.amount
                || refund.stripe_refund_id.as_ref().is_some_and(|id| id != &gateway.id)
            {
                return Err(laravel::abort(502));
            }
            if refund.status == gateway.status
                || matches!(refund.status.as_str(), "failed" | "canceled")
                || (refund.status == "succeeded" && IN_PROGRESS.contains(&gateway.status.as_str()))
            {
                return Ok(());
            }
            refunds
                .clone()
                .filter(col("id").eq(refund.id))
                .update(values! {
                    stripe_refund_id: &gateway.id, status: &gateway.status, updated_at: now,
                })
                .await?;
        } else {
            db::table("payment_refunds")
                .insert(values! {
                    payment_id: payment.id, stripe_refund_id: &gateway.id, amount_minor: gateway.amount,
                    status: &gateway.status, reason: gateway.reason, created_at: now, updated_at: now,
                })
                .await?;
        }

        let amount = refunds
            .filter(col("status").eq("succeeded"))
            .sum::<i64>("amount_minor")
            .await?
            .unwrap_or(0);
        (0..=payment.amount_minor)
            .contains(&amount)
            .then_some(())
            .or_abort(409)?;
        if amount != payment.refunded_amount_minor.unwrap_or(0) {
            let full = amount == payment.amount_minor;
            let entry = tracked.clone();
            entry
                .update(values! {
                    status: if full { "refunded" } else { "completed" },
                    refunded_amount_minor: (amount > 0).then_some(amount),
                    refunded_at: (amount > 0).then_some(now), updated_at: now,
                })
                .await?;
            if full {
                tracked.update(values! { checkout_key: None::<String> }).await?;
            }
        }
        Ok(())
    })
    .await
}

fn parse_amount(text: &str) -> Option<i64> {
    let (major, fraction) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    if major.is_empty()
        || major.len() > 8
        || fraction.len() > 2
        || !major
            .bytes()
            .chain(fraction.bytes())
            .all(|digit| digit.is_ascii_digit())
    {
        return None;
    }
    let major = major.parse::<i64>().ok()?;
    let minor = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.parse::<i64>().ok()?,
    };
    Some(major * 100 + minor)
}
