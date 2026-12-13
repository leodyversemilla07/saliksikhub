use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;

use super::{administration, subscription_plans};
use crate::{
    models::User,
    subscriptions::{IpRange, term_end},
};

#[derive(db::FromRow, Serialize)]
struct Grant {
    id: i64,
    plan: String,
    kind: String,
    holder: Option<String>,
    institution: Option<String>,
    date_start: Date,
    date_end: Date,
    status: String,
    payment_refunded: bool,
    ip_ranges: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct Institution {
    id: i64,
    name: String,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewSubscription {
    plan_id: i64,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
    institution_id: Option<i64>,
    date_start: Date,
    date_end: Option<Date>,
    #[validate(max_length(8000))]
    networks: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditSubscription {
    date_end: Date,
    #[validate(one_of("active", "pending", "expired", "cancelled", "suspended"))]
    status: String,
    #[validate(max_length(8000))]
    networks: Option<String>,
}

pub async fn index(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    let plans: Vec<subscription_plans::Plan> = subscription_plans::plans(journal.id)
        .order_by("sequence")
        .order_by("id")
        .get()
        .await?;
    let institutions: Vec<Institution> = db::table("institutions")
        .select(["id", "name"])
        .order_by("name")
        .order_by("id")
        .get()
        .await?;
    let unscoped: Vec<subscription_plans::Plan> = if user.role == "super_admin" {
        db::table("subscription_types")
            .filter(col("journal_id").is_null())
            .order_by("name")
            .order_by("id")
            .get()
            .await?
    } else {
        Vec::new()
    };
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let query = grants(journal.id);
    let total = query.clone().count().await?;
    let subscriptions: Vec<Grant> = query
        .left_join("users as u", col("u.id").eq(col("s.user_id")))
        .left_join("institutions as i", col("i.id").eq(col("s.institution_id")))
        .left_join("payments as p", col("p.id").eq(col("s.payment_id")))
        .select([
            "s.id",
            "s.status",
            "s.date_start",
            "s.date_end",
            "s.ip_ranges",
            "t.name as plan",
            "t.subscription_type as kind",
            "u.email as holder",
            "i.name as institution",
        ])
        .add_select([db::raw!(
            "CASE WHEN p.status = 'refunded' AND (p.stripe_session_id IS NOT NULL OR p.stripe_intent_id IS NOT NULL OR p.paypal_order_id IS NOT NULL) THEN TRUE ELSE FALSE END"
        )
        .alias("payment_refunded")])
        .order_by(col("s.id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    Ok(inertia::render(
        "AdminSubscriptions",
        props! {
            journal => journal, plans => plans, unscoped => unscoped, institutions => institutions, subscriptions => subscriptions,
            page => page, lastPage => total.div_ceil(20).max(1), today => laravel::now().date(),
        },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<NewSubscription>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    db::transaction(async |_| {
        let plan = subscription_plans::plans(journal)
            .filter(col("id").eq(form.plan_id))
            .lock_for_update()
            .first::<subscription_plans::Plan>()
            .await?
            .or_abort(404)?;
        if !plan.is_active {
            laravel::validation::invalid!(plan_id => "This plan is closed to new subscriptions.");
        }
        let (account, institution) = if plan.subscription_type == "institutional" {
            let exists = match form.institution_id {
                Some(id) => db::table("institutions").filter(col("id").eq(id)).exists().await?,
                None => false,
            };
            if !exists {
                laravel::validation::invalid!(institution_id => "Select a subscriber institution.");
            }
            (None, form.institution_id)
        } else {
            let account: Option<i64> = match &form.email {
                Some(email) => db::table("users").filter(col("email").eq(email)).value("id").await?,
                None => None,
            };
            if account.is_none() {
                laravel::validation::invalid!(email => "Enter the email address of an existing account.");
            }
            (account, None)
        };
        let end = match form.date_end {
            Some(end) => end,
            None => term_end(form.date_start, plan.duration_months)?,
        };
        check_dates(form.date_start, end, "active")?;
        let networks = ip_ranges(&plan.subscription_type, form.networks.as_deref())?;
        let now = laravel::now().timestamp();
        db::table("subscriptions")
            .insert(values! {
                subscription_type_id: form.plan_id, user_id: account, institution_id: institution,
                date_start: form.date_start, date_end: end, status: "active", ip_ranges: networks,
                created_at: now, updated_at: now,
            })
            .await?;
        Ok(())
    })
    .await?;
    Ok(Redirect::to(format!("/admin/journals/{journal}/subscriptions")))
}

pub async fn update(
    user: Authenticated<User>,
    Params((journal, id)): Params<(i64, i64)>,
    Valid(form): Valid<EditSubscription>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let (start, kind): (Date, String) = grants(journal)
        .filter(col("s.id").eq(id))
        .select(["s.date_start", "t.subscription_type"])
        .first()
        .await?
        .or_abort(404)?;
    check_dates(start, form.date_end, &form.status)?;
    let networks = ip_ranges(&kind, form.networks.as_deref())?;
    let end = form.date_end;
    db::table("subscriptions")
        .filter(col("id").eq(id))
        .update(values! {
        date_end: end, status: &form.status, ip_ranges: networks, updated_at: laravel::now().timestamp(),
        renewal_reminder_sent_at: db::raw!("CASE WHEN date_end = {end} THEN renewal_reminder_sent_at ELSE NULL END"),
        })
        .await?;
    Ok(Redirect::to(format!("/admin/journals/{journal}/subscriptions")))
}

fn grants(journal: i64) -> db::Builder {
    db::table("subscriptions as s")
        .join("subscription_types as t", col("t.id").eq(col("s.subscription_type_id")))
        .filter(col("t.journal_id").eq(journal))
}

fn check_dates(start: Date, end: Date, status: &str) -> laravel::Result<()> {
    if end < start {
        laravel::validation::invalid!(date_end => "The end date must be on or after the start date.");
    }
    if end < laravel::now().date() && status == "active" {
        laravel::validation::invalid!(date_end => "An active subscription cannot end in the past.");
    }
    Ok(())
}

fn ip_ranges(kind: &str, input: Option<&str>) -> laravel::Result<Option<String>> {
    if kind != "institutional" {
        return Ok(None);
    }
    let networks: Vec<_> = input
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if networks.len() > 100 || networks.iter().any(|network| IpRange::parse(network).is_none()) {
        laravel::validation::invalid!(networks => "Enter up to 100 valid IP addresses, CIDR blocks, or address ranges, one per line.");
    }
    Ok(Some(serde_json::to_string(&networks)?))
}
