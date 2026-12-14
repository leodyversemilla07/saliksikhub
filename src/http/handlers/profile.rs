use laravel::auth::{Auth, EmailVerification};
use laravel::db::{self, col, values};
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::time::Timestamp;
use serde::Serialize;

use super::branding;
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Expertise {
    id: i64,
    name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileFields {
    #[validate(required, max_length(255))]
    firstname: String,
    #[validate(required, max_length(255))]
    lastname: String,
    #[validate(max_length(255))]
    username: Option<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(current_password)]
    current_password: Option<Password>,
    #[validate(max_length(255))]
    affiliation: Option<String>,
    #[validate(max_length(255))]
    country: Option<String>,
    #[validate(max_length(255))]
    orcid_id: Option<String>,
    data_collection: Option<bool>,
    notifications: Option<bool>,
    review_requests: Option<bool>,
    email_notification_enabled: Option<bool>,
    expertises: Option<Vec<i64>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, min_length(8), confirmed)]
    password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Avatar {
    #[validate(required, mimes("png", "jpg", "jpeg", "gif", "webp"), max_kilobytes(2048))]
    avatar: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAccount {
    #[validate(required, current_password)]
    password: Password,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let expertises: Vec<Expertise> = db::table("expertises")
        .select(["id", "name"])
        .order_by("name")
        .get()
        .await?;
    let selected: Vec<i64> = db::table("expertise_user")
        .filter(col("user_id").eq(user.id))
        .select(["expertise_id"])
        .get()
        .await?;
    let avatar = user
        .avatar
        .as_deref()
        .and_then(avatar_path)
        .map(|path| format!("/profile/avatar?v={path}"));
    Ok(inertia::render(
        "Profile",
        props! {
            account => user, expertises => expertises, selected => selected, avatarUrl => avatar,
        },
    ))
}

pub async fn update_profile(
    Authenticated(mut user): Authenticated<User>,
    verification: EmailVerification<User>,
    Valid(input): Valid<ProfileFields>,
) -> laravel::Result<Redirect> {
    let change_email = user.email != input.email;
    if change_email && input.current_password.is_none() {
        laravel::validation::invalid!(current_password => "Enter your current password to change your email address.");
    }
    check_unique(user.id, &input).await?;
    db::transaction(async |_| {
        update!(user {
            name: format!("{} {}", input.firstname, input.lastname),
            firstname: input.firstname.as_str(),
            lastname: input.lastname.as_str(),
            username: input.username.as_deref(),
            affiliation: input.affiliation.as_deref(),
            country: input.country.as_deref(),
            orcid_id: input.orcid_id.as_deref(),
            data_collection: input.data_collection.unwrap_or(user.data_collection),
            notifications: input.notifications.unwrap_or(user.notifications),
            review_requests: input.review_requests.unwrap_or(user.review_requests),
            email_notification_enabled: input
                .email_notification_enabled
                .unwrap_or(user.email_notification_enabled),
        })
        .await?;
        if change_email {
            update!(user {
                email: input.email.as_str(),
                email_verified_at: None::<Timestamp>
            })
            .await?;
        }
        if let Some(expertises) = &input.expertises {
            sync_expertise(user.id, expertises).await?;
        }
        Ok(())
    })
    .await?;

    let status = if change_email {
        verification.send_link(&user).await?;
        "Profile saved. Check your new email address for a verification link."
    } else {
        "Profile saved."
    };
    Ok(Redirect::to("/profile").with("status", status))
}

pub async fn update_password(auth: Auth<User>, Valid(input): Valid<ChangePassword>) -> laravel::Result<Redirect> {
    auth.update_password(&input.password).await?;
    Ok(Redirect::to("/profile").with("status", "Password updated."))
}

pub async fn show_avatar(auth: Auth<User>) -> laravel::Result<FileResponse> {
    let user = auth.user().await?.or_abort(404)?;
    let path = user.avatar.as_deref().and_then(avatar_path).or_abort(404)?;
    let mime = branding::image_type(&path, "avatars/").or_abort(404)?;
    Ok(storage::disk("local")?.response(&path)?.content_type(mime))
}

pub async fn upload_avatar(user: Authenticated<User>, Valid(input): Valid<Avatar>) -> laravel::Result<Redirect> {
    let path = input.avatar.store("avatars").disk("local").await?;
    let result = db::transaction(async |_| {
        let target = db::table("users").filter(col("id").eq(user.id));
        let (previous,) = target
            .clone()
            .lock_for_update()
            .select(["avatar"])
            .first::<(Option<String>,)>()
            .await?
            .or_abort(404)?;
        target
            .update(values! { avatar: &path, updated_at: laravel::now().timestamp() })
            .await?;
        Ok(previous)
    })
    .await;

    match result {
        Ok(previous) => {
            let previous = previous.as_deref().and_then(avatar_path);
            branding::remove("local", previous.as_deref(), "avatars/").await;
            Ok(Redirect::to("/profile").with("status", "Profile photo updated."))
        }
        Err(error) => {
            branding::remove("local", Some(&path), "avatars/").await;
            Err(error)
        }
    }
}

pub async fn destroy(
    user: Authenticated<User>,
    auth: Auth<User>,
    inertia: Inertia,
    Valid(_input): Valid<DeleteAccount>,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let target = db::table("users").filter(col("id").eq(user.id));
        target
            .clone()
            .lock_for_update()
            .select(["id"])
            .first::<u64>()
            .await?
            .or_abort(404)?;
        if user.role == "super_admin" {
            laravel::validation::invalid!(password => "A platform administrator cannot delete their own account.");
        }
        for (table, owner) in [
            ("manuscripts", "user_id"),
            ("issues", "user_id"),
            ("reviews", "reviewer_id"),
            ("editorial_decisions", "editor_id"),
            ("announcements", "user_id"),
            ("manuscript_revisions", "user_id"),
        ] {
            if db::table(table).filter(col(owner).eq(user.id)).exists().await? {
                laravel::validation::invalid!(password => "This account has journal records that must be retained.");
            }
        }
        auth.logout().await?;
        target.delete().await?;
        Ok(())
    })
    .await?;

    let avatar = user.avatar.as_deref().and_then(avatar_path);
    branding::remove("local", avatar.as_deref(), "avatars/").await;
    inertia.clear_history();
    Ok(Redirect::to("/"))
}

async fn check_unique(id: u64, form: &ProfileFields) -> laravel::Result<()> {
    let users = db::table("users").filter(col("id").ne(id));
    if users.clone().filter(col("email").eq(&form.email)).exists().await? {
        laravel::validation::invalid!(email => "That email address is already registered.");
    }
    if let Some(username) = &form.username
        && users.clone().filter(col("username").eq(username)).exists().await?
    {
        laravel::validation::invalid!(username => "That username is already registered.");
    }
    if let Some(orcid) = &form.orcid_id
        && users.filter(col("orcid_id").eq(orcid)).exists().await?
    {
        laravel::validation::invalid!(orcid_id => "That ORCID iD is already registered.");
    }
    Ok(())
}

async fn sync_expertise(user: u64, ids: &[i64]) -> laravel::Result<()> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty() && db::table("expertises").filter(col("id").is_in(&ids)).count().await? != ids.len() as u64 {
        laravel::validation::invalid!(expertises => "Choose areas of expertise from the list.");
    }
    let assignments = db::table("expertise_user").filter(col("user_id").eq(user));
    if ids.is_empty() {
        assignments.delete().await?;
        return Ok(());
    }
    assignments.filter(col("expertise_id").is_not_in(&ids)).delete().await?;
    let now = laravel::now().timestamp();
    let rows = ids
        .into_iter()
        .map(|id| values! { user_id: user, expertise_id: id, created_at: now, updated_at: now });
    db::table("expertise_user")
        .insert_or_ignore(rows.collect::<Vec<_>>())
        .await?;
    Ok(())
}

fn avatar_path(filename: &str) -> Option<String> {
    let path = if filename.starts_with("avatars/") {
        filename.to_owned()
    } else {
        format!("avatars/{filename}")
    };
    branding::image_type(&path, "avatars/")?;
    Some(path)
}
