//! Line styles.

use iced::widget::rule::{FillMode, Style};
use icedcn::Color;

use crate::Theme;

/// A line across the page, such as the one between two days.
pub fn page(theme: &Theme) -> Style {
    line(theme.neutral.border)
}

/// The red line above the first new message.
pub fn unread(theme: &Theme) -> Style {
    line(theme.destructive.base)
}

/// A line across the sidebar, or between two panes of the window.
pub fn sidebar(theme: &Theme) -> Style {
    line(theme.sidebar.border)
}

/// Resolve the compact dividers against one surface so the window gradient
/// and the footer cannot change their color along the stroke.
pub fn compact(theme: &Theme) -> Style {
    line(theme.sidebar.border.over(theme.sidebar.background))
}

/// The top edge of the panel that holds the panes, and a line between two parts
/// of a dialog.
pub fn panel(theme: &Theme) -> Style {
    line(theme.card.border)
}

/// A line within a card, and the bar beside a quote.
pub fn strong(theme: &Theme) -> Style {
    line(theme.input)
}

fn line(color: Color) -> Style {
    Style {
        color: color.into(),
        radius: 0.into(),
        fill_mode: FillMode::Full,
        snap: true,
    }
}
