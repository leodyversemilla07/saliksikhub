use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::validation::ValidRequest;
use serde::Deserialize;

use super::{PENDING, editorial, notifications, review_rows, reviewer_journal, rounds};
use crate::http::handlers::{
    discussions::{self, Reply, attachments},
    journals::Journal,
};
use crate::models::User;

#[derive(Deserialize)]
pub struct Path {
    id: Option<i64>,
    review: i64,
}

#[derive(Deserialize)]
pub struct AttachmentPath {
    id: Option<i64>,
    review: i64,
    attachment: i64,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
}

#[derive(db::FromRow)]
struct Assignment {
    manuscript_id: i64,
    reviewer_id: i64,
    title: String,
    status: String,
    review_round: i32,
    closed: bool,
}

struct Conversation {
    journal: Journal,
    assignment: Assignment,
    path: Path,
}

pub async fn show(
    user: Authenticated<User>,
    Params(path): Params<Path>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let conversation = Conversation::load(&user, path, &request).await?;
    let thread = conversation.thread().value::<i64>("id").await?;
    let (messages, page, last_page) = if let Some(thread) = thread {
        discussions::messages(thread, filters.page, true).await?
    } else {
        (Vec::new(), 1, 1)
    };
    let ids: Vec<_> = messages.iter().map(|message| message.id).collect();
    let files = attachments::list(&ids).await?;
    Ok(inertia::render(
        "ReviewConversation",
        props! {
            journal => &conversation.journal, title => &conversation.assignment.title,
            round => conversation.assignment.review_round, canReply => conversation.can_reply(),
            path => conversation.path(), back => conversation.back(), messages => messages,
            attachments => files, page => page, lastPage => last_page,
        },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(path): Params<Path>,
    form: ValidRequest<Reply>,
) -> laravel::Result<Redirect> {
    let conversation = Conversation::load(&user, path, form.request()).await?;
    if !conversation.can_reply() {
        return Err(laravel::abort(409));
    }
    let id = conversation.assignment.manuscript_id;
    let journal = conversation.journal.id;
    let review = conversation.path.review;
    let uploads = form.attachments.as_deref().unwrap_or_default();
    attachments::with_stored(&format!("discussions/{id}"), uploads, async |files| {
        db::transaction_with_attempts(3, async |_| {
            rounds::lock_submission(journal, id).await?;
            let status: String = db::table("reviews")
                .filter(col("id").eq(review) & col("deleted_at").is_null())
                .lock_for_update()
                .value("status")
                .await?
                .or_abort(404)?;
            if !PENDING.contains(&status.as_str())
                || rounds::active_number(id).await? != Some(conversation.assignment.review_round)
            {
                return Err(laravel::abort(409));
            }
            let now = laravel::now().timestamp();
            let thread = if let Some(id) = conversation.thread().value::<i64>("id").await? {
                id
            } else {
                db::table("manuscript_discussions")
                    .insert_get_id(
                        values! {
                            manuscript_id: id, review_id: review, stage: "review", audience: "reviewer",
                            subject: "Review discussion", restricted: true, created_at: now, updated_at: now,
                        },
                        "id",
                    )
                    .await?
            };
            let role = if conversation.path.id.is_some() {
                "editor"
            } else {
                "reviewer"
            };
            let message = db::table("manuscript_discussion_messages")
                .insert_get_id(
                    values! {
                        discussion_id: thread, sender_id: user.id, sender_role: role, body: &form.body,
                        created_at: now, updated_at: now,
                    },
                    "id",
                )
                .await?;
            attachments::attach(message, files).await?;
            conversation.thread().update(values! { updated_at: now }).await?;
            if conversation.path.id.is_some() {
                notifications::to_user(
                    conversation.assignment.reviewer_id,
                    journal,
                    "review_discussion",
                    "New peer review message",
                    "The editorial team sent you a message about your review.",
                    &format!("/reviewer/reviews/{review}/conversation"),
                )
                .await
            } else {
                notifications::to_editors(
                    journal,
                    id,
                    user.id,
                    "review_discussion",
                    "New peer review message",
                    "A reviewer sent a message about",
                )
                .await
            }
        })
        .await
    })
    .await?;
    Ok(Redirect::to(conversation.path()))
}

pub async fn download(
    user: Authenticated<User>,
    Params(path): Params<AttachmentPath>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let conversation = Conversation::load(
        &user,
        Path {
            id: path.id,
            review: path.review,
        },
        &request,
    )
    .await?;
    attachments::download(conversation.thread().select(["id"]), path.attachment).await
}

impl Conversation {
    async fn load(user: &User, path: Path, request: &Request) -> laravel::Result<Self> {
        let (journal, target) = if let Some(id) = path.id {
            (
                editorial::editing_journal(user, request).await?,
                review_rows().filter(col("m.id").eq(id)),
            )
        } else {
            let journal = reviewer_journal(user, request).await?;
            let target = review_rows().filter(col("r.reviewer_id").eq(user.id)).filter(
                col("r.status").eq("completed") | (col("r.status").is_in(PENDING) & col("rr.closed_at").is_null()),
            );
            (journal, target)
        };
        let assignment = target
            .filter(col("r.id").eq(path.review) & col("m.journal_id").eq(journal.id))
            .select([
                "r.manuscript_id",
                "r.reviewer_id",
                "m.title",
                "r.status",
                "r.review_round",
            ])
            .add_select([db::raw!("rr.closed_at IS NOT NULL").alias("closed")])
            .first()
            .await?
            .or_abort(404)?;
        Ok(Self {
            journal,
            assignment,
            path,
        })
    }

    fn can_reply(&self) -> bool {
        !self.assignment.closed && PENDING.contains(&self.assignment.status.as_str())
    }

    fn thread(&self) -> db::Builder {
        db::table("manuscript_discussions")
            .filter(col("manuscript_id").eq(self.assignment.manuscript_id) & col("review_id").eq(self.path.review))
    }

    fn path(&self) -> String {
        match self.path.id {
            Some(id) => format!("/editor/manuscripts/{id}/reviews/{}/conversation", self.path.review),
            None => format!("/reviewer/reviews/{}/conversation", self.path.review),
        }
    }

    fn back(&self) -> String {
        match self.path.id {
            Some(id) => format!("/editor/manuscripts/{id}/reviews"),
            None => format!("/reviewer/reviews/{}", self.path.review),
        }
    }
}
