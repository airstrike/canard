//! The pictures below a message, at a small size.

use std::borrow::Cow;

use iced::widget::image;
use iced::widget::image::Handle;
use icedcn::Top;
use icedcn::widget::aspect_ratio;

use super::forum::Corners;
use super::{Tone, View, button, container, row, skeleton, text};
use crate::{ContentFit, Element, Fill, Shrink, Widget, theme};

/// The original size of a picture, in pixels.
pub type Pixels = (u32, u32);

/// How much space a picture gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// The message has only this picture.
    Alone,
    /// The message has several pictures.
    Shared,
}

impl Room {
    fn size(self) -> (f32, f32) {
        match self {
            Self::Alone => (400.0, 300.0),
            Self::Shared => (300.0, 200.0),
        }
    }
}

/// The size to draw a picture at. It fits into the `room` and is never larger
/// than the original.
pub(super) fn fit((width, height): Pixels, room: (f32, f32)) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (room.0 / width).min(room.1 / height).min(1.0);
    ((width * scale).max(1.0), (height * scale).max(1.0))
}

/// A picture that opens when it is pressed.
pub fn thumbnail<'a, Message: Clone + 'static>(
    picture: &'a Handle,
    pixels: Pixels,
    room: Room,
    on_press: Message,
) -> Element<'a, Message> {
    let (width, height) = fit(pixels, room.size());
    let picture = image(picture.clone())
        .width(Fill)
        .height(Fill)
        .content_fit(ContentFit::Cover)
        .border_radius(theme::RADIUS);
    let picture = aspect_ratio(Element::from(picture.boxed()), width / height).width(width);
    button::bare(View::from(picture)).on_press(on_press).into()
}

/// A placeholder for a picture that is still loading. If its size isn't known,
/// the placeholder has a typical one.
pub fn placeholder<'a, Message: 'a>(pixels: Option<Pixels>, room: Room) -> Element<'a, Message> {
    let (width, height) = pixels.map_or_else(
        || {
            let (width, height) = room.size();
            (width * 0.75, height * 0.75)
        },
        |pixels| fit(pixels, room.size()),
    );
    let place = View::from(skeleton().width(Fill).height(Fill).radius(theme::RADIUS));
    aspect_ratio(place, width / height).width(width).into()
}

/// The name of a picture that can't be shown, as a link to the file.
pub fn missing<'a, Message: Clone + 'static>(
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Element<'a, Message> {
    let name: Cow<'a, str> = name.into();
    button::bare(text::body(name).style(Tone::Accent))
        .on_press(on_press)
        .into()
}

/// Lay out the pictures of a message side by side. They wrap to the next row.
pub fn gallery<'a, Message: 'a>(pictures: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let pictures = row(pictures).spacing(theme::MARGIN).align_y(Top).wrap();
    container(pictures).padding([4, 0]).into()
}

/// A picture that fills its part of a [`cover`](super::forum::cover). What
/// doesn't fit is cropped.
pub fn tile<'a, Message: 'a>(
    picture: Option<&'a Handle>,
    corners: Corners,
) -> Element<'a, Message> {
    match picture {
        Some(picture) => image(picture.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .border_radius(corners.0)
            .boxed(),
        None => skeleton().width(Fill).height(Fill).radius(corners.0).into(),
    }
}

/// A picture on a card, cropped to a square.
pub fn square<'a, Message: 'a>(picture: Option<&'a Handle>, side: f32) -> Element<'a, Message> {
    match picture {
        Some(picture) => image(picture.clone())
            .width(side)
            .height(side)
            .content_fit(ContentFit::Cover)
            .border_radius(theme::RADIUS)
            .boxed(),
        None => container(skeleton().width(Fill).height(side).radius(theme::RADIUS))
            .width(side)
            .height(Shrink)
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_keep_their_shape_and_are_never_enlarged() {
        let room = Room::Alone.size();
        for (pixels, size) in [
            ((1600, 1200), (400.0, 300.0)),
            ((1600, 400), (400.0, 100.0)),
            ((300, 2400), (37.5, 300.0)),
            ((12, 12), (12.0, 12.0)),
            ((400, 300), (400.0, 300.0)),
            ((40_000, 1), (400.0, 1.0)),
            ((0, 0), (1.0, 1.0)),
        ] {
            assert_eq!(fit(pixels, room), size, "{pixels:?}");
        }
    }
}
