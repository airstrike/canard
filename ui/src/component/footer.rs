//! The account and conversation controls at the bottom of the window.

use super::{View, column, container, divider};
use crate::{Element, Fill, layout, padding, theme};

/// Both halves of the compact footer use the same opaque surface and the
/// same line as the sidebar divider.
pub(super) fn footer<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
) -> Element<'a, Message> {
    container(column![divider::sidebar(), content].width(Fill))
        .width(Fill)
        .style(theme::container::footer)
        .into()
}

/// The pane divider is translucent. Continue it over the same opaque surface
/// as the footer's top rule, including their one-pixel intersection.
pub(super) fn divider<'a, Message: 'a>() -> Element<'a, Message> {
    let foot = container(divider::panes())
        .height(theme::compact_dock() + 1.0)
        .style(theme::container::footer);
    column![divider::panes(), foot].width(1).height(Fill).into()
}

/// The standard layout has separate, inset cards. Keep the same child index
/// as in the compact footer so the editor keeps focus across layout changes.
pub(super) fn card<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Element<'a, Message> {
    container(column![layout::space().height(0), content].width(Fill))
        .width(Fill)
        .padding(padding::all(theme::MARGIN).top(0))
        .into()
}
