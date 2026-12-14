use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{PENDING, editorial, eligible_reviewers, future_due_date, invite, notifications, rounds};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Fields {
    #[validate(one_of("remind", "deadlines", "cancel", "replace"))]
    action: String,
    response_due_date: Option<Date>,
    due_date: Option<Date>,
    replacement_id: Option<i64>,
}

#[derive(db::FromRow)]
struct Assignment {
    reviewer_id: i64,
    review_round: i32,
    status: String,
    due_date: Option<Timestamp>,
    response_due_date: Option<Timestamp>,
    requested_due_date: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct Event {
    id: i64,
    review_id: i64,
    detail: String,
    actor: Option<String>,
    created_at: Option<Timestamp>,
}

pub async fn store(
    user: Authenticated<User>,
    Params((manuscript, id)): Params<(i64, i64)>,
    form: ValidRequest<Fields>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction_with_attempts(3, async |_| {
        let submission = rounds::lock_submission(journal.id, manuscript).await?;
        let target = db::table("reviews").filter(col("id").eq(id) & col("manuscript_id").eq(manuscript) & col("deleted_at").is_null());
        let review: Assignment = target.clone().lock_for_update().first().await?.or_abort(404)?;
        if !super::ASSIGNABLE.contains(&submission.status.as_str())
            || rounds::active_number(manuscript).await? != Some(review.review_round)
            || !PENDING.contains(&review.status.as_str())
        {
            return Err(laravel::abort(409));
        }

        let now = laravel::now().timestamp();
        let (kind, title, detail) = match form.action.as_str() {
            "remind" => {
                let since = Timestamp::from_second(now.as_second() - 3600)?;
                if db::table("review_activity").filter(col("review_id").eq(id)
                    & col("action").eq("remind") & col("created_at").ge(since)).exists().await? {
                    return Ok(());
                }
                if !eligible_reviewers(journal.id, manuscript).filter(col("u.id").eq(review.reviewer_id)).exists().await? {
                    laravel::validation::invalid!(action => "This reviewer is no longer eligible for reminders.");
                }
                let task = if review.status == "invited" { "respond to your review invitation" } else { "submit your peer review report" };
                ("review_manual_reminder", "Peer review reminder", format!("Please {task}."))
            }
            "deadlines" | "replace" => {
                let due = future_due_date(form.due_date.ok_or_else(|| {
                    let mut errors = laravel::validation::InvalidInput::new();
                    errors.add("due_date", "Choose a report due date.");
                    errors
                })?, "due_date")?;
                let response = if form.action == "replace" || review.status == "invited" {
                    form.response_due_date.map(|date| future_due_date(date, "response_due_date")).transpose()?
                } else {
                    review.response_due_date
                };
                if response.is_some_and(|date| date > due) {
                    laravel::validation::invalid!(response_due_date => "The response deadline must precede or match the report deadline.");
                }
                if form.action == "replace" {
                    let mut eligible = eligible_reviewers(journal.id, manuscript)
                        .filter(form.replacement_id.map(|reviewer| col("u.id").eq(reviewer)));
                    eligible = eligible.filter(col("u.id").ne(review.reviewer_id));
                    let Some(replacement) = form.replacement_id else {
                        laravel::validation::invalid!(replacement_id => "Choose a replacement reviewer.");
                    };
                    let name: Option<String> = eligible.value("u.name").await?;
                    let Some(name) = name else {
                        laravel::validation::invalid!(replacement_id => "Choose an eligible reviewer from this journal.");
                    };
                    if !invite(journal.id, manuscript, review.review_round, replacement, response, due).await? {
                        laravel::validation::invalid!(replacement_id => "This reviewer already has an assignment in the round.");
                    }
                    target.update(values! { status: "cancelled", updated_at: now }).await?;
                    ("review_cancelled", "Peer review assignment replaced", format!("The assignment was transferred to {name}."))
                } else {
                    if review.due_date == Some(due) && response == review.response_due_date && review.requested_due_date.is_none() {
                        return Ok(());
                    }
                    target.update(values! {
                        due_date: due, response_due_date: response, requested_due_date: None::<Timestamp>,
                        extension_requested: false, extension_reason: None::<String>, updated_at: now,
                    }).await?;
                    let date = form.due_date.or_abort(422)?;
                    ("review_deadline_changed", "Peer review deadlines updated", format!("The report is due {date} (UTC)."))
                }
            }
            "cancel" => {
                target.update(values! { status: "cancelled", updated_at: now }).await?;
                ("review_cancelled", "Peer review assignment cancelled", String::from("The editor cancelled this assignment."))
            }
            _ => return Err(laravel::abort(422)),
        };
        db::table("review_activity").insert(values! {
            review_id: id, actor_id: user.id, action: &form.action, detail: &detail, created_at: now, updated_at: now,
        }).await?;
        let message = if form.action == "replace" { "This assignment has been cancelled." } else { &detail };
        notifications::to_user(review.reviewer_id, journal.id, kind, title, message, &format!("/reviewer/reviews/{id}")).await?;
        Ok(())
    }).await?;
    Ok(Redirect::to(format!("/editor/manuscripts/{manuscript}/reviews")))
}

pub(super) async fn history(manuscript: i64) -> laravel::Result<Vec<Event>> {
    db::table("review_activity as a")
        .join("reviews as r", col("r.id").eq(col("a.review_id")))
        .left_join("users as u", col("u.id").eq(col("a.actor_id")))
        .filter(col("r.manuscript_id").eq(manuscript))
        .select(["a.id", "a.review_id", "a.detail", "a.created_at"])
        .add_select([col("u.name").alias("actor")])
        .order_by(col("a.id").desc())
        .limit(200)
        .get()
        .await
}
