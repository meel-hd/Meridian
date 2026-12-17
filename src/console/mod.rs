mod inspire;
mod seed_pirateface;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    // The feed only holds the newest 50 items (~20 minutes of churn), so poll well inside that window.
    schedule
        .command("seed:pirateface")
        .every_five_minutes()
        .without_overlapping();
}
