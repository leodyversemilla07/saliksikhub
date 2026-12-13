use app::{models::User, subscriptions::renewal::send_due};
use laravel::db::{self, col, values};
use laravel::mail::{self, Message};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

#[laravel::test]
async fn renewal_reminders_are_private_and_respect_terms_and_email_preferences(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to("2026-12-13T12:00:00Z".parse::<Timestamp>()?);
    let email = mail::fake();
    let journal = journal().await?;
    let plan = plan(journal, true).await?;
    let reader = User::factory().create().await?;
    let opted_out = User::factory()
        .state(|user, _| user.email_notification_enabled(false))
        .create()
        .await?;
    let renewed = User::factory().create().await?;
    let outside_window = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let imported = User::factory().create().await?;

    let end = "2027-01-12";
    let term = grant(plan, &reader, "2026-12-01", end).await?;
    grant(plan, &reader, "2026-12-01", end).await?;
    grant(plan, &opted_out, "2026-12-01", end).await?;
    grant(plan, &renewed, "2026-12-01", end).await?;
    grant(plan, &renewed, "2027-01-13", "2027-02-12").await?;
    grant(plan, &outside_window, "2026-12-01", "2027-01-13").await?;
    grant(plan, &unverified, "2026-12-01", end).await?;
    let imported_term = grant(plan, &imported, "2026-12-01", end).await?;
    db::table("subscriptions")
        .filter(col("id").eq(imported_term))
        .update(values! { renewal_reminder_sent_at: "2026-12-11T09:00:00+00:00" })
        .await?;

    send_due().await?;
    send_due().await?;

    email.assert_sent_times::<Message>(1);
    email.assert_sent_where::<Message>(|message| {
        message.has_to(&reader.email)
            && message.subject() == "Journal subscription renewal reminder"
            && message
                .text()
                .is_some_and(|text| text.contains(end) && text.contains(&format!("/journals/{journal}/subscriptions")))
    });
    app.assert_database_count("notifications", 2).await;
    app.assert_database_count("subscription_renewal_notices", 2).await;
    app.assert_database_has(
        "notifications",
        json!({
            "notifiable_id": opted_out.id, "type": "subscription_renewal_reminder",
        }),
    )
    .await;
    for without_notice in [&renewed, &outside_window, &unverified, &imported] {
        app.assert_database_missing("notifications", json!({ "notifiable_id": without_notice.id }))
            .await;
    }

    let path = format!("/journals/{journal}/subscriptions");
    let notification = app.get("/notifications").acting_as(&reader).await;
    notification
        .assert_inertia()
        .equals("notifications.0.actionUrl", &path)
        .equals("notifications.0.actionLabel", "View subscriptions");
    let notification_id: String = db::table("notifications")
        .filter(col("notifiable_id").eq(reader.id))
        .value("id")
        .await?
        .unwrap();
    let open = format!("/notifications/{notification_id}/open");
    app.post(&open).acting_as(&opted_out).await.assert_status(404);
    app.post(&open).acting_as(&reader).await.assert_redirect_to(&path);

    let admin = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    let edit = format!("/admin/journals/{journal}/subscriptions/{term}");
    let query = db::table("subscriptions").filter(col("id").eq(term));
    let before: Timestamp = query.clone().value("renewal_reminder_sent_at").await?.unwrap();
    app.put(&edit)
        .acting_as(&admin)
        .form([("date_end", end), ("status", "active")])
        .await
        .assert_redirect();
    assert_eq!(
        query.clone().value::<Timestamp>("renewal_reminder_sent_at").await?,
        Some(before)
    );
    app.put(&edit)
        .acting_as(&admin)
        .form([("date_end", "2027-01-11"), ("status", "active")])
        .await
        .assert_redirect();
    assert_eq!(query.value::<Timestamp>("renewal_reminder_sent_at").await?, None);
    Ok(())
}

#[laravel::test]
async fn abandoned_email_leases_retry_and_refunded_subscriptions_are_skipped(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-13T14:00:00Z".parse::<Timestamp>()?);
    let email = mail::fake();
    let journal = journal().await?;
    let plan = plan(journal, true).await?;
    let reader = User::factory().create().await?;
    let refunded = User::factory().create().await?;
    let ends = "2026-12-20";
    let term = grant(plan, &reader, "2026-12-01", ends).await?;
    let refunded_term = grant(plan, &refunded, "2026-12-01", ends).await?;
    let payment = db::table("payments")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: refunded.id, status: "refunded", payment_type: "subscription_fee",
                amount_minor: 1000_i64, currency: "USD", paypal_order_id: "ORDERREFUNDED",
                payment_gateway: "paypal",
            },
            "id",
        )
        .await?;
    db::table("subscriptions")
        .filter(col("id").eq(refunded_term))
        .update(values! { payment_id: payment })
        .await?;

    db::table("subscriptions")
        .filter(col("id").eq(term))
        .update(values! { renewal_reminder_sent_at: laravel::now().timestamp() })
        .await?;
    db::table("subscription_renewal_notices")
        .insert(values! {
            journal_id: journal, user_id: reader.id, date_end: ends, email_pending: true,
            email_lease_until: "2026-12-13T14:10:00Z".parse::<Timestamp>()?,
        })
        .await?;

    send_due().await?;
    email.assert_sent_times::<Message>(0);
    app.travel_to("2026-12-13T15:00:00Z".parse::<Timestamp>()?);
    send_due().await?;
    send_due().await?;
    email.assert_sent_times::<Message>(1);
    app.assert_database_has(
        "subscription_renewal_notices",
        json!({ "user_id": reader.id, "email_pending": false }),
    )
    .await;
    app.assert_database_missing("subscription_renewal_notices", json!({ "user_id": refunded.id }))
        .await;
    app.assert_database_count("notifications", 0).await;
    Ok(())
}

async fn journal() -> laravel::Result<i64> {
    let institution = db::table("institutions")
        .insert_get_id(
            values! {
                name: "Research Institute", slug: "research-institute",
            },
            "id",
        )
        .await?;
    db::table("journals")
        .insert_get_id(
            values! {
                institution_id: institution, name: "Journal of Research", slug: "journal-of-research",
            },
            "id",
        )
        .await
}

async fn plan(journal: i64, online: bool) -> laravel::Result<i64> {
    db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: journal, name: "Reader term", subscription_type: "individual", cost_minor: 1000_i64,
                currency: "USD", duration_months: 1_i64, format_online: online,
            },
            "id",
        )
        .await
}

async fn grant(plan: i64, reader: &User, start: &str, end: &str) -> laravel::Result<i64> {
    db::table("subscriptions")
        .insert_get_id(
            values! {
                subscription_type_id: plan, user_id: reader.id, date_start: start, date_end: end, status: "active",
            },
            "id",
        )
        .await
}
