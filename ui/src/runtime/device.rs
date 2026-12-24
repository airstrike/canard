//! The light or dark setting of the operating system.

use iced::{Subscription, Task, system, theme};

use crate::theme::scheme::Mode;

/// Whether the operating system is set to light or dark, or `None` if it
/// doesn't say.
pub fn mode() -> Task<Option<Mode>> {
    system::theme().map(translate)
}

/// Sends the new setting whenever the operating system switches between light
/// and dark.
pub fn mode_changes() -> Subscription<Option<Mode>> {
    system::theme_changes().map(translate)
}

fn translate(mode: theme::Mode) -> Option<Mode> {
    match mode {
        theme::Mode::Light => Some(Mode::Light),
        theme::Mode::Dark => Some(Mode::Dark),
        theme::Mode::None => None,
    }
}
