use laravel::db::{self, col};
use laravel::http::{IntoResponse, Response, StatusCode};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::json;

use super::administration;
use crate::{
    models::User,
    payments::refunds::{self, Payment, Refund, RefundRequest},
};

pub(crate) async fn index(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Response> {
    let payment = authorized(&user, id).await?;
    let entries = refunds::history(id).order_by(col("id").desc()).get::<Refund>().await?;
    let subscription = db::table("subscription_checkouts")
        .filter(col("payment_id").eq(id))
        .exists()
        .await?;
    let refunded = payment.refunded_amount_minor.unwrap_or(0);
    let path = match payment.journal_id {
        Some(journal) => format!("/admin/journals/{journal}/payments"),
        None => "/admin/payments".to_owned(),
    };
    let mut response = inertia::render(
        "PaymentRefunds",
        props! {
            payment => json!({
                "id": payment.id,
                "currency": payment.currency,
                "amount_minor": payment.amount_minor,
                "refunded_minor": refunded,
                "reference": payment.transaction_id,
            "provider": if payment.payment_gateway == "paypal" { "PayPal" } else { "Stripe" },
            }),
            refunds => entries, paymentsPath => path, enabled => refunds::enabled(&payment.payment_gateway), subscription => subscription,
        },
    )
    .into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().expect("valid header"));
    Ok(response)
}

pub(crate) async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(input): Valid<RefundRequest>,
) -> laravel::Result<Redirect> {
    authorized(&user, id).await?;
    match refunds::submit(id, user.id, input).await {
        Err(error) if error.status() == StatusCode::BAD_GATEWAY => {
            laravel::validation::invalid!(amount => "The payment provider did not confirm the refund. Check the recorded attempt before retrying.");
        }
        other => other?,
    }
    Ok(Redirect::to(format!("/admin/payments/{id}/refunds")))
}

async fn authorized(user: &User, id: i64) -> laravel::Result<Payment> {
    let payment = refunds::managed()
        .filter(col("id").eq(id))
        .first::<Payment>()
        .await?
        .or_abort(404)?;
    if user.role != "super_admin" {
        administration::for_journal(user, payment.journal_id.or_abort(404)?).await?;
    }
    Ok(payment)
}
