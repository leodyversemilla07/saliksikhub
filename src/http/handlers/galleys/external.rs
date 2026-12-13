use laravel::db::{self, col, values};
use laravel::http::{IntoResponse, Response};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use url::Url;

use super::{editorial, next_sequence, publication_versions, version_galley};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Link {
    #[validate(required, max_length(50))]
    label: String,
    #[validate(required, max_length(2048))]
    remote_url: String,
    #[validate(
        required,
        one_of(
            "application/pdf",
            "text/html",
            "application/xhtml+xml",
            "application/xml",
            "application/epub+zip",
            "application/x-mobipocket-ebook",
        )
    )]
    mime_type: String,
}

pub async fn store(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<Link>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let url = validated(&form)?;
    db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let locale = publication_versions::galley_draft(journal.id, id, version)
            .value::<String>("language")
            .await?
            .or_abort(404)?;
        let sequence = next_sequence(version).await?;
        let now = laravel::now().timestamp();
        db::table("galleys")
            .insert(values! {
                publication_id: version, label: form.label.trim(), locale: locale, mime_type: &form.mime_type,
                remote_url: url.as_str(), sequence: sequence, created_at: now, updated_at: now,
            })
            .await?;
        Ok(())
    })
    .await?;
    Ok(redirect!(publication_versions::index, id))
}

pub async fn update(
    user: Authenticated<User>,
    Params((id, version, galley)): Params<(i64, i64, i64)>,
    form: ValidRequest<Link>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let url = validated(&form)?;
    db::transaction(async |_| {
        publication_versions::lock_draft(journal.id, id, version).await?;
        let target = version_galley(version, galley).filter(col("remote_url").is_not_null());
        let (label, mime, prior): (String, String, String) = target
            .clone()
            .select(["label", "mime_type", "remote_url"])
            .first()
            .await?
            .or_abort(404)?;
        if label != form.label.trim() || mime != form.mime_type || prior != url.as_str() {
            target
                .update(values! {
                    label: form.label.trim(), mime_type: &form.mime_type, remote_url: url.as_str(),
                    is_approved: false, updated_at: laravel::now().timestamp(),
                })
                .await?;
        }
        Ok(())
    })
    .await?;
    Ok(redirect!(publication_versions::index, id))
}

pub(super) fn url(input: &str) -> Option<Url> {
    if input.len() > 2048 || input.chars().any(|character| character.is_control()) {
        return None;
    }
    let (scheme, _) = input.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let url = Url::parse(input).ok()?;
    (url.scheme() == "https"
        && url.as_str().len() <= 2048
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(super) fn redirect_input(input: &str) -> laravel::Result<Response> {
    let url = url(input).or_abort(404)?;
    let mut response = Redirect::to(url.as_str()).into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().expect("valid header"));
    response
        .headers_mut()
        .insert("referrer-policy", "no-referrer".parse().expect("valid header"));
    Ok(response)
}

fn validated(form: &Link) -> laravel::Result<Url> {
    if form.label.trim().is_empty() {
        laravel::validation::invalid!(label => "Enter a label for the galley.");
    }
    let Some(url) = url(form.remote_url.trim()) else {
        laravel::validation::invalid!(remote_url => "Enter an absolute HTTPS URL without a username or password.");
    };
    Ok(url)
}
