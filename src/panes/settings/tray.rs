//! The setting that keeps Canard running after its window was closed, on the
//! App page.

use ui::component::settings;

use super::{Row, row};
use crate::tray::{HAS_ICON, Message, State};

/// The row of the setting. Systems on which Canard has no icon have none.
pub(super) fn rows(state: &State) -> Vec<Row<'_, Message>> {
    if !HAS_ICON {
        return Vec::new();
    }
    let setting = settings::setting("Keep Running in Menu Bar")
        .description("Canard stays open when you close its window.")
        .control(settings::switch(state.is_shown(), Message::Show));
    vec![row(
        "window keep running in menu bar tray icon background close quit",
        settings::group("Window", setting.into()),
    )]
}
