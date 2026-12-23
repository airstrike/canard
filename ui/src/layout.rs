//! Containers that arrange other widgets. Only components use these.

pub(crate) use icedcn::widget::center;
use icedcn::{Bottom, Right};

pub(crate) use iced::widget::{hover, responsive, space, stack};

use crate::Fill;
use crate::component::Container;

/// Put `content` in the middle between both sides.
pub(crate) fn center_x<W>(content: W) -> Container<W> {
    Container::new(content).center_x(Fill)
}

/// Put `content` halfway down.
pub(crate) fn center_y<W>(content: W) -> Container<W> {
    Container::new(content).center_y(Fill)
}

/// Put `content` at the right side.
pub(crate) fn right<W>(content: W) -> Container<W> {
    Container::new(content).width(Fill).align_x(Right)
}

/// Put `content` at the bottom.
pub(crate) fn bottom<W>(content: W) -> Container<W> {
    Container::new(content).height(Fill).align_y(Bottom)
}
