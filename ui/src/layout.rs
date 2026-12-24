//! Containers that arrange other widgets. Only components use these.

pub(crate) use icedcn::widget::{center, hover, stack};
use icedcn::{Bottom, Right};

pub(crate) use iced::widget::{responsive, space};

use crate::Fill;
use crate::component::Container;

/// Center `content` horizontally.
pub(crate) fn center_x<W>(content: W) -> Container<W> {
    Container::new(content).center_x(Fill)
}

/// Center `content` vertically.
pub(crate) fn center_y<W>(content: W) -> Container<W> {
    Container::new(content).center_y(Fill)
}

/// Align `content` to the right.
pub(crate) fn right<W>(content: W) -> Container<W> {
    Container::new(content).width(Fill).align_x(Right)
}

/// Align `content` to the bottom.
pub(crate) fn bottom<W>(content: W) -> Container<W> {
    Container::new(content).height(Fill).align_y(Bottom)
}
