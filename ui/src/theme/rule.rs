//! Lines between things.

use iced::widget::rule::{FillMode, Style};
use icedcn::Color;

use crate::Theme;

/// Between parts of the page.
pub fn page(theme: &Theme) -> Style {
    line(theme.neutral.border)
}

/// Above what is new.
pub fn news(theme: &Theme) -> Style {
    line(theme.destructive.base)
}

/// Around the sidebar.
pub fn sidebar(theme: &Theme) -> Style {
    line(theme.sidebar.border)
}

/// Along the edge of the panel that holds the panes.
pub fn panel(theme: &Theme) -> Style {
    line(theme.card.border)
}

/// Within a card, and beside a quote.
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
