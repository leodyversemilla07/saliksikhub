use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Checkout;
use crate::config::services::Paypal;

const ORDERS: &str = "/v2/checkout/orders";

pub(super) struct Client {
    base: &'static str,
    token: String,
}

#[derive(Deserialize)]
struct OAuth {
    access_token: String,
}

#[derive(Deserialize)]
struct Order {
    id: String,
    status: String,
    #[serde(default)]
    links: Vec<Link>,
    #[serde(default)]
    purchase_units: Vec<Unit>,
}

#[derive(Deserialize)]
struct Link {
    rel: String,
    href: String,
}

#[derive(Deserialize)]
struct Unit {
    custom_id: Option<String>,
    amount: Money,
    payments: Option<Captures>,
}

#[derive(Deserialize)]
struct Captures {
    captures: Vec<Capture>,
}

#[derive(Deserialize)]
struct Capture {
    id: String,
    status: String,
    amount: Money,
}

#[derive(Deserialize)]
pub(super) struct Money {
    pub currency_code: String,
    pub value: String,
}

#[derive(Deserialize)]
struct Verification {
    verification_status: String,
}

pub(super) fn configured() -> Option<Paypal> {
    let config = laravel::config();
    let paypal = config.section::<Paypal>();
    paypal.client_id.as_deref().filter(|value| !value.is_empty())?;
    paypal.secret.as_deref().filter(|value| !value.is_empty())?;
    paypal.webhook_id.as_deref().filter(|value| !value.is_empty())?;
    matches!(paypal.mode.as_str(), "sandbox" | "live").then(|| paypal.clone())
}

impl Client {
    pub(super) async fn connect(config: &Paypal) -> laravel::Result<Self> {
        let base = if config.mode == "live" {
            "https://api-m.paypal.com"
        } else {
            "https://api-m.sandbox.paypal.com"
        };
        let token = client::post(format!("{base}/v1/oauth2/token"))
            .basic_auth(
                config.client_id.as_deref().or_abort(503)?,
                config.secret.as_deref().or_abort(503)?,
            )
            .timeout(8.seconds())
            .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
            .form([("grant_type", "client_credentials")])
            .await;
        let OAuth { access_token } = decode(token).await?;
        Ok(Self {
            base,
            token: access_token,
        })
    }

    pub(super) async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> laravel::Result<T> {
        decode(
            client::get(format!("{}{path}", self.base))
                .token(&self.token)
                .timeout(8.seconds())
                .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
                .await,
        )
        .await
    }

    pub(super) async fn post<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        key: &str,
        data: Value,
    ) -> laravel::Result<T> {
        decode(
            client::post(format!("{}{path}", self.base))
                .token(&self.token)
                .timeout(10.seconds())
                .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
                .header("PayPal-Request-Id", key)
                .header("Prefer", "return=representation")
                .json(data)
                .await,
        )
        .await
    }
}

pub(super) async fn start(config: &Paypal, checkout: &Checkout) -> laravel::Result<Option<String>> {
    if checkout.paypal_order_id.is_none() && checkout.expires_at <= laravel::now().timestamp() {
        cancel_unstarted(checkout.id).await?;
        return Ok(None);
    }
    let api = Client::connect(config).await?;
    let order =
        if let Some(id) = &checkout.paypal_order_id {
            let order: Order = api.get(&format!("{ORDERS}/{id}")).await?;
            verify_order(checkout, &order)?;
            if checkout.expires_at <= laravel::now().timestamp()
                && matches!(order.status.as_str(), "CREATED" | "PAYER_ACTION_REQUIRED" | "SAVED")
                && !order_has_capture(&order)
            {
                cancel_unstarted(checkout.id).await?;
                return Ok(None);
            }
            process(&api, checkout, order).await?
        } else {
            let origin = laravel::config().app.url.trim_end_matches('/').to_owned();
            let return_url = format!("{origin}/payments/paypal/{}/return", checkout.id);
            let cancel_url = format!(
                "{origin}/payments/paypal/{}/cancel?reference={}",
                checkout.id, checkout.transaction_id
            );
            let order: Order = api.post(ORDERS, &checkout.transaction_id, json!({
            "intent": "CAPTURE",
            "purchase_units": [{
                "custom_id": checkout.transaction_id, "description": checkout.description,
                "amount": {"currency_code": checkout.currency, "value": display_amount(checkout.amount_minor)}
            }],
            "payment_source": {"paypal": {"experience_context": {
                "shipping_preference": "NO_SHIPPING", "user_action": "PAY_NOW", "return_url": return_url,
                "cancel_url": cancel_url
            }}}
        })).await?;
            identifier(&order.id).then_some(()).or_abort(502)?;
            let updated = db::table("payments")
                .filter(col("id").eq(checkout.id) & col("status").eq("pending"))
                .filter(col("paypal_order_id").is_null() | col("paypal_order_id").eq(&order.id))
                .update(values! { paypal_order_id: &order.id, updated_at: laravel::now().timestamp() })
                .await?;
            (updated == 1).then_some(()).or_abort(409)?;
            order
        };
    if !matches!(order.status.as_str(), "CREATED" | "PAYER_ACTION_REQUIRED" | "SAVED") {
        return Ok(None);
    }
    let link = order
        .links
        .into_iter()
        .find(|link| matches!(link.rel.as_str(), "approve" | "payer-action"))
        .or_abort(502)?;
    let url = url::Url::parse(&link.href).ok().or_abort(502)?;
    let host = if config.mode == "live" {
        "www.paypal.com"
    } else {
        "www.sandbox.paypal.com"
    };
    (url.scheme() == "https"
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(Some(link.href))
    .or_abort(502)
}

pub(crate) async fn approved(account: u64, id: i64, token: &str) -> laravel::Result<()> {
    identifier(token).then_some(()).or_abort(404)?;
    let checkout = db::table("payments")
        .filter(col("id").eq(id) & col("user_id").eq(account) & col("payment_gateway").eq("paypal"))
        .filter(col("paypal_order_id").eq(token))
        .first::<Checkout>()
        .await?
        .or_abort(404)?;
    if checkout.status == "pending" {
        let api = Client::connect(&configured().or_abort(404)?).await?;
        let order = api.get(&format!("{ORDERS}/{token}")).await?;
        process(&api, &checkout, order).await?;
    }
    Ok(())
}

pub(crate) async fn cancelled(account: u64, id: i64, reference: &str) -> laravel::Result<()> {
    db::table("payments")
        .filter(col("id").eq(id) & col("user_id").eq(account) & col("payment_gateway").eq("paypal"))
        .filter(col("transaction_id").eq(reference))
        .value::<i64>("id")
        .await?
        .or_abort(404)?;
    cancel_unstarted(id).await
}

pub(crate) async fn webhook(request: Request) -> laravel::Result<()> {
    let config = configured().or_abort(404)?;
    let event: Value = serde_json::from_slice(request.content().or_abort(400)?).map_err(|_| laravel::abort(400))?;
    let kind = event.get("event_type").and_then(Value::as_str).or_abort(400)?;
    if !matches!(
        kind,
        "CHECKOUT.ORDER.APPROVED"
            | "PAYMENT.CAPTURE.COMPLETED"
            | "PAYMENT.CAPTURE.PENDING"
            | "PAYMENT.CAPTURE.DENIED"
            | "PAYMENT.CAPTURE.REFUNDED"
            | "PAYMENT.REFUND.PENDING"
            | "PAYMENT.REFUND.FAILED"
    ) {
        return Ok(());
    }
    let cert = request.header("paypal-cert-url").or_abort(400)?;
    let cert_url = url::Url::parse(cert).ok().or_abort(400)?;
    (cert_url.scheme() == "https"
        && cert_url.port().is_none()
        && cert_url.username().is_empty()
        && cert_url.password().is_none()
        && matches!(
            cert_url.host_str(),
            Some("api.paypal.com" | "api-m.paypal.com" | "api.sandbox.paypal.com" | "api-m.sandbox.paypal.com")
        )
        && cert_url.path().starts_with("/v1/notifications/certs/"))
    .then_some(())
    .or_abort(400)?;

    let verification = json!({
        "auth_algo": request.header("paypal-auth-algo").or_abort(400)?,
        "cert_url": cert,
        "transmission_id": request.header("paypal-transmission-id").or_abort(400)?,
        "transmission_sig": request.header("paypal-transmission-sig").or_abort(400)?,
        "transmission_time": request.header("paypal-transmission-time").or_abort(400)?,
        "webhook_id": config.webhook_id,
        "webhook_event": event,
    });
    let api = Client::connect(&config).await?;
    let verified: Verification = api
        .post(
            "/v1/notifications/verify-webhook-signature",
            &laravel::str::ulid().to_string(),
            verification,
        )
        .await?;
    (verified.verification_status == "SUCCESS")
        .then_some(())
        .or_abort(400)?;
    let resource = event.get("resource").or_abort(400)?;
    if matches!(
        kind,
        "PAYMENT.CAPTURE.REFUNDED" | "PAYMENT.REFUND.PENDING" | "PAYMENT.REFUND.FAILED"
    ) {
        return super::refunds::paypal_changed(&api, resource).await;
    }
    if kind != "CHECKOUT.ORDER.APPROVED"
        && let Some(id) = resource.get("id").and_then(Value::as_str).filter(|id| identifier(id))
        && let Some(checkout) = find_pending(col("gateway_transaction_id").eq(id)).await?
    {
        let order = checkout.paypal_order_id.as_deref().or_abort(502)?;
        let capture: Capture = api.get(&format!("/v2/payments/captures/{id}")).await?;
        (capture.id == id && capture.amount.matches(&checkout))
            .then_some(())
            .or_abort(502)?;
        return persist_capture(checkout.id, order, &capture).await;
    }
    let order_id = if kind == "CHECKOUT.ORDER.APPROVED" {
        resource.get("id")
    } else {
        resource.pointer("/supplementary_data/related_ids/order_id")
    };
    if let Some(id) = order_id.and_then(Value::as_str).filter(|id| identifier(id))
        && let Some(checkout) = find_pending(col("paypal_order_id").eq(id)).await?
    {
        let order = api.get(&format!("{ORDERS}/{id}")).await?;
        process(&api, &checkout, order).await?;
    }
    Ok(())
}

async fn find_pending(condition: db::Condition) -> laravel::Result<Option<Checkout>> {
    db::table("payments")
        .filter(
            col("payment_gateway").eq("paypal")
                & col("status").eq("pending")
                & col("paypal_order_id").is_not_null()
                & condition,
        )
        .first()
        .await
}

async fn process(api: &Client, checkout: &Checkout, mut order: Order) -> laravel::Result<Order> {
    verify_order(checkout, &order)?;
    if order.status == "APPROVED" && !order_has_capture(&order) {
        let target = db::table("payments")
            .filter(col("id").eq(checkout.id) & col("status").eq("pending") & col("paypal_order_id").eq(&order.id));
        if checkout.paypal_capture_started_at.is_none() {
            target
                .clone()
                .filter(col("paypal_capture_started_at").is_null())
                .update(values! { paypal_capture_started_at: laravel::now().timestamp() })
                .await?;
        }
        if target.exists().await? {
            let path = format!("{ORDERS}/{}", order.id);
            let _: laravel::Result<Value> = api
                .post(
                    &format!("{path}/capture"),
                    &format!("{}-CAP", checkout.transaction_id),
                    json!({}),
                )
                .await;
            order = api.get(&path).await?;
            verify_order(checkout, &order)?;
            if order.status == "APPROVED" && !order_has_capture(&order) {
                return Err(laravel::abort(502));
            }
        }
    }

    if let Some(captures) = &order.purchase_units[0].payments
        && !captures.captures.is_empty()
    {
        let [capture] = captures.captures.as_slice() else {
            return Err(laravel::abort(502));
        };
        if !identifier(&capture.id) || !capture.amount.matches(checkout) {
            return Err(laravel::abort(502));
        }
        persist_capture(checkout.id, &order.id, capture).await?;
    } else if order.status == "VOIDED" {
        cancel_unstarted(checkout.id).await?;
    }
    Ok(order)
}

async fn persist_capture(id: i64, order: &str, capture: &Capture) -> laravel::Result<()> {
    db::transaction(async |_| {
        let target = db::table("payments")
            .filter(
                col("id").eq(id)
                    & col("status").eq("pending")
                    & col("payment_gateway").eq("paypal")
                    & col("paypal_order_id").eq(order),
            )
            .filter(col("gateway_transaction_id").is_null() | col("gateway_transaction_id").eq(&capture.id));
        let Some(checkout) = target.clone().lock_for_update().first::<Checkout>().await? else {
            return Ok(());
        };
        match capture.status.as_str() {
            "COMPLETED" => super::complete(target, &checkout, &capture.id, "paypal").await?,
            "PENDING" => {
                target
                    .update(values! { gateway_transaction_id: &capture.id, updated_at: laravel::now().timestamp() })
                    .await?;
            }
            "DECLINED" | "DENIED" | "FAILED" => {
                target
                    .update(values! { status: "failed", checkout_key: None::<String>,
                    gateway_transaction_id: &capture.id, updated_at: laravel::now().timestamp() })
                    .await?;
            }
            _ => {}
        }
        Ok(())
    })
    .await
}

async fn cancel_unstarted(id: i64) -> laravel::Result<()> {
    db::table("payments")
        .filter(col("id").eq(id) & col("payment_gateway").eq("paypal") & col("status").eq("pending"))
        .filter(col("paypal_capture_started_at").is_null())
        .filter(col("gateway_transaction_id").is_null())
        .update(values! { status: "cancelled", checkout_key: None::<String>, updated_at: laravel::now().timestamp() })
        .await?;
    Ok(())
}

fn verify_order(checkout: &Checkout, order: &Order) -> laravel::Result<()> {
    let [unit] = order.purchase_units.as_slice() else {
        return Err(laravel::abort(502));
    };
    (checkout.paypal_order_id.as_deref() == Some(&order.id)
        && unit.custom_id.as_deref() == Some(&checkout.transaction_id)
        && unit.amount.matches(checkout))
    .then_some(())
    .or_abort(502)
}

fn order_has_capture(order: &Order) -> bool {
    order.purchase_units.iter().any(|unit| {
        unit.payments
            .as_ref()
            .is_some_and(|payments| !payments.captures.is_empty())
    })
}

impl Money {
    fn matches(&self, checkout: &Checkout) -> bool {
        self.currency_code == checkout.currency
            && super::refunds::parse_amount(&self.value) == Some(checkout.amount_minor)
    }
}

pub(super) fn display_amount(minor: i64) -> String {
    format!("{}.{:02}", minor / 100, minor % 100)
}

pub(super) fn identifier(value: &str) -> bool {
    (1..=32).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

async fn decode<T: serde::de::DeserializeOwned>(
    response: Result<client::Response, client::Error>,
) -> laravel::Result<T> {
    let response = response.map_err(|_| laravel::abort(502))?;
    if !response.successful() {
        tracing::warn!(status = %response.status(), "PayPal rejected a request");
        return Err(laravel::abort(502));
    }
    response.json().map_err(|_| laravel::abort(502))
}
