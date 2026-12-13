use laravel::db::{self, values};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidRequest;

use super::{galley_draft, index, lock_draft};
use crate::{http::handlers::editorial, models::User};

#[laravel::input]
#[validate(authenticated)]
pub struct AccessSettings {
    #[validate(required, one_of("open", "subscription", "restricted", "embargo"))]
    access_status: String,
    embargo_date: Option<Date>,
}

pub async fn update(
    user: Authenticated<User>,
    Params((id, version)): Params<(i64, i64)>,
    form: ValidRequest<AccessSettings>,
) -> laravel::Result<Redirect> {
    let journal = editorial::editing_journal(&user, form.request()).await?;
    let embargo = if form.access_status == "embargo" {
        let Some(date) = form.embargo_date else {
            laravel::validation::invalid!(embargo_date => "Enter the date full text becomes open access.");
        };
        Some(date)
    } else {
        None
    };
    db::transaction(async |_| {
        lock_draft(journal.id, id, version).await?;
        galley_draft(journal.id, id, version)
            .update(values! {
                access_status: &form.access_status, embargo_date: embargo, updated_at: laravel::now().timestamp(),
            })
            .await?;
        Ok(())
    })
    .await?;
    Ok(redirect!(index, id))
}
