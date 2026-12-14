mod doi;
mod fortify_credentials;
mod inspire;
mod sushi;

use laravel::schedule::{self, Schedule};

use crate::counter::prune_session_usage;
use crate::http::handlers::publication_versions::lifecycle::release_due;
use crate::http::handlers::reviews::reminders;
use crate::payments::renewals::charge_due;
use crate::subscriptions::renewal::send_due;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.call(release_due).name("publication-releases").every_minute();
    schedule
        .call(reminders::send_due)
        .name("peer-review-reminders")
        .hourly()
        .without_overlapping();
    schedule
        .call(prune_session_usage)
        .name("counter-session-pruning")
        .daily();
    schedule
        .call(send_due)
        .name("subscription-renewal-notices")
        .hourly()
        .without_overlapping();
    schedule
        .call(charge_due)
        .name("subscription-auto-renewals")
        .hourly()
        .without_overlapping();
}
