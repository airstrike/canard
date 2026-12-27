//! The account and conversation controls at the bottom of the window.

use iced::widget::rule;

use super::{View, column, container};
use crate::{Element, Fill, Widget, layout, padding, theme};

/// Both halves of the compact footer use the same opaque surface and the
/// same line as the sidebar divider.
pub(super) fn footer<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
) -> Element<'a, Message> {
    let top: Element<'a, Message> = rule::horizontal(1).style(theme::rule::compact).boxed();
    container(column![top, content].width(Fill))
        .width(Fill)
        .style(theme::container::footer)
        .into()
}

/// The line from the top of the sidebar through the compact footer.
pub(super) fn divider<'a, Message: 'a>() -> Element<'a, Message> {
    rule::vertical(1).style(theme::rule::compact).boxed()
}

/// The standard layout has separate, inset cards. Keep the same child index
/// as in the compact footer so the editor keeps focus across layout changes.
pub(super) fn card<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Element<'a, Message> {
    container(column![layout::space().height(0), content].width(Fill))
        .width(Fill)
        .padding(padding::all(theme::MARGIN).top(0))
        .into()
}
