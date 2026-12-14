use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{Discussion, Workspace, editorial, notifications};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
pub(super) struct Choice {
    id: i64,
    name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Selection {
    #[validate(max_items(20))]
    participant_ids: Option<Vec<i64>>,
}

pub async fn update(
    user: Authenticated<User>,
    Params((manuscript, thread)): Params<(i64, i64)>,
    form: ValidRequest<Selection>,
) -> laravel::Result<Redirect> {
    let workspace = Workspace::load(&user, manuscript, form.request()).await?;
    db::transaction_with_attempts(3, async |_| {
        let query = workspace.discussions().filter(col("id").eq(thread));
        let discussion: Discussion = query.clone().lock_for_update().first().await?.or_abort(404)?;
        if !workspace.can_manage(&discussion) {
            return Err(laravel::abort(403));
        }
        let chosen = validate(
            &workspace,
            form.participant_ids.as_deref().unwrap_or_default(),
            discussion.created_by,
        )
        .await?;
        let previous: Vec<i64> = selected(thread).select(["user_id"]).get().await?;
        selected(thread).delete().await?;
        attach(thread, &chosen).await?;
        query.update(values! { restricted: true }).await?;
        for recipient in chosen
            .into_iter()
            .filter(|id| !previous.contains(id) && *id != workspace.actor)
        {
            notify(&workspace, thread, recipient).await?;
        }
        Ok(())
    })
    .await?;
    Ok(Redirect::to(format!("{}/{thread}", workspace.path())))
}

pub(super) fn selected(thread: i64) -> db::Builder {
    db::table("manuscript_discussion_participants").filter(col("discussion_id").eq(thread))
}

pub(super) fn access(actor: i64) -> db::Condition {
    let membership = db::table("manuscript_discussion_participants")
        .filter(col("discussion_id").eq(col("manuscript_discussions.id")) & col("user_id").eq(actor));
    col("restricted").eq(false) | col("created_by").eq(actor) | db::exists(membership)
}

pub(super) async fn choices(workspace: &Workspace, creator: Option<i64>) -> laravel::Result<Vec<Choice>> {
    eligible(workspace)
        .filter(creator.map(|id| col("id").ne(id)))
        .select(["id", "name"])
        .order_by("name")
        .order_by("id")
        .get()
        .await
}

pub(super) async fn validate(workspace: &Workspace, ids: &[i64], creator: Option<i64>) -> laravel::Result<Vec<i64>> {
    let mut chosen = ids.to_vec();
    chosen.sort_unstable();
    chosen.dedup();
    if !chosen.is_empty() && eligible(workspace).filter(col("id").is_in(&chosen)).count().await? != chosen.len() as u64
    {
        laravel::validation::invalid!(participant_ids => "Choose active editors from this journal.");
    }
    chosen.retain(|id| Some(*id) != creator);
    Ok(chosen)
}

pub(super) async fn attach(thread: i64, chosen: &[i64]) -> laravel::Result<()> {
    if !chosen.is_empty() {
        let rows: Vec<_> = chosen
            .iter()
            .map(|id| values! { discussion_id: thread, user_id: *id })
            .collect();
        db::table("manuscript_discussion_participants").insert(rows).await?;
    }
    Ok(())
}

pub(super) async fn notify_editors(workspace: &Workspace, thread: i64, creator: Option<i64>) -> laravel::Result<()> {
    let selected = col("id").is_in(selected(thread).select(["user_id"]));
    let recipients = match creator {
        Some(creator) => selected | col("id").eq(creator),
        None => selected,
    };
    let enrolled = editorial::memberships(workspace.journal.id).select(["user_id"]);
    let editors: Vec<i64> = db::table("users")
        .filter(recipients & col("id").ne(workspace.actor) & col("id").ne(workspace.manuscript.author_id))
        .filter(col("email_verified_at").is_not_null() & (col("id").is_in(enrolled) | col("role").eq("super_admin")))
        .select(["id"])
        .get()
        .await?;
    for id in editors {
        notify(workspace, thread, id).await?;
    }
    Ok(())
}

async fn notify(workspace: &Workspace, thread: i64, editor: i64) -> laravel::Result<()> {
    notifications::to_user(
        editor,
        workspace.journal.id,
        "stage_discussion",
        "Manuscript discussion updated",
        &format!("A discussion on “{}” has activity for you.", workspace.manuscript.title),
        &format!("/editor/manuscripts/{}/discussions/{thread}", workspace.manuscript.id),
    )
    .await
}

fn eligible(workspace: &Workspace) -> db::Builder {
    let enrolled = editorial::memberships(workspace.journal.id).select(["user_id"]);
    db::table("users").filter(
        col("id").is_in(enrolled)
            & col("id").ne(workspace.manuscript.author_id)
            & col("email_verified_at").is_not_null(),
    )
}
