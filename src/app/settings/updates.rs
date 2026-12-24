//! Updates of the app: the button beside the settings button, and the rows on
//! the settings page about the app.

use std::borrow::Cow;

use ui::Element;
use ui::component::{self, button, settings};

use super::{Row, row};
use crate::update;
use crate::update::installation::Obstacle;
use crate::update::{Asker, Offer, Progress, Refusal};

const WORDS: &str = "updates version download restart notify";
const FAILED: &str = "Couldn\u{2019}t download the update.";
const LEAVING: &str = "Restarting once your messages and files are sent\u{2026}";

/// The button or progress indicator for a new version, beside the settings
/// button. `None` if there is nothing to show.
pub fn mark(state: &update::State) -> Option<Element<'_, update::Message>> {
    if !state.is_announced() {
        return None;
    }
    Some(match state.progress() {
        Progress::Available { offer, has_failed } => {
            let words = match offer {
                _ if *has_failed => format!("{FAILED} Click to retry."),
                Offer::Package(package) => format!("Update to Canard {}", package.version()),
                Offer::Page(version) => format!("Download Canard {version} from the website"),
            };
            component::update::button(words, update::Message::Get)
        }
        Progress::Downloading { package, percent } => {
            let words = format!("Downloading Canard {}", package.version());
            component::update::progress(words, *percent)
        }
        Progress::Ready { refusal, .. } => {
            let words = refusal.map_or("Restart Canard to update", refused);
            component::update::button(words, update::Message::Restart)
        }
        Progress::Leaving(_) => component::update::progress(LEAVING, 100),
        Progress::Unknown
        | Progress::Checking(_)
        | Progress::Failed
        | Progress::Latest
        | Progress::Left => return None,
    })
}

/// The rows about updates. If the app can't update itself, a single row says
/// what to do instead.
pub(super) fn rows(state: &update::State) -> Vec<Row<'_, update::Message>> {
    let updates = settings::setting("Updates");
    if let Some(obstacle) = state.obstacle() {
        return vec![row(WORDS, updates.description(advice(obstacle)))];
    }
    let updates = updates.description(words(state.progress()));
    let updates = match state.progress() {
        Progress::Unknown | Progress::Latest | Progress::Failed => {
            let check = button::small("Check for Updates");
            updates.control(check.on_press(update::Message::Check(Asker::Person)))
        }
        Progress::Available { offer, .. } => {
            let get = button::small(match offer {
                Offer::Package(_) => "Download and Restart",
                Offer::Page(_) => "Download",
            });
            updates.control(get.on_press(update::Message::Get))
        }
        Progress::Ready { .. } => {
            let restart = button::small("Restart to Update");
            updates.control(restart.on_press(update::Message::Restart))
        }
        Progress::Checking(_)
        | Progress::Downloading { .. }
        | Progress::Leaving(_)
        | Progress::Left => updates,
    };
    let notify = settings::setting("Notify me about new versions")
        .control(settings::switch(state.notifies(), update::Message::Notify));
    vec![row(WORDS, updates), row(WORDS, notify)]
}

/// What the user can do if the app can't update itself.
fn advice(obstacle: Obstacle) -> &'static str {
    match obstacle {
        Obstacle::Unmanaged => "Get updates from the same place you got Canard.",
        Obstacle::Misplaced => "Move Canard to the Applications folder and open it from there.",
        Obstacle::Locked => {
            "Move Canard to a folder you own or download the latest version manually."
        }
    }
}

/// Why the app did not restart for the update.
fn refused(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Drafts => "Couldn\u{2019}t save your drafts. Restart canceled.",
        Refusal::Launch => "Couldn\u{2019}t restart Canard to update.",
    }
}

/// The progress of an update as text.
fn words(progress: &Progress) -> Cow<'static, str> {
    match progress {
        Progress::Unknown | Progress::Left => "".into(),
        Progress::Checking(_) => "Checking for updates\u{2026}".into(),
        Progress::Latest => "You\u{2019}re up to date.".into(),
        Progress::Failed => "Couldn\u{2019}t check for updates.".into(),
        Progress::Available {
            has_failed: true, ..
        } => FAILED.into(),
        Progress::Available { offer, .. } => match offer {
            Offer::Package(package) => format!(
                "Canard {} is available. You\u{2019}ll keep your drafts.",
                package.version()
            ),
            Offer::Page(version) => format!("Canard {version} is available."),
        }
        .into(),
        Progress::Downloading { package, .. } => {
            format!("Downloading version {}\u{2026}", package.version()).into()
        }
        Progress::Ready {
            release,
            refusal: None,
        } => format!(
            "Version {} is ready. Restart Canard to update.",
            release.version()
        )
        .into(),
        Progress::Ready {
            refusal: Some(refusal),
            ..
        } => refused(*refusal).into(),
        Progress::Leaving(_) => LEAVING.into(),
    }
}
