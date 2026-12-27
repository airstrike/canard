//! The account and conversation controls at the bottom of the window.

use super::{View, column, container, divider};
use crate::{Element, Fill, layout, padding, theme};

/// Both halves of the compact footer have the same opaque surface and top
/// edge, including where the rail and sidebar meet the conversation.
pub(super) fn footer<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
) -> Element<'a, Message> {
    container(column![divider::panel(), content].width(Fill))
        .width(Fill)
        .style(theme::container::footer)
        .into()
}

/// The standard layout has separate, inset cards. Keep the same child index
/// as in the compact footer so the editor keeps focus across layout changes.
pub(super) fn card<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Element<'a, Message> {
    container(column![layout::space().height(0), content].width(Fill))
        .width(Fill)
        .padding(padding::all(theme::MARGIN).top(0))
        .into()
}
