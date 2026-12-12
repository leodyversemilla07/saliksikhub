mod doi;
mod fortify_credentials;
mod inspire;

use laravel::schedule::{self, Schedule};

use crate::http::handlers::publication_versions::lifecycle::release_due;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.call(release_due).name("publication-releases").every_minute();
}
