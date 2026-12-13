use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use super::{administration, journals::Journal};
use crate::models::{User, UserPolicy};

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
    #[validate(one_of("returned", "cancelled"))]
    checkout: Option<String>,
    payment: Option<i64>,
}

#[derive(db::FromRow, Serialize)]
struct Entry {
    id: i64,
    payment_type: String,
    amount_minor: i64,
    currency: String,
    status: String,
    payment_gateway: Option<String>,
    transaction_id: Option<String>,
    refunded_amount_minor: Option<i64>,
    paid_at: Option<Timestamp>,
    created_at: Option<Timestamp>,
    title: Option<String>,
    journal_name: Option<String>,
    payer: Option<String>,
    refund_history: bool,
}

pub async fn index(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Page> {
    if filters.checkout.as_deref() == Some("returned")
        && let Some(id) = filters.payment
        && let Err(error) = crate::payments::reconcile(user.id, id).await
    {
        tracing::warn!(payment_id = id, ?error, "Checkout status could not be refreshed");
    }
    let query = db::table("payments as p").filter(col("p.user_id").eq(user.id));
    render(query, filters, None, "/payments".to_owned(), false).await
}

pub async fn journal(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, id).await?;
    let query = db::table("payments as p").filter(col("p.journal_id").eq(id));
    render(
        query,
        filters,
        Some(journal),
        format!("/admin/journals/{id}/payments"),
        true,
    )
    .await
}

pub async fn platform(user: Authenticated<User>, Query(filters): Query<Filters>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    render(
        db::table("payments as p"),
        filters,
        None,
        "/admin/payments".to_owned(),
        true,
    )
    .await
}

async fn render(
    query: db::Builder,
    filters: Filters,
    journal: Option<Journal>,
    path: String,
    administrator: bool,
) -> laravel::Result<Page> {
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let total = query.clone().count().await?;
    let entries: Vec<Entry> = query
        .left_join("manuscripts as m", col("m.id").eq(col("p.manuscript_id")))
        .left_join("journals as j", col("j.id").eq(col("p.journal_id")))
        .left_join("users as u", col("u.id").eq(col("p.user_id")))
        .select([
            "p.id",
            "p.payment_type",
            "p.amount_minor",
            "p.currency",
            "p.status",
            "p.payment_gateway",
            "p.transaction_id",
            "p.refunded_amount_minor",
            "p.paid_at",
            "p.created_at",
            "m.title",
            "j.name as journal_name",
            "u.name as payer",
        ])
        .add_select([db::raw!("CASE WHEN p.gateway_transaction_id IS NOT NULL AND p.status IN ('completed', 'refunded') AND ((p.payment_gateway = 'stripe' AND (p.stripe_session_id IS NOT NULL OR p.stripe_intent_id IS NOT NULL)) OR (p.payment_gateway = 'paypal' AND p.paypal_order_id IS NOT NULL)) THEN TRUE ELSE FALSE END").alias("refund_history")])
        .order_by(col("p.id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "PaymentHistory",
        props! {
            entries => entries, journal => journal, page => page, lastPage => total.div_ceil(20).max(1),
            path => path, administrator => administrator, checkout => filters.checkout.filter(|_| !administrator),
        },
    ))
}
