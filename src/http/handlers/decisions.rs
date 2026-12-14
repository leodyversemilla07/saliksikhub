use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::Serialize;

use super::{editorial, notifications, reviews::rounds};
use crate::models::User;

const DECIDABLE: [&str; 8] = [
    "submitted",
    "under_screening",
    "under_review",
    "awaiting_reviewer_selection",
    "awaiting_reviewer_assignment",
    "in_review",
    "revision_submitted",
    "conditionally_accepted",
];

#[derive(db::FromRow, Serialize)]
pub(super) struct Decision {
    id: i64,
    decision_type: String,
    comments_to_author: Option<String>,
    decision_date: Option<Timestamp>,
    revision_deadline: Option<Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditorialDecision {
    #[validate(required, one_of("accept", "reject", "minor_revision", "major_revision"))]
    decision: String,
    #[validate(required, min_length(10))]
    comments: String,
    revision_deadline: Option<Date>,
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    let can_decide = DECIDABLE.contains(&manuscript.status.as_str());
    let decisions: Vec<Decision> = finalized(id).get().await?;
    Ok(inertia::render(
        "Decisions",
        props! {
            journal => journal, manuscript => manuscript, decisions => decisions, canDecide => can_decide,
        },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: laravel::validation::ValidRequest<EditorialDecision>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    if !DECIDABLE.contains(&manuscript.status.as_str()) {
        return Err(laravel::abort(409));
    }
    if form.revision_deadline.is_some_and(|date| date <= laravel::now().date()) {
        laravel::validation::invalid!(revision_deadline => "Choose a date after today.");
    }

    let status = match form.decision.as_str() {
        "accept" => "accepted",
        "reject" => "rejected",
        "minor_revision" => "minor_revision_required",
        "major_revision" => "major_revision_required",
        _ => return Err(laravel::abort(422)),
    };
    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let updated = db::table("manuscripts")
            .filter(col("id").eq(id) & col("journal_id").eq(journal.id) & col("status").eq(&manuscript.status))
            .update(values! {
                status: status, decision_date: now, decision_comments: &form.comments, updated_at: now,
            }).await?;
        if updated == 0 {
            return Err(laravel::abort(409));
        }
        rounds::close(id, now).await?;
        db::table("editorial_decisions").insert(values! {
            manuscript_id: id, editor_id: user.id, decision_type: &form.decision, comments_to_author: &form.comments,
            revision_deadline: form.revision_deadline, decision_date: now, status: "Finalized", created_at: now, updated_at: now,
        }).await?;
        notifications::to_author(journal.id, id, "editorial_decision",
            "Editorial decision", "An editorial decision is available for").await?;
        Ok(())
    }).await?;

    Ok(Redirect::to(format!("/editor/manuscripts/{id}/decisions")))
}

pub(super) fn finalized(manuscript_id: i64) -> db::Builder {
    db::table("editorial_decisions")
        .filter(col("manuscript_id").eq(manuscript_id) & col("status").eq("Finalized"))
        .select([
            "id",
            "decision_type",
            "comments_to_author",
            "decision_date",
            "revision_deadline",
        ])
        .order_by(col("decision_date").desc())
        .order_by(col("id").desc())
}
