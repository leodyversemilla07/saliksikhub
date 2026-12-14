use std::path::Path;

use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde::Serialize;

use super::Workspace;
use crate::models::User;

const PRIVATE_DISK: &str = "local";

#[derive(db::FromRow, Serialize)]
pub(in crate::http::handlers) struct Attachment {
    id: i64,
    message_id: i64,
    name: String,
}

pub(in crate::http::handlers) struct StoredFile {
    pub(in crate::http::handlers) path: String,
    pub(in crate::http::handlers) name: String,
}

pub async fn show(
    user: Authenticated<User>,
    Params((manuscript, thread, attachment)): Params<(i64, i64, i64)>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let workspace = Workspace::load(&user, manuscript, &request).await?;
    let visible = workspace.discussions().filter(col("id").eq(thread)).select(["id"]);
    download(visible, attachment).await
}

pub(in crate::http::handlers) async fn download(
    visible: db::Builder,
    attachment: i64,
) -> laravel::Result<FileResponse> {
    let (path, name) = db::table("manuscript_discussion_attachments as a")
        .join(
            "manuscript_discussion_messages as m",
            col("a.message_id").eq(col("m.id")),
        )
        .filter(col("a.id").eq(attachment) & col("m.discussion_id").is_in(visible))
        .select(["a.path", "a.name"])
        .first::<(String, String)>()
        .await?
        .or_abort(404)?;
    Ok(storage::disk(PRIVATE_DISK)?.download(&path)?.name(&name))
}

pub(in crate::http::handlers) async fn list(messages: &[i64]) -> laravel::Result<Vec<Attachment>> {
    if messages.is_empty() {
        return Ok(Vec::new());
    }
    db::table("manuscript_discussion_attachments")
        .filter(col("message_id").is_in(messages))
        .select(["id", "message_id", "name"])
        .order_by("id")
        .get()
        .await
}

pub(in crate::http::handlers) async fn with_stored<T>(
    directory: &str,
    uploads: &[UploadedFile],
    action: impl AsyncFnOnce(&[StoredFile]) -> laravel::Result<T>,
) -> laravel::Result<T> {
    if uploads.is_empty() {
        return action(&[]).await;
    }
    let disk = storage::disk(PRIVATE_DISK)?;
    let mut files = Vec::new();
    let result = async {
        for upload in uploads {
            let path = upload.store(directory).disk(PRIVATE_DISK).await?;
            files.push(StoredFile {
                path,
                name: download_name(upload),
            });
        }
        action(&files).await
    }
    .await;
    if result.is_err() {
        for file in files {
            if let Err(error) = disk.delete(&file.path).await {
                tracing::error!(?error, "Failed to remove an unrecorded discussion attachment");
            }
        }
    }
    result
}

pub(in crate::http::handlers) async fn attach(message: i64, files: &[StoredFile]) -> laravel::Result<()> {
    for file in files {
        db::table("manuscript_discussion_attachments")
            .insert(values! { message_id: message, path: &file.path, name: &file.name })
            .await?;
    }
    Ok(())
}

fn download_name(upload: &UploadedFile) -> String {
    let basename = upload.client_name().rsplit(['/', '\\']).next().unwrap_or_default();
    let stem: String = Path::new(basename)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .chars()
        .take(80)
        .map(|ch| {
            if ch.is_alphanumeric() || [' ', '-', '_'].contains(&ch) {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let mut name = stem.trim_matches([' ', '_', '-']).to_owned();
    if name.is_empty() {
        name.push_str("Attachment");
    }
    if let Some(extension) = upload.extension() {
        name.push('.');
        name.push_str(extension);
    }
    name
}
