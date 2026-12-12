use laravel::auth::{Auth, EmailVerification};
use laravel::db::{self, values};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

use super::{journals, verification};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Registration {
    #[validate(required, max_length(255))]
    firstname: String,
    #[validate(required, max_length(255))]
    lastname: String,
    #[validate(required, max_length(255), unique(User::username))]
    username: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(max_length(255))]
    affiliation: Option<String>,
    #[validate(max_length(255))]
    country: Option<String>,
    #[validate(max_length(255), unique(User::orcid_id))]
    orcid_id: Option<String>,
    #[validate(required, min_length(8), confirmed)]
    password: Password,
    #[validate(required, one_of("author", "reviewer"))]
    role: String,
    data_collection: Option<bool>,
    notifications: Option<bool>,
    review_requests: Option<bool>,
}

pub async fn show() -> Page {
    inertia::render("Register", props! {})
}

pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    form: laravel::validation::ValidRequest<Registration>,
) -> laravel::Result<Redirect> {
    let journal = journals::current(form.request()).await?;
    let user = db::transaction(async |_| {
        let user = create!(User {
            name: format!("{} {}", form.firstname, form.lastname),
            firstname: form.firstname.as_str(),
            lastname: form.lastname.as_str(),
            username: form.username.as_str(),
            email: form.email.as_str(),
            affiliation: form.affiliation.as_deref(),
            country: form.country.as_deref(),
            orcid_id: form.orcid_id.as_deref(),
            password: &form.password,
            role: form.role.as_str(),
            data_collection: form.data_collection.unwrap_or(false),
            notifications: form.notifications.unwrap_or(true),
            review_requests: form.review_requests.unwrap_or(true),
        })
        .await?;
        if let Some(journal) = &journal {
            let now = laravel::now().timestamp();
            db::table("journal_user")
                .insert(values! {
                    journal_id: journal.id, user_id: user.id, role: user.role.as_str(),
                    assigned_at: now, created_at: now, updated_at: now,
                })
                .await?;
        }
        Ok(user)
    })
    .await?;

    auth.login(&user).await?;
    verification.send_link(&user).await?;
    Ok(redirect!(verification::notice))
}
