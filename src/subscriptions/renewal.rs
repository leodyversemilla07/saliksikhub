use laravel::db::{self, col, values};
use laravel::mail::{self, Message};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::{Timestamp, civil::Date};

use super::online_terms;
use crate::http::handlers::notifications;

const KIND: &str = "subscription_renewal_reminder";
const TITLE: &str = "Journal subscription renewal reminder";

#[derive(db::FromRow)]
struct Recipient {
    journal_id: i64,
    user_id: i64,
    date_end: Date,
    journal_name: String,
    email: String,
    email_notification_enabled: bool,
}

#[derive(db::FromRow)]
struct Notice {
    id: i64,
    journal_id: i64,
    user_id: i64,
    date_end: Date,
}

pub async fn send_due() -> laravel::Result<()> {
    let today = laravel::now().date();
    let through = today.checked_add(30.days())?;
    let mut terms = db::table("subscriptions")
        .filter(col("status").eq("active") & col("user_id").is_not_null())
        .filter(col("date_start").le(today) & col("date_end").ge(today) & col("date_end").le(through))
        .filter(col("renewal_reminder_sent_at").is_null())
        .select(["id"])
        .lazy_by_id::<i64>(100, "id");
    while let Some(id) = terms.try_next().await? {
        if let Err(error) = prepare(id, today, through).await {
            tracing::warn!(subscription_id = id, status = %error.status(), "Renewal notice could not be recorded");
        }
    }

    let mut notices = db::table("subscription_renewal_notices")
        .filter(col("email_pending").eq(true))
        .lazy_by_id::<Notice>(100, "id");
    while let Some(notice) = notices.try_next().await? {
        let id = notice.id;
        if let Err(error) = deliver(notice, today, through).await {
            tracing::warn!(notice_id = id, status = %error.status(), "Renewal email could not be delivered");
        }
    }
    Ok(())
}

async fn prepare(id: i64, today: Date, through: Date) -> laravel::Result<()> {
    db::transaction(async |_| {
        let term = db::table("subscriptions").filter(col("id").eq(id) & col("renewal_reminder_sent_at").is_null());
        if term.clone().lock_for_update().value::<i64>("id").await?.is_none() {
            return Ok(());
        }
        let Some(reader) = recipients(today, through)
            .filter(col("s.id").eq(id))
            .first::<Recipient>()
            .await?
        else {
            return Ok(());
        };
        let terms = online_terms(reader.journal_id, reader.user_id);
        let previously_reminded = terms
            .filter(col("s.date_end").eq(reader.date_end) & col("s.renewal_reminder_sent_at").is_not_null())
            .exists()
            .await?;
        if previously_reminded || renewed(&reader).await? {
            return Ok(());
        }

        let now = laravel::now().timestamp();
        let inserted = db::table("subscription_renewal_notices")
            .insert_or_ignore(values! {
                journal_id: reader.journal_id, user_id: reader.user_id, date_end: reader.date_end,
                email_pending: reader.email_notification_enabled, created_at: now, updated_at: now,
            })
            .await?;
        if inserted == 1 {
            notifications::to_user(
                reader.user_id,
                reader.journal_id,
                KIND,
                TITLE,
                &message(&reader).await?,
                &plans_path(reader.journal_id),
            )
            .await?;
        }
        term.update(values! { renewal_reminder_sent_at: now }).await?;
        Ok(())
    })
    .await
}

async fn deliver(notice: Notice, today: Date, through: Date) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let lease = Timestamp::from_second(now.as_second() + 900)?;
    let entry =
        db::table("subscription_renewal_notices").filter(col("id").eq(notice.id) & col("email_pending").eq(true));
    let claimed = entry
        .clone()
        .filter(col("email_lease_until").is_null() | col("email_lease_until").le(now))
        .update(values! { email_lease_until: lease, updated_at: now })
        .await?;
    if claimed == 0 {
        return Ok(());
    }

    let reader = recipients(today, through)
        .filter(col("j.id").eq(notice.journal_id) & col("u.id").eq(notice.user_id))
        .filter(col("s.date_end").eq(notice.date_end) & col("u.email_notification_enabled").eq(true))
        .order_by("s.id")
        .first::<Recipient>()
        .await?;
    let delivered = if let Some(reader) = reader
        && !renewed(&reader).await?
    {
        let origin = laravel::config().app.url.trim_end_matches('/').to_owned();
        let text = format!(
            "{}\n\nView subscriptions: {origin}{}",
            message(&reader).await?,
            plans_path(reader.journal_id)
        );
        mail::to(reader.email.as_str())
            .send(Message::new().subject(TITLE).text(text))
            .await?;
        Some(laravel::now().timestamp())
    } else {
        None
    };

    entry
        .filter(col("email_lease_until").eq(lease))
        .update(values! {
            email_pending: false, email_lease_until: None::<Timestamp>, emailed_at: delivered,
            updated_at: laravel::now().timestamp(),
        })
        .await?;
    Ok(())
}

fn recipients(today: Date, through: Date) -> db::Builder {
    super::individual_online()
        .join("journals as j", col("j.id").eq(col("t.journal_id")))
        .join("users as u", col("u.id").eq(col("s.user_id")))
        .filter(col("j.is_active").eq(true) & col("u.email_verified_at").is_not_null())
        .filter(col("s.date_start").le(today) & col("s.date_end").ge(today) & col("s.date_end").le(through))
        .select([
            "j.id as journal_id",
            "j.name as journal_name",
            "u.id as user_id",
            "u.email",
            "u.email_notification_enabled",
            "s.date_end",
        ])
}

async fn renewed(reader: &Recipient) -> laravel::Result<bool> {
    online_terms(reader.journal_id, reader.user_id)
        .filter(col("s.date_start").le(reader.date_end.tomorrow()?) & col("s.date_end").gt(reader.date_end))
        .exists()
        .await
}

async fn message(reader: &Recipient) -> laravel::Result<String> {
    let action = if crate::payments::subscriptions::is_available(reader.journal_id).await? {
        "View the journal’s plans to renew."
    } else {
        "Contact the journal to renew."
    };
    Ok(format!(
        "Your access to {} ends on {} (UTC). {action}",
        reader.journal_name, reader.date_end
    ))
}

fn plans_path(journal: i64) -> String {
    format!("/journals/{journal}/subscriptions")
}
