use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::config::services::{ManuscriptFees, Stripe};

pub(crate) mod paypal;
pub(crate) mod refunds;
pub mod renewals;
pub(crate) mod stripe;
pub(crate) mod subscriptions;

#[derive(Clone, Copy)]
pub(crate) enum Fee {
    Submission,
    Publication,
}

impl Fee {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "submission_fee" => Some(Self::Submission),
            "publication_charge" => Some(Self::Publication),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Submission => "submission_fee",
            Self::Publication => "publication_charge",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Submission => "Submission fee",
            Self::Publication => "Publication charge",
        }
    }

    fn checkout_key(self, manuscript: i64) -> String {
        format!("manuscript:{manuscript}:{}", self.key())
    }

    fn applies(self, status: &str) -> bool {
        match self {
            Self::Submission => !matches!(status, "draft" | "withdrawn" | "rejected" | "desk_rejected"),
            Self::Publication => matches!(
                status,
                "accepted"
                    | "copyediting"
                    | "in_copyediting"
                    | "awaiting_author_approval"
                    | "ready_for_publication"
                    | "published"
                    | "published_online_first"
            ),
        }
    }

    fn price(self, settings: &ManuscriptFees) -> Option<i64> {
        let amount = match self {
            Self::Submission => settings.submission?,
            Self::Publication => settings.publication?,
        };
        (1..=99_999_999).contains(&amount).then_some(amount)
    }
}

#[derive(Serialize)]
pub(crate) struct FeeOption {
    key: &'static str,
    title: &'static str,
    amount_minor: i64,
    currency: String,
    gateways: Vec<&'static str>,
}

#[derive(db::FromRow)]
pub(super) struct Checkout {
    id: i64,
    user_id: Option<u64>,
    journal_id: Option<i64>,
    payment_type: String,
    transaction_id: String,
    amount_minor: i64,
    currency: String,
    status: String,
    checkout_key: Option<String>,
    description: String,
    expires_at: Timestamp,
    stripe_session_id: Option<String>,
    stripe_intent_id: Option<String>,
    payment_gateway: String,
    paypal_order_id: Option<String>,
    paypal_capture_started_at: Option<Timestamp>,
}

pub(crate) async fn available(manuscript: i64, status: &str) -> laravel::Result<Vec<FeeOption>> {
    let Some((settings, currency)) = setup() else {
        return Ok(Vec::new());
    };
    let mut options = Vec::new();
    for fee in [Fee::Submission, Fee::Publication] {
        if let Some(configured) = fee.price(&settings)
            && fee.applies(status)
            && !already_paid(manuscript, fee).await?
        {
            let pending = db::table("payments")
                .filter(col("checkout_key").eq(fee.checkout_key(manuscript)) & col("status").eq("pending"))
                .select(["amount_minor", "currency", "payment_gateway"])
                .first::<(i64, String, String)>()
                .await?;
            let (amount, currency, gateway) = match pending {
                Some((amount, currency, gateway)) => (amount, currency, Some(gateway)),
                None => (configured, currency.clone(), None),
            };
            options.push(FeeOption {
                key: fee.key(),
                title: fee.title(),
                amount_minor: amount,
                currency,
                gateways: gateways_for(gateway.as_deref()),
            });
        }
    }
    Ok(options)
}

pub(crate) async fn start(
    manuscript: i64,
    journal: i64,
    account: u64,
    fee: Fee,
    agreed: (i64, &str),
    requested_gateway: Option<&str>,
) -> laravel::Result<Option<String>> {
    let (settings, currency) = setup().or_abort(404)?;
    let (agreed_amount, agreed_currency) = agreed;
    let amount = fee.price(&settings).or_abort(404)?;
    let checkout = db::transaction(async |_| {
        let status = db::table("manuscripts")
            .filter(col("id").eq(manuscript) & col("journal_id").eq(journal) & col("user_id").eq(account))
            .lock_for_update()
            .value::<String>("status")
            .await?
            .or_abort(404)?;
        fee.applies(&status).then_some(()).or_abort(404)?;
        if already_paid(manuscript, fee).await? {
            return Ok(None);
        }

        let key = fee.checkout_key(manuscript);
        let existing = db::table("payments").filter(col("checkout_key").eq(&key) & col("user_id").eq(account));
        if let Some(checkout) = existing.clone().first::<Checkout>().await? {
            choose_gateway(requested_gateway, Some(&checkout.payment_gateway))?;
            check_price(
                checkout.amount_minor,
                &checkout.currency,
                agreed_amount,
                agreed_currency,
            )?;
            return Ok(Some(checkout));
        }
        if charges(manuscript, fee)
            .filter(col("status").is_in(["pending", "processing"]) & col("gateway_transaction_id").is_not_null())
            .exists()
            .await?
        {
            return Err(laravel::abort(409));
        }
        check_price(amount, &currency, agreed_amount, agreed_currency)?;

        let checkout = reserve(NewCheckout {
            account,
            journal,
            manuscript: Some(manuscript),
            kind: fee.key(),
            title: fee.title(),
            key: &key,
            amount,
            currency: &currency,
            gateway: choose_gateway(requested_gateway, None)?,
        })
        .await?;
        Ok(Some(checkout))
    })
    .await?;
    let Some(checkout) = checkout else {
        return Ok(None);
    };
    (checkout.status == "pending").then_some(()).or_abort(409)?;
    open(&checkout).await
}

struct NewCheckout<'a> {
    account: u64,
    journal: i64,
    manuscript: Option<i64>,
    kind: &'a str,
    title: &'a str,
    key: &'a str,
    amount: i64,
    currency: &'a str,
    gateway: &'static str,
}

async fn reserve(charge: NewCheckout<'_>) -> laravel::Result<Checkout> {
    let now = laravel::now().timestamp();
    let expires = Timestamp::from_second(now.as_second() + 7200)?;
    let id = db::table("payments").insert_get_id(values! {
        user_id: charge.account, journal_id: charge.journal, manuscript_id: charge.manuscript,
        payment_type: charge.kind, transaction_id: format!("SH-{}", laravel::str::ulid()),
        amount_minor: charge.amount, currency: charge.currency, status: "pending", payment_gateway: charge.gateway,
        checkout_key: charge.key, description: charge.title, expires_at: expires, created_at: now, updated_at: now,
    }, "id").await?;
    db::table("payments")
        .filter(col("id").eq(id))
        .first()
        .await?
        .or_abort(409)
}

pub(crate) async fn reconcile(account: u64, id: i64) -> laravel::Result<()> {
    let config = laravel::config();
    let stripe = config.section::<Stripe>();
    let Some(secret) = stripe.secret.as_deref().filter(|key| !key.is_empty()) else {
        return Ok(());
    };
    let checkout = db::table("payments")
        .filter(col("id").eq(id) & col("user_id").eq(account))
        .filter(col("status").eq("pending") & col("stripe_session_id").is_not_null())
        .first::<Checkout>()
        .await?;
    if let Some(checkout) = checkout {
        stripe::reconcile(secret, &checkout).await?;
    }
    Ok(())
}

fn check_price(amount: i64, currency: &str, agreed_amount: i64, agreed_currency: &str) -> laravel::Result<()> {
    if amount != agreed_amount || currency != agreed_currency {
        laravel::validation::invalid!(amount_minor => "The fee changed. Refresh this page to review the current price.");
    }
    Ok(())
}

fn setup() -> Option<(ManuscriptFees, String)> {
    let config = laravel::config();
    let settings = config.section::<ManuscriptFees>();
    let currency = settings.currency.to_ascii_uppercase();
    (supported_currency(&currency) && !gateways().is_empty()).then(|| (settings.clone(), currency))
}

pub(crate) fn gateways() -> Vec<&'static str> {
    [
        checkout_config().map(|_| "stripe"),
        paypal::configured().map(|_| "paypal"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn gateways_for(existing: Option<&str>) -> Vec<&'static str> {
    gateways()
        .into_iter()
        .filter(|gateway| existing.is_none_or(|existing| existing == *gateway))
        .collect()
}

fn choose_gateway(requested: Option<&str>, existing: Option<&str>) -> laravel::Result<&'static str> {
    let selection = requested.or(existing);
    let available = gateways_for(existing);
    let Some(gateway) = available
        .into_iter()
        .find(|gateway| selection.is_none_or(|selected| selected == *gateway))
    else {
        laravel::validation::invalid!(gateway => "Choose an available payment method or finish your existing checkout.");
    };
    Ok(gateway)
}

async fn open(checkout: &Checkout) -> laravel::Result<Option<String>> {
    match checkout.payment_gateway.as_str() {
        "stripe" => stripe::start(&checkout_config().or_abort(404)?, checkout).await,
        "paypal" => paypal::start(&paypal::configured().or_abort(404)?, checkout).await,
        _ => Err(laravel::abort(404)),
    }
}

async fn complete(entry: db::Builder, checkout: &Checkout, transaction: &str, method: &str) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let checkout_key = if checkout.payment_type == subscriptions::KIND {
        subscriptions::fulfill(checkout, now).await?;
        None
    } else {
        checkout.checkout_key.as_deref()
    };
    entry
        .update(values! {
            status: "completed", gateway_transaction_id: transaction, payment_method: method,
            checkout_key: checkout_key, paid_at: now, updated_at: now,
        })
        .await?;
    Ok(())
}

fn checkout_config() -> Option<Stripe> {
    let config = laravel::config();
    let stripe = config.section::<Stripe>();
    stripe.secret.as_deref().filter(|key| !key.is_empty())?;
    stripe.webhook_secret.as_deref().filter(|key| !key.is_empty())?;
    Some(stripe.clone())
}

pub(crate) fn supported_currency(currency: &str) -> bool {
    matches!(currency, "USD" | "PHP")
}

async fn already_paid(manuscript: i64, fee: Fee) -> laravel::Result<bool> {
    charges(manuscript, fee)
        .filter(
            col("status").eq("completed")
                | (col("status").eq("refunded") & col("refunded_amount_minor").lt(col("amount_minor"))),
        )
        .exists()
        .await
}

fn charges(manuscript: i64, fee: Fee) -> db::Builder {
    db::table("payments").filter(col("manuscript_id").eq(manuscript) & col("payment_type").eq(fee.key()))
}
