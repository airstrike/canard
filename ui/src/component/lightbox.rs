//! Shows a single picture large, over the rest of the window.

use iced::widget::image;
use iced::widget::image::Handle;
use iced::widget::{mouse_area, opaque};
use icedcn::widget::dialog;

use super::layer::above;
use super::thumbnail::{Pixels, fit};
use super::{View, button, column, container};
use crate::{Center, Element, Fill, Widget, layout, theme};

/// The space between the picture and the edges of the window.
const MARGIN: f32 = 48.0;
/// The space for the button below the picture.
const FOOT: f32 = 50.0;

/// Higher than any window. The dialog is as high as its content but never
/// higher than the window, so this makes it fill the window.
const TALLEST: f32 = 100_000.0;

/// The picture to show.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub handle: &'a Handle,
    pub pixels: Pixels,
}

/// Show a `picture` over `base`, if there is one. `on_close` is published for a
/// press beside the picture, the button in the corner and the Escape key.
/// `on_browse` is published by the "Open in Browser" button.
pub fn lightbox<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    picture: Option<Picture<'a>>,
    on_close: Message,
    on_browse: Message,
) -> Element<'a, Message> {
    let is_open = picture.is_some();
    let dismissed = on_close.clone();
    let content = move |_: &dialog::Handle| -> View<'a, Message> {
        let Some(Picture { handle, pixels }) = picture else {
            return View::from(layout::space().boxed());
        };
        let on_close = on_close.clone();
        let on_browse = on_browse.clone();
        let view = layout::responsive(move |window| -> Element<'a, Message> {
            let room = (
                (window.width - 2.0 * MARGIN).max(1.0),
                (window.height - 2.0 * MARGIN - FOOT).max(1.0),
            );
            let (width, height) = fit(pixels, room);
            let picture = image(handle.clone())
                .width(width)
                .height(height)
                .border_radius(theme::RADIUS);
            let browse = button::small("Open in Browser").on_press(on_browse.clone());
            let content = column![
                opaque(picture).boxed(),
                container(browse).height(FOOT).padding([16, 0, 0, 0]),
            ]
            .align_x(Center);
            let beside = mouse_area(layout::space().width(Fill).height(Fill));
            layout::stack![
                beside.on_press(on_close.clone()).boxed(),
                Element::from(layout::center(content)),
            ]
            .width(Fill)
            .height(Fill)
            .boxed()
        });
        container(view.boxed()).width(Fill).height(TALLEST).into()
    };
    let dialog = dialog::dialog(|_| container(layout::space().boxed()), content)
        .open(is_open)
        .on_open_change(move |_| dismissed.clone())
        .max_width(f32::INFINITY)
        .margin(0.0)
        .padding(0)
        .style(theme::container::clear);
    layout::stack![base, above(dialog).boxed()]
        .width(Fill)
        .height(Fill)
        .boxed()
}
