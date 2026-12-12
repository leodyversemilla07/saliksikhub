use std::sync::LazyLock;

use hmac::{Hmac, KeyInit, Mac};
use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use regex::{RegexSet, RegexSetBuilder};
use sha2::{Digest, Sha256};

const DOUBLE_CLICK_SECONDS: i64 = 30;
static CRAWLERS: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSetBuilder::new(
        include_str!("../resources/counter/counter_bots.txt")
            .lines()
            .filter(|rule| !rule.is_empty()),
    )
    .case_insensitive(true)
    .build()
    .expect("the bundled COUNTER crawler expressions are valid")
});

pub(crate) fn crawler(user_agent: Option<&str>) -> bool {
    user_agent.is_none_or(|agent| CRAWLERS.is_match(agent))
}

#[derive(db::FromRow)]
struct Publication {
    journal_id: i64,
    institution_id: i64,
    access_status: Option<String>,
    embargo_date: Option<Date>,
}

impl Publication {
    fn access_type(&self, date: Date) -> &'static str {
        match self.access_status.as_deref() {
            Some("open") => "Open",
            Some("embargo") if self.embargo_date.is_some_and(|until| until <= date) => "Open",
            None => "Free_To_Read",
            _ => "Controlled",
        }
    }
}

#[derive(db::FromRow)]
struct Activity {
    last_view: Option<Timestamp>,
    last_request: Option<Timestamp>,
}

pub(crate) fn month(date: Date) -> Date {
    Date::new(date.year(), date.month(), 1).expect("the first day of a valid month exists")
}

pub(crate) fn key_hash(key: &str) -> String {
    hex::encode(Sha256::digest(key.as_bytes()))
}

pub(crate) fn customer_id(institution: i64) -> String {
    format!("institution-{institution}")
}

pub(crate) fn valid_requestor(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

pub(crate) fn reader_key(session: &str, app_key: &[u8]) -> [u8; 32] {
    let mut digest = <Hmac<Sha256> as KeyInit>::new_from_slice(app_key).expect("HMAC accepts any key length");
    digest.update(b"saliksikhub:counter:session:v1:");
    digest.update(session.as_bytes());
    digest.finalize().into_bytes().into()
}

pub(crate) async fn record(manuscript: i64, download: bool, reader: &[u8; 32]) -> laravel::Result<()> {
    let now = laravel::now();
    db::transaction(async |_| {
        let publication: Option<Publication> = db::table("manuscripts")
            .join("journals", col("journals.id").eq(col("manuscripts.journal_id")))
            .left_join("publications", col("publications.id").eq(col("manuscripts.current_publication_id")))
            .filter(col("manuscripts.id").eq(manuscript))
            .select(["manuscripts.journal_id", "journals.institution_id", "publications.access_status", "publications.embargo_date"])
            .first().await?;
        let Some(publication) = publication else { return Ok(()) };
        let mut digest = <Hmac<Sha256> as KeyInit>::new_from_slice(reader).expect("HMAC accepts any key length");
        digest.update(format!("{}:{}:{}:{manuscript}", now.date(), publication.institution_id, publication.journal_id).as_bytes());
        let fingerprint = hex::encode(digest.finalize().into_bytes());
        db::table("counter_session_usage").insert_or_ignore(values! { date: now.date(), fingerprint: &fingerprint }).await?;
        let activity_row = db::table("counter_session_usage").filter(col("fingerprint").eq(&fingerprint));
        let activity: Activity = activity_row.clone().lock_for_update().first().await?.or_abort(500)?;
        let last = if download { activity.last_request } else { activity.last_view };
        let timestamp = now.timestamp();
        if last.is_none_or(|prior| timestamp > prior) {
            if download {
                activity_row.update(values! { last_request: timestamp }).await?;
            } else {
                activity_row.update(values! { last_view: timestamp }).await?;
            }
        }
        if last.is_some_and(|prior| timestamp.as_second() - prior.as_second() < DOUBLE_CLICK_SECONDS) {
            return Ok(());
        }
        let unique_investigation = i64::from(activity.last_view.is_none() && activity.last_request.is_none());
        let unique_request = i64::from(download && activity.last_request.is_none());
        db::table("counter_reporting_start").insert_or_ignore(values! { id: 1_i64, date: now.date() }).await?;
        db::table("counter_daily_usage").upsert(values! {
            manuscript_id: manuscript, journal_id: publication.journal_id, institution_id: publication.institution_id,
            date: now.date(), access_type: publication.access_type(now.date()),
            total_investigations: 1_i64, unique_investigations: unique_investigation,
            total_requests: i64::from(download), unique_requests: unique_request,
        }, ["manuscript_id", "journal_id", "institution_id", "date", "access_type"], values! {
            total_investigations: db::raw!("counter_daily_usage.total_investigations + excluded.total_investigations"),
            unique_investigations: db::raw!("counter_daily_usage.unique_investigations + excluded.unique_investigations"),
            total_requests: db::raw!("counter_daily_usage.total_requests + excluded.total_requests"),
            unique_requests: db::raw!("counter_daily_usage.unique_requests + excluded.unique_requests"),
        }).await?;
        Ok(())
    }).await
}

pub(crate) async fn prune_session_usage() -> laravel::Result<()> {
    db::table("counter_session_usage")
        .filter(col("date").lt(laravel::now().date()))
        .delete()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[laravel::test(app = crate::testing::create)]
    async fn pruning_keeps_only_active_day_fingerprints(app: Application) -> laravel::Result<()> {
        app.travel_to("2026-12-13T01:00:00Z".parse::<Timestamp>()?);
        db::table("counter_session_usage")
            .insert([
                values! { fingerprint: "previous-day", date: "2026-12-12" },
                values! { fingerprint: "current-day", date: "2026-12-13" },
            ])
            .await?;
        prune_session_usage().await?;
        let remaining: Vec<(String,)> = db::table("counter_session_usage").select(["fingerprint"]).get().await?;
        assert_eq!(remaining, vec![(String::from("current-day"),)]);
        Ok(())
    }
}
