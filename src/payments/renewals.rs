use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::civil::Date;
use serde::Deserialize;

use super::stripe::stripe_identifier;
use super::subscriptions::{self, KIND};
use super::{Checkout, NewCheckout, checkout_config, complete, reserve};
use crate::http::handlers::notifications;
use crate::subscriptions::{access_through, individual_online};

const INTENTS: &str = "https://api.stripe.com/v1/payment_intents";

#[derive(db::FromRow)]
pub(super) struct Card {
    stripe_customer_id: String,
    stripe_payment_method_id: String,
}

#[derive(db::FromRow)]
struct DueTerm {
    id: i64,
    reader: u64,
    journal: i64,
    plan: i64,
    duration_months: i64,
    amount_minor: i64,
    currency: String,
}

#[derive(Deserialize)]
struct Intent {
    id: String,
    status: String,
    amount: i64,
    amount_received: i64,
    currency: String,
    customer: Option<String>,
    payment_method: Option<String>,
    setup_future_usage: Option<String>,
}

pub(crate) fn enabled() -> bool {
    checkout_config().is_some_and(|config| config.subscription_auto_renew)
}

pub(super) async fn save_card(payment: &Checkout) -> laravel::Result<bool> {
    if payment.payment_type != KIND {
        return Ok(false);
    }
    Ok(checkouts()
        .filter(col("payment_id").eq(payment.id))
        .value("save_card")
        .await?
        .unwrap_or(false))
}

pub(super) async fn checkout_card(payment: &Checkout, intent: &str, customer: &str) -> laravel::Result<Option<Card>> {
    if !save_card(payment).await? || !stripe_identifier(intent, "pi_") || !stripe_identifier(customer, "cus_") {
        return Ok(None);
    }
    let config = checkout_config().or_abort(503)?;
    let secret = config.secret.as_deref().or_abort(503)?;
    let gateway = retrieve(secret, intent).await?;
    if gateway.id == intent
        && gateway.matches(payment)
        && gateway.amount_received == payment.amount_minor
        && gateway.status == "succeeded"
        && gateway.customer.as_deref() == Some(customer)
        && gateway.setup_future_usage.as_deref() == Some("off_session")
        && let Some(method) = gateway.payment_method.filter(|method| stripe_identifier(method, "pm_"))
    {
        return Ok(Some(Card {
            stripe_customer_id: customer.to_owned(),
            stripe_payment_method_id: method,
        }));
    }
    tracing::warn!(payment_id = payment.id, "Paid Checkout did not confirm a reusable card");
    Ok(None)
}

pub(super) async fn attach(payment: &Checkout, card: &Card) -> laravel::Result<()> {
    let Some(term) = db::table("subscriptions")
        .filter(col("payment_id").eq(payment.id))
        .value::<i64>("id")
        .await?
    else {
        return Ok(());
    };
    db::table("subscription_renewal_cards")
        .insert(values! {
            subscription_id: term, stripe_customer_id: &card.stripe_customer_id,
            stripe_payment_method_id: &card.stripe_payment_method_id,
        })
        .await?;
    term_row(term).update(values! { auto_renew: true }).await?;
    Ok(())
}

pub(crate) async fn disable(reader: u64, journal: i64) -> laravel::Result<()> {
    db::transaction(async |_| {
        lock_reader(reader).await?;
        let terms = db::table("subscription_types")
            .filter(col("journal_id").eq(journal))
            .select(["id"]);
        let enrolled = db::table("subscription_renewal_cards").select(["subscription_id"]);
        db::table("subscriptions")
            .filter(col("user_id").eq(reader) & col("subscription_type_id").is_in(terms))
            .filter(col("auto_renew").eq(true) & col("id").is_in(enrolled))
            .update(values! { auto_renew: false, updated_at: laravel::now().timestamp() })
            .await?;
        Ok(())
    })
    .await
}

pub async fn charge_due() -> laravel::Result<()> {
    let Some(config) = checkout_config() else { return Ok(()) };
    let secret = config.secret.as_deref().or_abort(503)?;
    if config.subscription_auto_renew {
        let mut terms = due(laravel::now().date())
            .filter(!db::exists(
                checkouts().filter(col("renewing_subscription_id").eq(col("s.id"))),
            ))
            .select(["s.id"])
            .lazy_by_id::<i64>(100, "s.id");
        while let Some(term) = terms.try_next().await? {
            if let Err(error) = reserve_term(term).await {
                tracing::warn!(term, status = %error.status(), "Automatic renewal could not be reserved");
            }
        }
    }

    let pending = checkouts()
        .filter(col("renewing_subscription_id").is_not_null())
        .select(["payment_id"]);
    let mut payments = db::table("payments")
        .filter(col("status").eq("pending") & col("id").is_in(pending))
        .lazy_by_id::<Checkout>(100, "id");
    while let Some(payment) = payments.try_next().await? {
        if let Err(error) = process(secret, &payment, config.subscription_auto_renew).await {
            tracing::warn!(payment_id = payment.id, status = %error.status(), "Automatic renewal could not be reconciled");
        }
    }
    Ok(())
}

async fn reserve_term(id: i64) -> laravel::Result<()> {
    let Some(source) = due_term(id).await? else {
        return Ok(());
    };
    db::transaction(async |_| {
        lock_reader(source.reader).await?;
        if !eligible(&source).await?
            || checkouts()
                .filter(col("renewing_subscription_id").eq(id))
                .exists()
                .await?
            || subscriptions::open_checkout(source.journal, source.reader)
                .exists()
                .await?
        {
            return Ok(());
        }
        let payment = reserve(NewCheckout {
            account: source.reader,
            journal: source.journal,
            manuscript: None,
            kind: KIND,
            title: "Automatic subscription renewal",
            key: &subscriptions::checkout_key(source.journal, source.reader),
            amount: source.amount_minor,
            currency: &source.currency,
            gateway: "stripe",
        })
        .await?;
        checkouts()
            .insert(values! {
                payment_id: payment.id, subscription_type_id: source.plan, duration_months: source.duration_months,
                renewing_subscription_id: id,
            })
            .await?;
        Ok(())
    })
    .await
}

async fn process(secret: &str, payment: &Checkout, allow_charges: bool) -> laravel::Result<()> {
    let source: i64 = checkouts()
        .filter(col("payment_id").eq(payment.id))
        .value("renewing_subscription_id")
        .await?
        .or_abort(409)?;
    let card: Card = cards(source).first().await?.or_abort(409)?;
    let mut intent = if let Some(id) = &payment.stripe_intent_id {
        let intent = retrieve(secret, id).await?;
        (intent.id == *id).then_some(()).or_abort(502)?;
        intent
    } else {
        if !allow_charges || !due_to_charge(source).await? {
            update_failed(payment.id, source, None, "cancelled").await?;
            return Ok(());
        }
        let Some(intent) = create_intent(secret, payment, &card).await? else {
            update_failed(payment.id, source, None, "failed").await?;
            return Ok(());
        };
        intent.verify(payment, &card)?;
        let recorded = pending_payment(payment.id)
            .filter(col("stripe_intent_id").is_null())
            .update(values! { stripe_intent_id: &intent.id, updated_at: laravel::now().timestamp() })
            .await?;
        if recorded == 0 {
            return Ok(());
        }
        intent
    };
    intent.verify(payment, &card)?;
    if intent.status == "requires_confirmation" {
        if allow_charges && due_to_charge(source).await? {
            intent = confirm(secret, payment, &intent.id).await?;
            intent.verify(payment, &card)?;
        } else {
            cancel_intent(secret, &intent.id).await?;
            return update_failed(payment.id, source, Some(&intent.id), "cancelled").await;
        }
    }
    match intent.status.as_str() {
        "succeeded" if intent.amount_received == payment.amount_minor => {
            settle(payment.id, source, &intent.id, &card).await?
        }
        "requires_payment_method" | "canceled" => {
            update_failed(payment.id, source, Some(&intent.id), "failed").await?;
        }
        "requires_action" => {
            cancel_intent(secret, &intent.id).await?;
            update_failed(payment.id, source, Some(&intent.id), "failed").await?;
        }
        "succeeded" => return Err(laravel::abort(502)),
        _ => {}
    }
    Ok(())
}

async fn settle(id: i64, source: i64, intent: &str, card: &Card) -> laravel::Result<()> {
    db::transaction(async |_| {
        let payment = pending_payment(id).filter(col("stripe_intent_id").eq(intent));
        let Some(checkout) = payment.clone().lock_for_update().first::<Checkout>().await? else {
            return Ok(());
        };
        complete(payment, &checkout, intent, "card").await?;
        let carry = term_row(source)
            .filter(col("auto_renew").eq(true))
            .update(values! { auto_renew: false, updated_at: laravel::now().timestamp() })
            .await?;
        if carry == 1 {
            attach(&checkout, card).await?;
        }
        Ok(())
    })
    .await
}

async fn update_failed(id: i64, source: i64, intent: Option<&str>, status: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let payment = pending_payment(id).filter(match intent {
            Some(intent) => col("stripe_intent_id").eq(intent),
            None => col("stripe_intent_id").is_null(),
        });
        let now = laravel::now().timestamp();
        let changed = payment
            .update(values! { status: status, checkout_key: None::<String>, updated_at: now })
            .await?;
        if changed == 1 {
            term_row(source)
                .update(values! { auto_renew: false, updated_at: now })
                .await?;
            if status == "failed"
                && let Some((Some(reader), Some(journal))) = db::table("payments")
                    .filter(col("id").eq(id))
                    .select(["user_id", "journal_id"])
                    .first::<(Option<i64>, Option<i64>)>()
                    .await?
            {
                notifications::to_user(
                    reader, journal, "subscription_auto_renewal_failed", "Automatic renewal did not go through",
                    "Your card could not renew this subscription. Visit the journal's subscription page to pay for a new term.",
                    &format!("/journals/{journal}/subscriptions"),
                ).await?;
            }
        }
        Ok(())
    })
    .await
}

fn due(today: Date) -> db::Builder {
    individual_online()
        .join(
            "subscription_renewal_cards as r",
            col("r.subscription_id").eq(col("s.id")),
        )
        .join(
            "subscription_checkouts as c",
            col("c.payment_id").eq(col("s.payment_id")),
        )
        .join("payments as p", col("p.id").eq(col("s.payment_id")))
        .join("journals as j", col("j.id").eq(col("t.journal_id")))
        .join("users as u", col("u.id").eq(col("s.user_id")))
        .filter(col("s.date_start").le(today) & col("s.date_end").eq(today) & col("s.auto_renew").eq(true))
        .filter(col("p.status").eq("completed") & col("p.payment_gateway").eq("stripe"))
        .filter(col("u.email_verified_at").is_not_null() & col("j.is_active").eq(true))
}

async fn due_term(id: i64) -> laravel::Result<Option<DueTerm>> {
    due(laravel::now().date())
        .filter(col("s.id").eq(id))
        .select([
            "s.id",
            "s.user_id as reader",
            "t.journal_id as journal",
            "t.id as plan",
            "c.duration_months",
            "p.amount_minor",
            "p.currency",
        ])
        .first()
        .await
}

async fn eligible(term: &DueTerm) -> laravel::Result<bool> {
    let today = laravel::now().date();
    Ok(due(today).filter(col("s.id").eq(term.id)).exists().await?
        && subscriptions::offers(term.journal)
            .filter(
                col("id").eq(term.plan)
                    & col("cost_minor").eq(term.amount_minor)
                    & col("currency").eq(&term.currency)
                    & col("duration_months").eq(term.duration_months),
            )
            .exists()
            .await?
        && access_through(term.journal, term.reader, today).await? == Some(today))
}

async fn due_to_charge(source: i64) -> laravel::Result<bool> {
    match due_term(source).await? {
        Some(term) => eligible(&term).await,
        None => Ok(false),
    }
}

fn checkouts() -> db::Builder {
    db::table("subscription_checkouts")
}
fn term_row(id: i64) -> db::Builder {
    db::table("subscriptions").filter(col("id").eq(id))
}
fn cards(term: i64) -> db::Builder {
    db::table("subscription_renewal_cards").filter(col("subscription_id").eq(term))
}
fn pending_payment(id: i64) -> db::Builder {
    db::table("payments").filter(col("id").eq(id) & col("status").eq("pending"))
}

async fn lock_reader(reader: u64) -> laravel::Result<()> {
    db::table("users")
        .filter(col("id").eq(reader))
        .lock_for_update()
        .value::<u64>("id")
        .await?
        .or_abort(404)?;
    Ok(())
}

impl Intent {
    fn matches(&self, payment: &Checkout) -> bool {
        self.amount == payment.amount_minor && self.currency.eq_ignore_ascii_case(&payment.currency)
    }

    fn verify(&self, payment: &Checkout, card: &Card) -> laravel::Result<()> {
        (stripe_identifier(&self.id, "pi_")
            && self.matches(payment)
            && self.customer.as_deref() == Some(&card.stripe_customer_id)
            && (self.payment_method.as_deref() == Some(&card.stripe_payment_method_id)
                || self.status == "requires_payment_method" && self.payment_method.is_none()))
        .then_some(())
        .or_abort(502)
    }
}

fn stripe_request(request: client::PendingRequest, secret: &str) -> client::PendingRequest {
    request
        .token(secret)
        .timeout(10.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
}

async fn retrieve(secret: &str, intent: &str) -> laravel::Result<Intent> {
    stripe_identifier(intent, "pi_").then_some(()).or_abort(502)?;
    read_intent(
        stripe_request(client::get(format!("{INTENTS}/{intent}")), secret)
            .send()
            .await?,
    )
}

async fn create_intent(secret: &str, payment: &Checkout, card: &Card) -> laravel::Result<Option<Intent>> {
    let response = stripe_request(client::post(INTENTS), secret)
        .header("Idempotency-Key", format!("{}-create", payment.transaction_id))
        .form([
            ("amount", payment.amount_minor.to_string()),
            ("currency", payment.currency.to_ascii_lowercase()),
            ("customer", card.stripe_customer_id.clone()),
            ("payment_method", card.stripe_payment_method_id.clone()),
            ("payment_method_types[0]", "card".to_owned()),
            ("confirm", "false".to_owned()),
        ])
        .await?;
    if matches!(response.status().as_u16(), 400 | 402 | 404) {
        return Ok(None);
    }
    Ok(Some(read_intent(response)?))
}

async fn confirm(secret: &str, payment: &Checkout, intent: &str) -> laravel::Result<Intent> {
    let response = stripe_request(client::post(format!("{INTENTS}/{intent}/confirm")), secret)
        .header("Idempotency-Key", format!("{}-confirm", payment.transaction_id))
        .form([("off_session", "true"), ("error_on_requires_action", "true")])
        .await?;
    let result = if response.status().as_u16() == 402 {
        let body: serde_json::Value = response.json()?;
        serde_json::from_value(body["error"]["payment_intent"].clone()).map_err(|_| laravel::abort(502))?
    } else {
        read_intent(response)?
    };
    (result.id == intent).then_some(result).or_abort(502)
}

async fn cancel_intent(secret: &str, intent: &str) -> laravel::Result<()> {
    let response = stripe_request(client::post(format!("{INTENTS}/{intent}/cancel")), secret)
        .send()
        .await?;
    let cancelled = read_intent(response)?;
    (cancelled.id == intent && cancelled.status == "canceled")
        .then_some(())
        .or_abort(502)
}

fn read_intent(response: client::Response) -> laravel::Result<Intent> {
    response.successful().then_some(()).or_abort(502)?;
    response.json().map_err(|_| laravel::abort(502))
}
