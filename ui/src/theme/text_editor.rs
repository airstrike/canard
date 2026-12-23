//! Where several lines are written.

use iced::widget::text_editor::{Status, Style};
use iced::{Border, Color};

use crate::{Theme, theme};

/// The composer's text. Its surface belongs to the box around it.
pub fn message(theme: &Theme, _status: Status) -> Style {
    Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        placeholder: theme.muted.foreground.alpha(0.8).into(),
        value: theme.neutral.foreground.into(),
        selection: theme::selection(theme).into(),
    }
}
