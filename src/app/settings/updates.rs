//! New versions of the app, below what the page about it says.

use std::borrow::Cow;

use ui::component::{button, settings};

use super::{Row, row};
use crate::update;
use crate::update::installation::Obstacle;
use crate::update::{Asker, Failure, Progress, Refusal};

const WORDS: &str = "updates version download restart automatic";

/// The rows about updates. Where the app can't be updated, one says what to do
/// instead.
pub(super) fn rows(state: &update::State) -> Vec<Row<'_, update::Message>> {
    let updates = settings::setting("Updates");
    if let Some(obstacle) = state.obstacle() {
        return vec![row(WORDS, updates.description(advice(obstacle)))];
    }
    let updates = updates.description(words(state.progress()));
    let updates = match state.progress() {
        Progress::Unknown | Progress::Latest | Progress::Failed(_) => {
            let look = button::small("Check for Updates");
            updates.control(look.on_press(update::Message::Look(Asker::Person)))
        }
        Progress::Ready { .. } => {
            let restart = button::small("Restart to Update");
            updates.control(restart.on_press(update::Message::Restart))
        }
        Progress::Looking(_)
        | Progress::Downloading { .. }
        | Progress::Leaving(_)
        | Progress::Left => updates,
    };
    let automatic = settings::setting("Automatically check for and download updates")
        .description("Restart Canard to update. You\u{2019}ll keep your drafts.")
        .control(settings::switch(
            state.is_automatic(),
            update::Message::Automatic,
        ));
    vec![row(WORDS, updates), row(WORDS, automatic)]
}

/// What to do where the app can't be updated.
fn advice(obstacle: Obstacle) -> &'static str {
    match obstacle {
        Obstacle::Unmanaged => "Get updates from the same place you got Canard.",
        Obstacle::Misplaced => "Move Canard to the Applications folder and open it from there.",
        Obstacle::Locked => {
            "Move Canard to a folder you own or download the latest version manually."
        }
    }
}

/// How far an update is.
fn words(progress: &Progress) -> Cow<'static, str> {
    match progress {
        Progress::Unknown | Progress::Left => "".into(),
        Progress::Looking(_) => "Checking for updates\u{2026}".into(),
        Progress::Downloading { version, .. } => {
            format!("Downloading version {version}\u{2026}").into()
        }
        Progress::Latest => "You\u{2019}re up to date.".into(),
        Progress::Failed(Failure::Look) => "Couldn\u{2019}t check for updates.".into(),
        Progress::Failed(Failure::Download) => "Couldn\u{2019}t download the update.".into(),
        Progress::Ready {
            release,
            refusal: None,
        } => format!(
            "Version {} is ready. Restart Canard to update.",
            release.version()
        )
        .into(),
        Progress::Ready {
            refusal: Some(Refusal::Drafts),
            ..
        } => "Couldn\u{2019}t save your drafts. Restart canceled.".into(),
        Progress::Ready {
            refusal: Some(Refusal::Launch),
            ..
        } => "Couldn\u{2019}t restart Canard to update.".into(),
        Progress::Leaving(_) => "Restarting once your messages and files are sent\u{2026}".into(),
    }
}
