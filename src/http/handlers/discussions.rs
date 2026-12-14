use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{administration, editorial, journals, notifications, submissions};
use crate::models::User;

pub mod attachments;
pub mod participants;

const REVIEW_STATUSES: &[&str] = &[
    "under_review",
    "awaiting_reviewer_selection",
    "awaiting_reviewer_assignment",
    "in_review",
    "minor_revision_required",
    "major_revision_required",
    "revision_submitted",
    "conditionally_accepted",
];
const PRODUCTION_STATUSES: &[&str] = &[
    "in_production",
    "proof_changes_requested",
    "awaiting_author_approval",
    "ready_for_publication",
    "published",
    "published_online_first",
];

#[derive(db::FromRow, Serialize)]
struct Manuscript {
    id: i64,
    title: String,
    status: String,
    #[serde(skip)]
    author_id: i64,
    #[serde(skip)]
    copyeditor_id: Option<i64>,
}

#[derive(db::FromRow, Serialize)]
struct Discussion {
    id: i64,
    stage: String,
    audience: String,
    subject: String,
    updated_at: Option<Timestamp>,
    restricted: bool,
    #[serde(skip)]
    created_by: Option<i64>,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct Message {
    pub(super) id: i64,
    name: String,
    sender_role: String,
    body: String,
    created_at: Option<Timestamp>,
}

#[laravel::query]
pub struct Filters {
    page: Option<u64>,
    #[validate(one_of("submission", "review", "copyediting", "production"))]
    stage: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Start {
    #[validate(one_of("submission", "review", "copyediting", "production"))]
    stage: String,
    #[validate(one_of("editorial", "shared"))]
    audience: String,
    #[validate(required, max_length(160))]
    subject: String,
    #[validate(required, max_length(6000))]
    body: String,
    #[validate(max_items(20))]
    participant_ids: Option<Vec<i64>>,
    #[validate(bail, max_items(3), mimes("pdf", "docx", "png", "jpg"), max_kilobytes(10240))]
    attachments: Option<Vec<UploadedFile>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Reply {
    #[validate(required, max_length(6000))]
    pub(super) body: String,
    #[validate(bail, max_items(3), mimes("pdf", "docx", "png", "jpg"), max_kilobytes(10240))]
    pub(super) attachments: Option<Vec<UploadedFile>>,
}

struct Workspace {
    editorial: bool,
    manager: bool,
    actor: i64,
    journal: journals::Journal,
    manuscript: Manuscript,
}

pub async fn index(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let workspace = Workspace::load(&user, id, &request).await?;
    let query = workspace
        .discussions()
        .filter(filters.stage.as_deref().map(|stage| col("stage").eq(stage)));
    let last_page = query.clone().count().await?.div_ceil(20).max(1);
    let page = filters.page.unwrap_or(1).clamp(1, last_page);
    let discussions: Vec<Discussion> = query
        .order_by(col("updated_at").desc())
        .order_by(col("id").desc())
        .for_page(page, 20)
        .get()
        .await?;
    let participant_choices = if workspace.editorial {
        participants::choices(&workspace, Some(workspace.actor)).await?
    } else {
        Vec::new()
    };
    let suggested_participant = workspace.manuscript.copyeditor_id.filter(|id| *id != workspace.actor);
    Ok(inertia::render(
        "StageDiscussions",
        props! {
            journal => &workspace.journal, manuscript => &workspace.manuscript,
            editorial => workspace.editorial, base => workspace.path(),
            discussions => discussions, stages => workspace.stages().await?, selectedStage => filters.stage,
            participantChoices => participant_choices,
            suggestedParticipant => suggested_participant,
            page => page, lastPage => last_page,
        },
    ))
}

pub async fn show(
    user: Authenticated<User>,
    Params((id, thread)): Params<(i64, i64)>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let workspace = Workspace::load(&user, id, &request).await?;
    let discussion: Discussion = workspace
        .discussions()
        .filter(col("id").eq(thread))
        .first()
        .await?
        .or_abort(404)?;
    let (messages, page, last_page) = messages(thread, filters.page, false).await?;
    let message_ids: Vec<_> = messages.iter().map(|message| message.id).collect();
    let files = attachments::list(&message_ids).await?;
    let can_manage = workspace.can_manage(&discussion);
    let (participant_choices, selected_participants) = if can_manage {
        let choices = participants::choices(&workspace, discussion.created_by).await?;
        let selected: Vec<i64> = participants::selected(thread).select(["user_id"]).get().await?;
        (choices, selected)
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(inertia::render(
        "StageDiscussions",
        props! {
            journal => &workspace.journal, manuscript => &workspace.manuscript,
            editorial => workspace.editorial, base => workspace.path(),
            discussion => discussion, messages => messages, page => page, lastPage => last_page,
            attachments => files, canManage => can_manage, participantChoices => participant_choices,
            selectedParticipants => selected_participants,
        },
    ))
}

pub(super) async fn messages(
    thread: i64,
    page: Option<u64>,
    reviewer_thread: bool,
) -> laravel::Result<(Vec<Message>, u64, u64)> {
    let query = db::table("manuscript_discussion_messages as message").filter(col("message.discussion_id").eq(thread));
    let last_page = query.clone().count().await?.div_ceil(30).max(1);
    let page = page.unwrap_or(1).clamp(1, last_page);
    let query = if reviewer_thread {
        query.add_select([db::raw!(
            "CASE WHEN message.sender_role = 'editor' THEN 'Editorial team' ELSE 'Reviewer' END"
        )
        .alias("name")])
    } else {
        query
            .left_join("users as sender", col("sender.id").eq(col("message.sender_id")))
            .add_select([db::raw!("COALESCE(sender.name, 'Former participant')").alias("name")])
    };
    let mut messages: Vec<Message> = query
        .add_select([
            "message.id",
            "message.sender_role",
            "message.body",
            "message.created_at",
        ])
        .order_by(col("message.id").desc())
        .for_page(page, 30)
        .get()
        .await?;
    messages.reverse();
    Ok((messages, page, last_page))
}

pub async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Start>,
) -> laravel::Result<Redirect> {
    let workspace = Workspace::load(&user, id, form.request()).await?;
    let participants = form.participant_ids.as_deref().unwrap_or_default();
    if !workspace.editorial && (form.audience != "shared" || !participants.is_empty()) {
        return Err(laravel::abort(403));
    }
    if !workspace.stages().await?.contains(&form.stage.as_str()) {
        laravel::validation::invalid!(stage => "Choose a stage this manuscript has reached.");
    }
    let creator = workspace.editorial.then_some(workspace.actor);
    let uploads = form.attachments.as_deref().unwrap_or_default();
    let thread = attachments::with_stored(&format!("discussions/{id}"), uploads, async |files| {
        db::transaction_with_attempts(3, async |_| {
            let assigned = if !workspace.editorial && form.stage == "copyediting" {
                let editor = workspace.manuscript.copyeditor_id;
                let members = editorial::memberships(workspace.journal.id).filter(editor.map(|id| col("user_id").eq(id)));
                if editor.is_some() && members.exists().await? { editor } else { None }
            } else {
                None
            };
            let chosen = if let Some(editor) = assigned { vec![editor] } else { participants::validate(&workspace, participants, creator).await? };
            let now = laravel::now().timestamp();
            let thread = db::table("manuscript_discussions")
                .insert_get_id(
                    values! {
                        manuscript_id: id, stage: &form.stage, audience: &form.audience, subject: &form.subject,
                restricted: workspace.editorial || assigned.is_some(), created_by: creator, created_at: now, updated_at: now,
                    },
                    "id",
                )
                .await?;
            participants::attach(thread, &chosen).await?;
            let discussion = workspace
                .discussions()
                .filter(col("id").eq(thread))
                .first()
                .await?
                .or_abort(404)?;
            workspace.post(&discussion, &form.body, files).await?;
            Ok(thread)
        })
        .await
    })
    .await?;
    Ok(Redirect::to(format!("{}/{thread}", workspace.path())))
}

pub async fn reply(
    user: Authenticated<User>,
    Params((id, thread)): Params<(i64, i64)>,
    form: ValidRequest<Reply>,
) -> laravel::Result<Redirect> {
    let workspace = Workspace::load(&user, id, form.request()).await?;
    let discussion = workspace.discussions().filter(col("id").eq(thread));
    if !discussion.exists().await? {
        return Err(laravel::abort(404));
    }
    let uploads = form.attachments.as_deref().unwrap_or_default();
    attachments::with_stored(&format!("discussions/{id}"), uploads, async |files| {
        db::transaction_with_attempts(3, async |_| {
            discussion
                .clone()
                .lock_for_update()
                .value::<i64>("id")
                .await?
                .or_abort(404)?;
            let thread = discussion.clone().first().await?.or_abort(404)?;
            let now = workspace.post(&thread, &form.body, files).await?;
            discussion.clone().update(values! { updated_at: now }).await?;
            Ok(())
        })
        .await
    })
    .await?;
    Ok(Redirect::to(format!("{}/{thread}", workspace.path())))
}

impl Workspace {
    async fn load(user: &User, id: i64, request: &Request) -> laravel::Result<Self> {
        let editorial = request.path().starts_with("/editor/");
        let journal = if editorial {
            editorial::editing_journal(user, request).await?
        } else {
            submissions::require_author(user)?;
            journals::current(request).await?.or_abort(404)?
        };
        let actor = i64::try_from(user.id).map_err(|_| laravel::abort(404))?;
        let manager = editorial
            && administration::manageable(user)
                .filter(col("j.id").eq(journal.id))
                .exists()
                .await?;
        let query = if editorial {
            db::table("manuscripts").filter(col("journal_id").eq(journal.id))
        } else {
            submissions::owned(journal.id, user.id)
        };
        let manuscript = query
            .filter(col("id").eq(id))
            .select(["id", "title", "status", "copyeditor_id"])
            .add_select([col("user_id").alias("author_id")])
            .first()
            .await?
            .or_abort(404)?;
        Ok(Self {
            editorial,
            manager,
            actor,
            journal,
            manuscript,
        })
    }

    fn discussions(&self) -> db::Builder {
        let query = db::table("manuscript_discussions")
            .filter(col("manuscript_id").eq(self.manuscript.id) & col("review_id").is_null());
        match (self.editorial, self.manager) {
            (true, true) => query,
            (true, false) => query.filter(participants::access(self.actor)),
            (false, _) => query.filter(col("audience").eq("shared")),
        }
    }

    fn can_manage(&self, discussion: &Discussion) -> bool {
        self.editorial && (self.manager || discussion.created_by == Some(self.actor))
    }

    fn path(&self) -> String {
        let role = if self.editorial { "editor" } else { "author" };
        format!("/{role}/manuscripts/{}/discussions", self.manuscript.id)
    }

    async fn stages(&self) -> laravel::Result<Vec<&'static str>> {
        let mut stages = vec!["submission"];
        let status = self.manuscript.status.as_str();
        if REVIEW_STATUSES.contains(&status)
            || db::table("review_rounds")
                .filter(col("manuscript_id").eq(self.manuscript.id))
                .exists()
                .await?
        {
            stages.push("review");
        }
        let production = PRODUCTION_STATUSES.contains(&status);
        if production || ["accepted", "in_copyediting"].contains(&status) {
            stages.push("copyediting");
        }
        if production {
            stages.push("production");
        }
        Ok(stages)
    }

    async fn post(
        &self,
        discussion: &Discussion,
        body: &str,
        files: &[attachments::StoredFile],
    ) -> laravel::Result<Timestamp> {
        let now = laravel::now().timestamp();
        let role = if self.editorial { "editor" } else { "author" };
        let thread = discussion.id;
        let message = db::table("manuscript_discussion_messages")
            .insert_get_id(values! {
                discussion_id: thread, sender_id: self.actor, sender_role: role, body: body, created_at: now, updated_at: now,
            }, "id")
            .await?;
        attachments::attach(message, files).await?;
        if discussion.restricted {
            participants::notify_editors(self, thread, discussion.created_by).await?;
        }
        let journal = self.journal.id;
        let manuscript = self.manuscript.id;
        if discussion.audience == "shared" && self.editorial && self.actor != self.manuscript.author_id {
            notifications::to_user(
                self.manuscript.author_id,
                journal,
                "stage_discussion",
                "Manuscript discussion updated",
                &format!("An editor posted in a discussion for “{}”.", self.manuscript.title),
                &format!("/author/manuscripts/{manuscript}/discussions/{thread}"),
            )
            .await?;
        } else if !discussion.restricted && !self.editorial {
            notifications::to_editors(
                journal,
                manuscript,
                self.actor as u64,
                "stage_discussion",
                "Manuscript discussion updated",
                "The author posted in a discussion for",
            )
            .await?;
        }
        Ok(now)
    }
}
