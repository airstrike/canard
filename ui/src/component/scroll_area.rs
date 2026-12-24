//! A container that scrolls vertically.

use icedcn::widget::scrollable::Scrollable;

/// Scroll `content` vertically. The scrollbar shows on hover. The result needs
/// a height.
pub fn scroll_area<'a, Message, W>(content: W) -> Scrollable<'a, Message, W> {
    icedcn::widget::scroll_area(content)
}
