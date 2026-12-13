use laravel::db::{self, col};
use laravel::http::{IntoResponse, Response};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;

use super::journals;
use crate::{models::User, payments::subscriptions as billing, subscriptions::access_through};

#[derive(db::FromRow, Serialize)]
struct Term {
    id: i64,
    journal_id: Option<i64>,
    renewal_journal_id: Option<i64>,
    journal_name: Option<String>,
    plan: String,
    date_start: Date,
    date_end: Date,
    status: String,
}

#[derive(db::FromRow, Serialize)]
struct PendingJournal {
    id: i64,
    name: String,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

pub async fn index(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Response> {
    let today = laravel::now().date();
    let query = db::table("subscriptions as s")
        .join("subscription_types as t", col("t.id").eq(col("s.subscription_type_id")))
        .left_join("journals as j", col("j.id").eq(col("t.journal_id")))
        .left_join("payments as p", col("p.id").eq(col("s.payment_id")))
        .left_join(
            "subscription_renewal_cards as r",
            col("r.subscription_id").eq(col("s.id")),
        )
        .filter(col("s.user_id").eq(user.id) & col("t.subscription_type").eq("individual"));
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let total = query.clone().count().await?;
    let terms: Vec<Term> = query
        .select([
            "s.id",
            "t.name as plan",
            "j.name as journal_name",
            "s.date_start",
            "s.date_end",
        ])
        .add_select([
            db::raw!("CASE WHEN j.is_active THEN j.id ELSE NULL END").alias("journal_id"),
            db::raw!("CASE WHEN s.auto_renew AND s.status = 'active' AND s.date_end >= {today} AND p.status = 'completed' AND r.subscription_id IS NOT NULL THEN t.journal_id ELSE NULL END").alias("renewal_journal_id"),
            db::raw!(
                "CASE WHEN p.status = 'refunded' AND (p.stripe_session_id IS NOT NULL OR p.stripe_intent_id IS NOT NULL OR p.paypal_order_id IS NOT NULL) THEN 'refunded' ELSE s.status END"
            )
            .alias("status"),
        ])
        .order_by(col("s.date_end").desc())
        .order_by(col("s.id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    let pending: Vec<PendingJournal> = db::table("payments as p")
        .join("journals as j", col("j.id").eq(col("p.journal_id")))
        .join("subscription_checkouts as c", col("c.payment_id").eq(col("p.id")))
        .filter(col("c.renewing_subscription_id").is_null())
        .filter(col("p.user_id").eq(user.id) & col("p.status").eq("pending") & col("j.is_active").eq(true))
        .select(["j.id", "j.name"])
        .order_by("j.name")
        .order_by("j.id")
        .get()
        .await?;

    Ok(private_page(inertia::render(
        "ReaderSubscriptions",
        props! {
            terms => terms, pending => pending, page => page, lastPage => total.div_ceil(20).max(1),
            today => today,
        },
    )))
}

pub async fn show(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    let journal = journals::by_id(id).await?;
    let reader: Option<User> = request.user().await?;
    let today = laravel::now().date();
    let (state, access, pending) = match reader {
        Some(reader) if reader.email_verified_at.is_some() => (
            "verified",
            access_through(journal.id, reader.id, today).await?,
            billing::pending(journal.id, reader.id).await?,
        ),
        Some(_) => ("unverified", None, None),
        None => ("guest", None, None),
    };
    let offers = billing::available(journal.id).await?;
    Ok(private_page(inertia::render(
        "JournalSubscriptions",
        props! {
            journal => journal, offers => offers, pending => pending, accessThrough => access, accountState => state,
            gateways => crate::payments::gateways(),
            automaticBilling => crate::payments::renewals::enabled(),
        },
    )))
}

pub async fn destroy(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Redirect> {
    crate::payments::renewals::disable(user.id, journal).await?;
    Ok(Redirect::to("/my/subscriptions"))
}

fn private_page(page: Page) -> Response {
    let mut response = page.into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().expect("valid header"));
    response
}
