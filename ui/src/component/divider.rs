//! Dividers between parts of the interface.

use iced::widget::rule;

use super::{View, container, row, text};
use crate::{Center, Element, Fill, Widget, theme};

/// A horizontal divider on a page.
pub fn page<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::page).boxed()
}

/// The divider above the first new message.
pub fn unread<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::unread).boxed()
}

/// A horizontal divider in the sidebar.
pub fn sidebar<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::sidebar).boxed()
}

/// The line along the top of the panel that holds the sidebar and the
/// conversation. It has the color of the panel's rounded corner.
pub fn panel<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::panel).boxed()
}

/// A vertical divider between two parts of a dialog, in the same color.
pub fn panel_side<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::panel).boxed()
}

/// A vertical divider between two panes, such as the sidebar and the
/// conversation.
pub fn panes<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::sidebar).boxed()
}

/// A horizontal divider on a card.
pub fn card<'a, Message: 'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(theme::rule::strong).boxed()
}

/// A vertical divider on a card, in the same color.
pub fn card_side<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::strong).boxed()
}

/// A divider with text in the middle.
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
