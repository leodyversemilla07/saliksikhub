use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::{administration, discussions::attachments, editorial, notifications};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
pub(super) struct CopyeditedFile {
    id: i64,
    name: String,
    is_final: bool,
    handed_off_at: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
struct Editor {
    id: i64,
    name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Assignment {
    #[validate(min_value(1))]
    copyeditor_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, mimes("docx", "pdf"), max_kilobytes(20480))]
    file: UploadedFile,
    is_final: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Handoff {
    #[validate(min_value(1))]
    file_id: i64,
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>, request: Request) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscript = editorial::manuscript(journal.id, id).await?;
    let manager = can_assign(&user, journal.id).await?;
    let assignee = current_editor(journal.id, id).await?;
    let can_edit = manager || assignee.as_ref().is_some_and(|editor| editor.id as u64 == user.id);
    let editors: Vec<Editor> = if manager {
        candidates(journal.id).order_by("name").order_by("id").get().await?
    } else {
        Vec::new()
    };
    let files: Vec<CopyeditedFile> = files(id)
        .select(["id", "name", "is_final", "handed_off_at"])
        .order_by(col("id").desc())
        .get()
        .await?;
    Ok(inertia::render(
        "Copyediting",
        props! {
            journal => journal, manuscript => manuscript, assignee => assignee,
            canAssign => manager, canEdit => can_edit, editors => editors, files => files,
        },
    ))
}

pub async fn assign(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Assignment>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    administration::for_journal(&user, journal.id).await?;
    db::transaction_with_attempts(3, async |_| {
        let target = manuscript_row(journal.id, id);
        let (status, current): (String, Option<i64>) = target
            .clone()
            .lock_for_update()
            .select(["status", "copyeditor_id"])
            .first()
            .await?
            .or_abort(404)?;
        if !["accepted", "in_copyediting"].contains(&status.as_str()) {
            return Err(laravel::abort(409));
        }
        if current == Some(form.copyeditor_id) {
            return Ok(());
        }
        let Some(editor) = candidates(journal.id)
            .filter(col("id").eq(form.copyeditor_id))
            .first::<Editor>()
            .await?
        else {
            laravel::validation::invalid!(copyeditor_id => "Choose an active editor from this journal.");
        };
        target
            .update(
                values! { copyeditor_id: editor.id, status: "in_copyediting", updated_at: laravel::now().timestamp() },
            )
            .await?;
        notifications::to_user(
            editor.id,
            journal.id,
            "copyediting_assigned",
            "Copyediting assignment",
            "You have been assigned to copyedit a manuscript.",
            &format!("/editor/manuscripts/{id}/copyediting"),
        )
        .await?;
        if status == "accepted" {
            notifications::to_author(
                journal.id,
                id,
                "status_change",
                "Copyediting started",
                "Copyediting has started for",
            )
            .await?;
        }
        Ok(())
    })
    .await?;
    Ok(redirect(id))
}

pub async fn store(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    authorize_work(&user, journal.id, id).await?;
    attachments::with_stored(&format!("manuscripts/copyediting/{id}"), std::slice::from_ref(&form.file), async |files| {
        db::transaction_with_attempts(3, async |_| {
            manuscript_row(journal.id, id).lock_for_update().value::<i64>("id").await?.or_abort(404)?;
            authorize_work(&user, journal.id, id).await?;
            let file = files.first().or_abort(422)?;
            let now = laravel::now().timestamp();
            db::table("copyediting_files").insert(values! {
                manuscript_id: id, path: &file.path, name: &file.name, is_final: form.is_final, created_at: now, updated_at: now,
            }).await?;
            Ok(())
        }).await
    }).await?;
    Ok(redirect(id))
}

pub async fn handoff(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    form: ValidRequest<Handoff>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    db::transaction_with_attempts(3, async |_| {
        let target = manuscript_row(journal.id, id);
        let status: String = target.clone().lock_for_update().value("status").await?.or_abort(404)?;
        if status == "in_production"
            && files(id)
                .filter(col("id").eq(form.file_id) & col("handed_off_at").is_not_null())
                .exists()
                .await?
        {
            return Ok(());
        }
        authorize_work(&user, journal.id, id).await?;
        let now = laravel::now().timestamp();
        if files(id)
            .filter(col("id").eq(form.file_id) & col("is_final").eq(true))
            .update(values! { handed_off_at: now, updated_at: now })
            .await?
            != 1
        {
            laravel::validation::invalid!(file_id => "Select a final file for this manuscript.");
        }
        target
            .update(values! { status: "in_production", updated_at: now })
            .await?;
        notifications::to_editors(
            journal.id,
            id,
            user.id,
            "production_ready",
            "Manuscript ready for production",
            "The copyedited files are ready for",
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(Redirect::to(format!("/editor/manuscripts/{id}/prepare-publication")))
}

pub async fn download(
    user: Authenticated<User>,
    Params((id, file)): Params<(i64, i64)>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = editorial::editing_journal(&user, &request).await?;
    editorial::manuscript(journal.id, id).await?;
    let (path, name) = files(id)
        .filter(col("id").eq(file))
        .select(["path", "name"])
        .first::<(String, String)>()
        .await?
        .or_abort(404)?;
    Ok(storage::disk("local")?.download(&path)?.name(name))
}

pub(super) async fn handed_off(id: i64) -> laravel::Result<Option<CopyeditedFile>> {
    files(id)
        .filter(col("handed_off_at").is_not_null())
        .select(["id", "name", "is_final", "handed_off_at"])
        .first()
        .await
}

async fn authorize_work(user: &User, journal: i64, id: i64) -> laravel::Result<()> {
    let (status, _): (String, Option<i64>) = manuscript_row(journal, id)
        .select(["status", "copyeditor_id"])
        .first()
        .await?
        .or_abort(404)?;
    if status != "in_copyediting" {
        return Err(laravel::abort(409));
    }
    let assignee = current_editor(journal, id).await?;
    if !can_assign(user, journal).await? && !assignee.as_ref().is_some_and(|editor| editor.id as u64 == user.id) {
        return Err(laravel::abort(403));
    }
    if assignee.is_none() {
        laravel::validation::invalid!(copyeditor_id => "Assign a copyeditor first.");
    }
    Ok(())
}

async fn current_editor(journal: i64, id: i64) -> laravel::Result<Option<Editor>> {
    candidates(journal)
        .filter(col("id").is_in(manuscript_row(journal, id).select(["copyeditor_id"])))
        .first()
        .await
}

fn candidates(journal: i64) -> db::Builder {
    let enrolled = editorial::memberships(journal).select(["user_id"]);
    db::table("users")
        .filter(col("id").is_in(enrolled) & col("email_verified_at").is_not_null())
        .select(["id", "name"])
}

async fn can_assign(user: &User, journal: i64) -> laravel::Result<bool> {
    administration::manageable(user)
        .filter(col("j.id").eq(journal))
        .exists()
        .await
}

fn manuscript_row(journal: i64, id: i64) -> db::Builder {
    db::table("manuscripts").filter(col("journal_id").eq(journal) & col("id").eq(id))
}

fn files(id: i64) -> db::Builder {
    db::table("copyediting_files").filter(col("manuscript_id").eq(id))
}

fn redirect(id: i64) -> Redirect {
    Redirect::to(format!("/editor/manuscripts/{id}/copyediting"))
}
