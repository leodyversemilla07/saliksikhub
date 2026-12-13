use std::net::IpAddr;

use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::models::User;

pub mod renewal;
pub use crate::payments::renewals::charge_due;

pub(crate) async fn can_read(journal: i64, request: &Request) -> laravel::Result<bool> {
    let today = laravel::now().date();
    let reader: Option<User> = request.user().await?;
    if let Some(reader) = reader.filter(|reader| reader.email_verified_at.is_some())
        && online_terms(journal, reader.id)
            .filter(col("s.date_start").le(today) & col("s.date_end").ge(today))
            .exists()
            .await?
    {
        return Ok(true);
    }

    let ip = request.ip().to_canonical();
    if ip.is_unspecified() || ip.is_loopback() {
        return Ok(false);
    }
    let ranges = active(journal)
        .filter(col("t.format_online").eq(true) & col("s.date_start").le(today) & col("s.date_end").ge(today))
        .filter(
            col("t.subscription_type").eq("institutional")
                & (col("s.institution_id").is_not_null() | col("s.user_id").is_not_null()),
        )
        .filter(col("s.ip_ranges").is_not_null())
        .pluck::<String>("s.ip_ranges")
        .await?;
    Ok(ranges
        .iter()
        .filter_map(|ranges| serde_json::from_str::<Vec<String>>(ranges).ok())
        .flatten()
        .filter_map(|range| IpRange::parse(&range))
        .any(|range| range.contains(ip)))
}

pub(crate) async fn access_through(journal: i64, reader: u64, today: Date) -> laravel::Result<Option<Date>> {
    online_terms(journal, reader)
        .filter(col("s.date_end").ge(today))
        .order_by(col("s.date_end").desc())
        .value("s.date_end")
        .await
}

pub(crate) fn term_end(start: Date, months: i64) -> laravel::Result<Date> {
    Ok(start.checked_add(months.months())?.yesterday()?)
}

pub(crate) fn online_terms(journal: i64, reader: impl Into<db::Value<'static>>) -> db::Builder {
    individual_online().filter(col("t.journal_id").eq(journal) & col("s.user_id").eq(reader.into()))
}

pub(crate) fn individual_online() -> db::Builder {
    let paid = db::table("subscription_checkouts").filter(col("payment_id").eq(col("s.payment_id")));
    let refunded = db::table("payments")
        .filter(
            col("id").eq(col("s.payment_id"))
                & (col("stripe_session_id").is_not_null()
                    | col("stripe_intent_id").is_not_null()
                    | col("paypal_order_id").is_not_null()),
        )
        .filter(col("status").eq("refunded"));
    active_terms()
        .filter(col("t.subscription_type").eq("individual"))
        .filter(col("t.format_online").eq(true) | db::exists(paid))
        .filter(!db::exists(refunded))
}

fn active(journal: i64) -> db::Builder {
    active_terms().filter(col("t.journal_id").eq(journal))
}

fn active_terms() -> db::Builder {
    db::table("subscriptions as s")
        .join("subscription_types as t", col("t.id").eq(col("s.subscription_type_id")))
        .filter(col("s.status").eq("active"))
}

pub(crate) enum IpRange {
    Single(IpAddr),
    Network(IpAddr, u32),
    Interval(IpAddr, IpAddr),
}

impl IpRange {
    pub(crate) fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if let Some((address, prefix)) = input.split_once('/') {
            let address = address.trim().parse::<IpAddr>().ok()?;
            let prefix = prefix.trim().parse().ok()?;
            let bits = if address.is_ipv4() { 32 } else { 128 };
            return (1..=bits).contains(&prefix).then_some(Self::Network(address, prefix));
        }
        if let Some((start, end)) = input.split_once('-') {
            let start = start.trim().parse::<IpAddr>().ok()?.to_canonical();
            let end = end.trim().parse::<IpAddr>().ok()?.to_canonical();
            return (start.is_ipv4() == end.is_ipv4() && start <= end).then_some(Self::Interval(start, end));
        }
        Some(Self::Single(input.parse::<IpAddr>().ok()?.to_canonical()))
    }

    fn contains(self, client: IpAddr) -> bool {
        match self {
            Self::Single(address) => client == address,
            Self::Network(address, prefix) => match (address, client) {
                (IpAddr::V4(address), IpAddr::V4(client)) => {
                    u32::from(address) >> (32 - prefix) == u32::from(client) >> (32 - prefix)
                }
                (IpAddr::V6(address), IpAddr::V6(client)) => {
                    u128::from(address) >> (128 - prefix) == u128::from(client) >> (128 - prefix)
                }
                _ => false,
            },
            Self::Interval(start, end) => client.is_ipv4() == start.is_ipv4() && (start..=end).contains(&client),
        }
    }
}
