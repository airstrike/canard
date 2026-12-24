//! Styles of text fields with several lines.

use iced::widget::text_editor::{Status, Style};
use iced::{Border, Color};

use crate::{Theme, theme};

/// The text of the composer. It is transparent, since the card around it has
/// the background and the border.
pub fn message(theme: &Theme, _status: Status) -> Style {
    Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        placeholder: theme.muted.foreground.alpha(0.8).into(),
        value: theme.neutral.foreground.into(),
        selection: theme::selection(theme).into(),
    }
}
