use app::{http::handlers::reviews::reminders::send_due, models::User};
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

#[laravel::test]
async fn review_reminders_follow_due_dates_and_stop_when_assignments_are_ineligible(
    app: Application,
) -> laravel::Result<()> {
    let now: Timestamp = "2026-12-14T12:00:00Z".parse()?;
    let overdue: Timestamp = "2026-12-13T23:59:59Z".parse()?;
    let future: Timestamp = "2026-12-15T23:59:59Z".parse()?;
    app.travel_to(now);

    let institution = db::table("institutions")
        .insert_get_id(
            values! { name: "Research University", slug: "research-university" },
            "id",
        )
        .await?;
    let journal = db::table("journals")
        .insert_get_id(
            values! { institution_id: institution, name: "Journal", slug: "journal" },
            "id",
        )
        .await?;
    let author = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let inactive = User::factory().create().await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: journal, user_id: reviewer.id, role: "reviewer", is_active: true },
            values! { journal_id: journal, user_id: inactive.id, role: "reviewer", is_active: false },
        ])
        .await?;

    let cases = [
        ("invited", &reviewer, None, Some(overdue), Some(overdue)),
        ("accepted", &reviewer, None, Some(overdue), Some(overdue)),
        ("in_progress", &reviewer, None, Some(overdue), Some(future)),
        ("invited", &reviewer, None, None, Some(overdue)),
        ("completed", &reviewer, None, Some(overdue), Some(overdue)),
        ("invited", &reviewer, Some(now), Some(overdue), Some(overdue)),
        ("accepted", &inactive, None, Some(overdue), Some(overdue)),
    ];
    let mut ids = Vec::new();
    for (status, recipient, closed_at, response_due_date, due_date) in cases {
        let manuscript = db::table("manuscripts")
            .insert_get_id(
                values! {
                    journal_id: journal, user_id: author.id, title: "Private study", abstract: "Abstract",
                    authors: "Author", keywords: "subject", status: "in_review",
                },
                "id",
            )
            .await?;
        db::table("review_rounds")
            .insert(values! { manuscript_id: manuscript, number: 1, closed_at: closed_at })
            .await?;
        let review = db::table("reviews")
            .insert_get_id(
                values! {
                    manuscript_id: manuscript, reviewer_id: recipient.id, review_round: 1, status: status,
                    response_due_date: response_due_date, due_date: due_date,
                },
                "id",
            )
            .await?;
        ids.push(review);
    }

    send_due().await?;
    app.assert_database_count("notifications", 0).await;

    db::table("journals")
        .filter(col("id").eq(journal))
        .update(values! { review_reminders: true })
        .await?;
    send_due().await?;
    send_due().await?;
    app.assert_database_count("notifications", 2).await;
    for (kind, id) in [("review_response_reminder", ids[0]), ("review_report_reminder", ids[1])] {
        app.assert_database_has("notifications", json!({ "notifiable_id": reviewer.id, "type": kind }))
            .await;
        assert!(
            db::table("notifications")
                .filter(col("type").eq(kind) & col("data->action_url").eq(format!("/reviewer/reviews/{id}")))
                .exists()
                .await?
        );
    }
    app.get("/api/notifications")
        .acting_as(&author)
        .await
        .assert_json(json!({ "unreadCount": 0, "notifications": [] }));

    db::table("reviews")
        .filter(col("id").eq(ids[1]))
        .update(values! { due_date: future })
        .await?;
    send_due().await?;
    app.assert_database_count("notifications", 2).await;
    db::table("reviews")
        .filter(col("id").eq(ids[2]))
        .update(values! { status: "cancelled" })
        .await?;
    app.travel_to("2026-12-16T01:00:00Z".parse::<Timestamp>()?);
    send_due().await?;
    app.assert_database_count("notifications", 3).await;
    Ok(())
}
