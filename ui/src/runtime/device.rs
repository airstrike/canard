//! What the device is set to.

use iced::{Subscription, Task, system, theme};

use crate::theme::scheme::Mode;

/// Whether it is set to light or dark, if it says so.
pub fn mode() -> Task<Option<Mode>> {
    system::theme().map(translate)
}

/// Hear of it when it changes between light and dark.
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
