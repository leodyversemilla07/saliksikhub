use laravel::db::{self, col, values};
use laravel::prelude::*;
use serde::Serialize;

use super::administration;
use crate::models::User;

#[derive(db::FromRow, Serialize)]
pub(super) struct Plan {
    id: i64,
    name: String,
    description: Option<String>,
    cost_minor: i64,
    currency: String,
    pub(super) duration_months: i64,
    pub(super) subscription_type: String,
    format_online: bool,
    format_print: bool,
    pub(super) is_active: bool,
    self_service: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PlanForm {
    #[validate(required, max_length(120))]
    name: String,
    #[validate(max_length(1000))]
    description: Option<String>,
    #[validate(required, max_length(11))]
    price: String,
    #[transform(uppercase)]
    #[validate(required, min_length(3), max_length(3))]
    currency: String,
    #[validate(min_value(1), max_value(120))]
    duration_months: i64,
    #[validate(one_of("individual", "institutional"))]
    subscription_type: Option<String>,
    #[serde(default)]
    format_online: bool,
    #[serde(default)]
    format_print: bool,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    self_service: bool,
}

pub async fn store(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<PlanForm>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let cost = validate(&form)?;
    let Some(kind) = &form.subscription_type else {
        laravel::validation::invalid!(subscription_type => "Choose a plan type.");
    };
    validate_checkout(&form, kind, cost)?;
    let now = laravel::now().timestamp();
    db::table("subscription_types")
        .insert(values! {
            journal_id: journal, name: form.name.trim(), description: form.description, cost_minor: cost,
            currency: &form.currency, duration_months: form.duration_months, subscription_type: kind,
            format_online: form.format_online, format_print: form.format_print, is_active: form.is_active,
            self_service: form.self_service, created_at: now, updated_at: now,
        })
        .await?;
    Ok(Redirect::to(format!("/admin/journals/{journal}/subscriptions")))
}

pub async fn update(
    user: Authenticated<User>,
    Params((journal, plan)): Params<(i64, i64)>,
    Valid(form): Valid<PlanForm>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let plan = plans(journal).filter(col("id").eq(plan));
    let kind = plan.clone().value::<String>("subscription_type").await?.or_abort(404)?;
    let cost = validate(&form)?;
    validate_checkout(&form, &kind, cost)?;
    plan.update(values! {
        name: form.name.trim(), description: form.description, cost_minor: cost, currency: &form.currency,
        duration_months: form.duration_months, format_online: form.format_online, format_print: form.format_print,
        is_active: form.is_active, self_service: form.self_service, updated_at: laravel::now().timestamp(),
    })
    .await?;
    Ok(Redirect::to(format!("/admin/journals/{journal}/subscriptions")))
}

pub(super) fn plans(journal: i64) -> db::Builder {
    db::table("subscription_types").filter(col("journal_id").eq(journal))
}

fn validate_checkout(form: &PlanForm, kind: &str, amount: i64) -> laravel::Result<()> {
    if form.self_service && (kind != "individual" || !form.format_online) {
        laravel::validation::invalid!(self_service => "Online checkout requires an individual plan with online access.");
    }
    if form.self_service
        && (!crate::payments::supported_currency(&form.currency) || !(1..=99_999_999).contains(&amount))
    {
        laravel::validation::invalid!(price => "Online checkout requires a price between 0.01 and 999,999.99 in USD or PHP.");
    }
    Ok(())
}

fn validate(form: &PlanForm) -> laravel::Result<i64> {
    if form.name.trim().is_empty() {
        laravel::validation::invalid!(name => "Enter a plan name.");
    }
    if !form.currency.bytes().all(|byte| byte.is_ascii_uppercase()) {
        laravel::validation::invalid!(currency => "Use a three-letter currency code.");
    }
    if !form.format_online && !form.format_print {
        laravel::validation::invalid!(format_online => "Select online access or print.");
    }
    let (whole, fraction) = form.price.split_once('.').unwrap_or((&form.price, ""));
    if whole.is_empty()
        || whole.len() > 8
        || fraction.len() > 2
        || !whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
    {
        laravel::validation::invalid!(price => "Enter a price from 0 to 99,999,999.99 with up to two decimal places.");
    }
    let major = whole.parse::<i64>().ok().or_abort(422)?;
    let cents = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok().or_abort(422)? * 10,
        _ => fraction.parse::<i64>().ok().or_abort(422)?,
    };
    Ok(major * 100 + cents)
}

pub mod legacy {
    use super::*;

    pub async fn update(
        user: Authenticated<User>,
        Params((journal, plan)): Params<(i64, i64)>,
    ) -> laravel::Result<Redirect> {
        if user.role != "super_admin" {
            return Err(laravel::abort(403));
        }
        administration::for_journal(&user, journal).await?;
        let assigned = db::table("subscription_types")
            .filter(col("id").eq(plan) & col("journal_id").is_null())
            .update(values! { journal_id: journal, updated_at: laravel::now().timestamp() })
            .await?;
        (assigned == 1).then_some(()).or_abort(404)?;
        Ok(Redirect::to(format!("/admin/journals/{journal}/subscriptions")))
    }
}
