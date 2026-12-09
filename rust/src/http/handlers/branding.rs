use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde_json::{Value, json};

use super::administration;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct Logo {
    #[validate(required, mimes("png", "jpg", "jpeg", "webp", "gif"), max_kilobytes(2048))]
    image: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Cover {
    #[validate(required, mimes("png", "jpg", "jpeg", "webp", "gif"), max_kilobytes(4096))]
    image: UploadedFile,
}

pub async fn upload_institution(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Logo>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::manage_platform_catalog, ()).await?;
    replace("institutions", "logo_path", id, "institutions/logos/", &form.image).await?;
    Ok(Redirect::to(format!("/admin/institutions/{id}/edit")))
}

pub async fn upload_journal(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Logo>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, id).await?;
    replace("journals", "logo_path", id, "journals/logos/", &form.image).await?;
    Ok(Redirect::to(format!("/admin/journals/{id}/edit")))
}

pub async fn upload_cover(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Cover>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, id).await?;
    replace("journals", "cover_image_path", id, "journals/covers/", &form.image).await?;
    Ok(Redirect::to(format!("/admin/journals/{id}/edit")))
}

pub async fn public_asset(Params((journal, kind)): Params<(i64, String)>) -> laravel::Result<FileResponse> {
    let paths = paths(journal).await?;
    let (path, prefix) = match kind.as_str() {
        "institution-logo" => (paths.0, "institutions/logos/"),
        "journal-logo" => (paths.1, "journals/logos/"),
        "cover" => (paths.2, "journals/covers/"),
        _ => return Err(laravel::abort(404)),
    };
    let path = path.filter(|path| image_type(path, prefix).is_some()).or_abort(404)?;
    let mime = image_type(&path, prefix).or_abort(404)?;
    Ok(storage::disk("public")?.response(&path)?.content_type(mime))
}

pub(super) async fn presentation(journal: i64) -> laravel::Result<Value> {
    let (institution, logo, cover) = paths(journal).await?;
    let url = |kind: &str, path: Option<String>, prefix: &str| {
        path.filter(|path| image_type(path, prefix).is_some()).and_then(|path| {
            path.rsplit('/')
                .next()
                .map(|name| format!("/journals/{journal}/assets/{kind}?v={name}"))
        })
    };
    Ok(json!({
        "institutionLogo": url("institution-logo", institution, "institutions/logos/"),
        "journalLogo": url("journal-logo", logo, "journals/logos/"),
        "cover": url("cover", cover, "journals/covers/"),
    }))
}

async fn paths(journal: i64) -> laravel::Result<(Option<String>, Option<String>, Option<String>)> {
    db::table("journals as j")
        .join("institutions as i", col("i.id").eq(col("j.institution_id")))
        .filter(col("j.id").eq(journal) & col("j.is_active").eq(true))
        .select(["i.logo_path", "j.logo_path", "j.cover_image_path"])
        .first()
        .await?
        .or_abort(404)
}

async fn replace(table: &str, column: &str, id: i64, prefix: &str, image: &UploadedFile) -> laravel::Result<()> {
    let path = image.store(prefix.trim_end_matches('/')).disk("public").await?;
    let result = db::transaction(async |_| {
        let target = db::table(table).filter(col("id").eq(id));
        let (previous,) = target
            .clone()
            .lock_for_update()
            .select([column])
            .first::<(Option<String>,)>()
            .await?
            .or_abort(404)?;
        // Keep the database column names fixed at the route handlers.
        let fields = match column {
            "logo_path" => values! { logo_path: &path, updated_at: laravel::now().timestamp() },
            "cover_image_path" => values! { cover_image_path: &path, updated_at: laravel::now().timestamp() },
            _ => return Err(laravel::abort(404)),
        };
        target.update(fields).await?;
        Ok(previous)
    })
    .await;
    match result {
        Ok(previous) => {
            remove("public", previous.as_deref(), prefix).await;
            Ok(())
        }
        Err(error) => {
            remove("public", Some(&path), prefix).await;
            Err(error)
        }
    }
}

pub(super) async fn remove(disk: &str, path: Option<&str>, prefix: &str) {
    if let Some(path) = path.filter(|path| image_type(path, prefix).is_some())
        && let Err(error) = async { storage::disk(disk)?.delete(path).await }.await
    {
        tracing::warn!(?error, "could not remove an unused journal image");
    }
}

pub(super) fn image_type(path: &str, prefix: &str) -> Option<&'static str> {
    let name = path.strip_prefix(prefix)?;
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return None;
    }
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}
