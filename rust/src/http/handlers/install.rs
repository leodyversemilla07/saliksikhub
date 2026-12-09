use laravel::db::{self, col, values};
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Str;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Installation {
    #[validate(required, max_length(255))]
    firstname: String,
    #[validate(required, max_length(255))]
    lastname: String,
    #[validate(required, max_length(255), unique(User::username))]
    username: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, min_length(8), confirmed)]
    password: Password,
    #[validate(required, max_length(255))]
    institution_name: String,
    #[validate(max_length(50))]
    institution_abbreviation: Option<String>,
    #[validate(email, max_length(255))]
    institution_contact_email: Option<String>,
    #[validate(max_length(500))]
    institution_address: Option<String>,
    #[validate(required, max_length(255))]
    journal_name: String,
    #[validate(required, max_length(50))]
    journal_abbreviation: String,
    #[validate(max_length(2000))]
    journal_description: Option<String>,
    #[validate(required, max_length(255))]
    platform_name: String,
    #[validate(max_length(255))]
    platform_tagline: Option<String>,
    #[validate(max_length(2000))]
    platform_description: Option<String>,
    #[validate(email, max_length(255))]
    platform_admin_email: Option<String>,
}

pub async fn show() -> laravel::Result<Response> {
    if installed().await? {
        return Ok(Redirect::to("/").into_response());
    }
    Ok(inertia::render("Install", props! {}).into_response())
}

pub async fn store(Valid(input): Valid<Installation>) -> laravel::Result<Redirect> {
    if installed().await? {
        return Ok(Redirect::to("/"));
    }

    let created = db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let claimed = db::table("platform_settings")
            .insert_or_ignore(values! {
                id: 1_i64,
                platform_name: &input.platform_name,
                platform_tagline: input.platform_tagline.as_deref(),
                platform_description: input.platform_description.as_deref(),
                admin_email: input.platform_admin_email.as_deref().or(Some(input.email.as_str())),
                created_at: now, updated_at: now,
            })
            .await?;
        if claimed == 0 {
            return Ok(false);
        }

        let user = create!(User {
            name: format!("{} {}", input.firstname, input.lastname),
            firstname: input.firstname.as_str(),
            lastname: input.lastname.as_str(),
            username: input.username.as_str(),
            email: input.email.as_str(),
            email_verified_at: now,
            password: &input.password,
            role: "super_admin",
        })
        .await?;
        let institution = db::table("institutions")
            .insert_get_id(
                values! {
                    name: &input.institution_name,
                    slug: slug_of(&input.institution_name, "institution"),
                    abbreviation: input.institution_abbreviation.as_deref(),
                    contact_email: input.institution_contact_email.as_deref(),
                    address: input.institution_address.as_deref(),
                    created_at: now, updated_at: now,
                },
                "id",
            )
            .await?;
        let journal = db::table("journals")
            .insert_get_id(
                values! {
                    institution_id: institution,
                    name: &input.journal_name,
                    slug: slug_of(&input.journal_name, "journal"),
                    abbreviation: &input.journal_abbreviation,
                    description: input.journal_description.as_deref(),
                    created_at: now, updated_at: now,
                },
                "id",
            )
            .await?;
        db::table("journal_user")
            .insert(values! {
                journal_id: journal, user_id: user.id, role: "managing_editor",
                assigned_at: now, created_at: now, updated_at: now,
            })
            .await?;
        Ok(true)
    })
    .await?;

    Ok(Redirect::to(if created { "/login" } else { "/" }))
}

async fn installed() -> laravel::Result<bool> {
    Ok(db::table("platform_settings")
        .filter(col("id").eq(1_i64))
        .exists()
        .await?)
}

fn slug_of(name: &str, fallback: &str) -> String {
    let slug = name.slug();
    if slug.is_empty() { fallback.to_owned() } else { slug }
}
