use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::Serialize;

use super::{Checkout, NewCheckout, choose_gateway, gateways, open, reserve};
use crate::subscriptions::{access_through, term_end};

pub(super) const KIND: &str = "subscription_fee";

#[derive(db::FromRow, Serialize)]
pub(crate) struct Offer {
    id: i64,
    name: String,
    description: Option<String>,
    cost_minor: i64,
    currency: String,
    duration_months: i64,
}

#[derive(db::FromRow, Serialize)]
pub(crate) struct Pending {
    plan_id: i64,
    name: String,
    amount_minor: i64,
    currency: String,
    duration_months: i64,
    gateway: String,
    save_card: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub(crate) struct Review {
    #[validate(min_value(1))]
    amount_minor: i64,
    #[validate(required, one_of("USD", "PHP"))]
    currency: String,
    #[validate(min_value(1), max_value(120))]
    duration_months: i64,
    access_through: Option<Date>,
    #[validate(one_of("stripe", "paypal"))]
    gateway: Option<String>,
    save_card: Option<bool>,
}

pub(crate) async fn available(journal: i64) -> laravel::Result<Vec<Offer>> {
    if gateways().is_empty() {
        return Ok(Vec::new());
    }
    offers(journal).order_by("sequence").order_by("id").get().await
}

pub(crate) async fn is_available(journal: i64) -> laravel::Result<bool> {
    if gateways().is_empty() {
        return Ok(false);
    }
    offers(journal).exists().await
}

pub(crate) async fn pending(journal: i64, account: u64) -> laravel::Result<Option<Pending>> {
    if gateways().is_empty() {
        return Ok(None);
    }
    open_checkout(journal, account)
        .join("subscription_checkouts as c", col("c.payment_id").eq(col("p.id")))
        .filter(col("c.renewing_subscription_id").is_null())
        .select([
            "c.subscription_type_id as plan_id",
            "p.description as name",
            "p.amount_minor",
            "p.currency",
            "c.duration_months",
            "p.payment_gateway as gateway",
            "c.save_card",
        ])
        .first()
        .await
}

pub(crate) async fn start(journal: i64, plan: i64, account: u64, review: Review) -> laravel::Result<Option<String>> {
    let save_card = review.save_card.unwrap_or_default();
    let checkout = db::transaction(async |_| {
        let user = db::table("users").filter(col("id").eq(account));
        user.lock_for_update().value::<u64>("id").await?.or_abort(404)?;
        if let Some(checkout) = open_checkout(journal, account).first::<Checkout>().await? {
            let (selected, months, saved, automatic): (i64, i64, bool, Option<i64>) = db::table("subscription_checkouts")
                .filter(col("payment_id").eq(checkout.id))
                .select(["subscription_type_id", "duration_months", "save_card", "renewing_subscription_id"])
                .first().await?.or_abort(409)?;
            if automatic.is_some() {
                laravel::validation::invalid!(amount_minor => "An automatic payment is already in progress for this journal.");
            }
            choose_gateway(review.gateway.as_deref(), Some(&checkout.payment_gateway))?;
            if selected != plan || saved != save_card {
                laravel::validation::invalid!(amount_minor => "Finish the checkout already in progress for this journal.");
            }
            check_terms(&review, checkout.amount_minor, &checkout.currency, months)?;
            return Ok(checkout);
        }

        let offer = offers(journal).filter(col("id").eq(plan)).lock_for_update()
            .first::<Offer>().await?.or_abort(404)?;
        check_terms(&review, offer.cost_minor, &offer.currency, offer.duration_months)?;
        let gateway = choose_gateway(review.gateway.as_deref(), None)?;
        if save_card && (gateway != "stripe" || !super::renewals::enabled()) {
            laravel::validation::invalid!(save_card => "Choose card payment with Stripe to turn on automatic renewal.");
        }

        let today = laravel::now().date();
        let through = access_through(journal, account, today).await?;
        if review.access_through != through {
            laravel::validation::invalid!(amount_minor => "Your subscription term changed. Refresh the page to review it.");
        }
        term_end(next_start(today, through)?, offer.duration_months)?;

        let title = offer.name.chars().take(120).collect::<String>();
        let checkout = reserve(NewCheckout {
            account, journal, manuscript: None, kind: KIND, title: &title,
            key: &checkout_key(journal, account), amount: offer.cost_minor, currency: &offer.currency,
            gateway,
        }).await?;
        db::table("subscription_checkouts").insert(values! {
            payment_id: checkout.id, subscription_type_id: offer.id, duration_months: offer.duration_months, save_card: save_card,
        }).await?;
        Ok(checkout)
    }).await?;
    open(&checkout).await
}

pub(super) async fn fulfill(checkout: &Checkout, now: Timestamp) -> laravel::Result<()> {
    let (plan, months) = purchase(checkout.id).await?;
    let journal = checkout.journal_id.or_abort(409)?;
    let Some(reader) = checkout.user_id else {
        tracing::warn!(
            payment_id = checkout.id,
            "Paid subscription has no remaining reader account"
        );
        return Ok(());
    };
    let account = db::table("users").filter(col("id").eq(reader));
    if account.lock_for_update().value::<u64>("id").await?.is_none() {
        tracing::warn!(
            payment_id = checkout.id,
            "Paid subscription has no remaining reader account"
        );
        return Ok(());
    }

    let today = laravel::now().date();
    let start = next_start(today, access_through(journal, reader, today).await?)?;
    let end = term_end(start, months)?;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: plan, user_id: reader, payment_id: checkout.id,
            date_start: start, date_end: end, status: "active", created_at: now, updated_at: now,
        })
        .await?;
    Ok(())
}

fn next_start(today: Date, through: Option<Date>) -> laravel::Result<Date> {
    match through {
        Some(date) => Ok(date.tomorrow()?),
        None => Ok(today),
    }
}

pub(super) fn checkout_key(journal: i64, account: u64) -> String {
    format!("subscription:{journal}:{account}")
}

pub(super) fn open_checkout(journal: i64, account: u64) -> db::Builder {
    db::table("payments as p").filter(
        col("p.user_id").eq(account)
            & col("p.checkout_key").eq(checkout_key(journal, account))
            & col("p.status").eq("pending"),
    )
}

async fn purchase(id: i64) -> laravel::Result<(i64, i64)> {
    db::table("subscription_checkouts")
        .filter(col("payment_id").eq(id))
        .select(["subscription_type_id", "duration_months"])
        .first()
        .await?
        .or_abort(409)
}

pub(super) fn offers(journal: i64) -> db::Builder {
    db::table("subscription_types")
        .filter(col("journal_id").eq(journal) & col("subscription_type").eq("individual"))
        .filter(col("self_service").eq(true) & col("is_active").eq(true) & col("format_online").eq(true))
        .filter(
            col("currency").is_in(["USD", "PHP"]) & col("cost_minor").ge(1_i64) & col("cost_minor").le(99_999_999_i64),
        )
        .filter(col("duration_months").ge(1_i64) & col("duration_months").le(120_i64))
}

fn check_terms(review: &Review, amount: i64, currency: &str, months: i64) -> laravel::Result<()> {
    if review.amount_minor != amount || review.currency != currency || review.duration_months != months {
        laravel::validation::invalid!(amount_minor => "The plan terms changed. Refresh this page to review them.");
    }
    Ok(())
}
