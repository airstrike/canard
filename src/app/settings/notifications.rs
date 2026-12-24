//! The settings page for the notifications on this computer.

use ui::component::settings;

use super::{Row, row};
use crate::notification;
use crate::notification::delivery::HAS_BADGE;
use crate::notification::setting::Change;

/// The rows of the page.
pub(super) fn rows(state: &notification::State) -> Vec<Row<'_, Change>> {
    let chosen = state.settings;
    let trouble = state.delivery.trouble();
    let words = trouble.filter(|_| chosen.is_on).map_or("", |it| it.words());
    let mut rows = vec![
        row(
            "desktop notifications on off enable",
            settings::setting("Desktop Notifications")
                .description(words)
                .control(settings::switch(chosen.is_on, Change::On)),
        ),
        row(
            "sound play noise",
            settings::setting("Sound").control(settings::switch(chosen.has_sound, Change::Sound)),
        ),
        row(
            "show message text preview privacy",
            settings::setting("Show Message Text")
                .description("Without it, only the organization is shown.")
                .control(settings::switch(chosen.shows_text, Change::Text)),
        ),
    ];
    if HAS_BADGE {
        rows.push(row(
            "dock badge count unread mentions",
            settings::setting("Dock Badge")
                .description("Counts direct messages and mentions.")
                .control(settings::switch(chosen.has_badge, Change::Badge)),
        ));
    }
    rows
}
