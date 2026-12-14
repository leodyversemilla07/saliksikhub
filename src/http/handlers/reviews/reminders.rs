use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use super::{ACTIVE, notifications};

struct Reminder {
    statuses: &'static [&'static str],
    deadline: &'static str,
    reminded_for: &'static str,
    kind: &'static str,
    title: &'static str,
    message: &'static str,
}

const REMINDERS: [Reminder; 2] = [
    Reminder {
        statuses: &["invited"],
        deadline: "response_due_date",
        reminded_for: "response_reminded_for",
        kind: "review_response_reminder",
        title: "Review invitation overdue",
        message: "A journal is waiting for your response to a peer review invitation.",
    },
    Reminder {
        statuses: &ACTIVE,
        deadline: "due_date",
        reminded_for: "report_reminded_for",
        kind: "review_report_reminder",
        title: "Review report overdue",
        message: "Your peer review report is past its deadline.",
    },
];

pub async fn send_due() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    for reminder in &REMINDERS {
        let mut reviews = reminder.due(now).select(["id"]).lazy_by_id::<i64>(100, "id");
        while let Some(id) = reviews.try_next().await? {
            if let Err(error) = reminder.notify(id, now).await {
                tracing::warn!(review_id = id, status = %error.status(), "Review reminder could not be recorded");
            }
        }
    }
    Ok(())
}

impl Reminder {
    fn due(&self, now: Timestamp) -> db::Builder {
        let membership = db::table("journal_user as ju")
            .filter(col("ju.journal_id").eq(col("m.journal_id")) & col("ju.user_id").eq(col("reviews.reviewer_id")))
            .filter(col("ju.role").eq("reviewer") & col("ju.is_active").eq(true));
        let eligible = db::table("manuscripts as m")
            .join("journals as j", col("j.id").eq(col("m.journal_id")))
            .join("review_rounds as rr", col("rr.manuscript_id").eq(col("m.id")))
            .join("users as u", col("u.id").eq(col("reviews.reviewer_id")))
            .filter(col("m.id").eq(col("reviews.manuscript_id")) & col("rr.number").eq(col("reviews.review_round")))
            .filter(col("j.is_active").eq(true) & col("j.review_reminders").eq(true) & col("rr.closed_at").is_null())
            .filter(
                col("u.email_verified_at").is_not_null() & col("u.notifications").eq(true) & db::exists(membership),
            );

        db::table("reviews")
            .filter(col("status").is_in(self.statuses) & col("deleted_at").is_null())
            .filter(col(self.deadline).le(now))
            .filter(col(self.reminded_for).is_null() | col(self.reminded_for).ne(col(self.deadline)))
            .filter(db::exists(eligible))
    }

    async fn notify(&self, id: i64, now: Timestamp) -> laravel::Result<()> {
        db::transaction_with_attempts(3, async |_| {
            let review = db::table("reviews").filter(col("id").eq(id));
            if review.clone().lock_for_update().value::<i64>("id").await?.is_none() {
                return Ok(());
            }
            let Some((reviewer, manuscript, due)) = self
                .due(now)
                .filter(col("id").eq(id))
                .select(["reviewer_id", "manuscript_id", self.deadline])
                .first::<(i64, i64, Timestamp)>()
                .await?
            else {
                return Ok(());
            };
            let journal = db::table("manuscripts")
                .filter(col("id").eq(manuscript))
                .value("journal_id")
                .await?
                .or_abort(404)?;
            notifications::to_user(
                reviewer,
                journal,
                self.kind,
                self.title,
                self.message,
                &format!("/reviewer/reviews/{id}"),
            )
            .await?;
            review.update(db::Values::new().set(self.reminded_for, due)).await?;
            Ok(())
        })
        .await
    }
}
