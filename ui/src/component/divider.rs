//! Lines between things.

use iced::widget::rule;

use super::{View, container, row, text};
use crate::{Center, Element, Fill, Widget, theme};

/// A line across the page.
pub fn page<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::page).boxed()
}

/// The line above what is new.
pub fn news<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::news).boxed()
}

/// A line across the sidebar.
pub fn sidebar<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::sidebar).boxed()
}

/// The line along the top of the panel with the panes, as around its corner.
pub fn panel<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::panel).boxed()
}

/// The same line between two panes of a dialog.
pub fn panel_side<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::panel).boxed()
}

/// A line between two panes.
pub fn panes<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::sidebar).boxed()
}

/// A line across a card.
pub fn card<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::strong).boxed()
}

/// The same line between two parts of a row on a card.
pub fn card_side<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::strong).boxed()
}

/// A line interrupted by words in its middle.
pub(super) fn labeled<'a, Message: 'a>(
    line: fn() -> Element<'a, Message>,
    words: text::Text<'a>,
) -> View<'a, Message> {
    row![
        container(line()).width(Fill),
        words,
        container(line()).width(Fill)
    ]
    .spacing(theme::MARGIN)
    .align_y(Center)
    .width(Fill)
    .into()
}
