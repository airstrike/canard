//! A vertical scrolling viewport.

use icedcn::widget::scrollable::Scrollable;

/// Scroll `content` vertically behind a bar that shows while the pointer is
/// over it. Give it a height.
pub fn scroll_area<'a, Message, W>(content: W) -> Scrollable<'a, Message, W> {
    icedcn::widget::scroll_area(content)
}
