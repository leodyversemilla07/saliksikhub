use std::net::IpAddr;

use laravel::db::{self, col};
use laravel::prelude::*;

use crate::models::User;

pub(crate) async fn can_read(journal: i64, request: &Request) -> laravel::Result<bool> {
    let today = laravel::now().date();
    let active = db::table("subscriptions as s")
        .join("subscription_types as t", col("t.id").eq(col("s.subscription_type_id")))
        .filter(col("t.journal_id").eq(journal) & col("t.format_online").eq(true))
        .filter(col("s.status").eq("active") & col("s.date_start").le(today) & col("s.date_end").ge(today));
    let reader: Option<User> = request.user().await?;
    if let Some(reader) = reader.filter(|reader| reader.email_verified_at.is_some())
        && active
            .clone()
            .filter(col("t.subscription_type").eq("individual") & col("s.user_id").eq(reader.id))
            .exists()
            .await?
    {
        return Ok(true);
    }

    let ip = request.ip().to_canonical();
    if ip.is_unspecified() || ip.is_loopback() {
        return Ok(false);
    }
    let ranges = active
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
