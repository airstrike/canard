//! Shows the pictures of one message over the rest of the window.

use iced::keyboard::{self, key::Named};
use iced::widget::image;
use iced::widget::image::Handle;
use iced::{Event, Left, Right, Size};
use icedcn::widget::dialog;
use icedcn::widget::spinner::spinner;

use super::layer::top;
use super::listener::listener;
use super::thumbnail::{Pixels, fit};
use super::tooltip::{Side, tooltip};
use super::{View, button, column, container, text};
use crate::interaction::{mouse_area, opaque};
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The space between the picture and the edges of the window.
const MARGIN: f32 = 48.0;
/// The space for the button below the picture.
const FOOT: f32 = 50.0;

/// Higher than any window. The dialog is as high as its content but never
/// higher than the window, so this makes it fill the window.
const TALLEST: f32 = 100_000.0;

/// Keep the viewer open and navigable even when there is no thumbnail.
#[derive(Clone, Copy)]
pub enum Picture<'a> {
    Image { handle: &'a Handle, pixels: Pixels },
    Loading,
    Failed,
}

/// The available actions for the current picture. Drafts have no browser link.
pub struct Actions<Message> {
    pub previous: Option<Message>,
    pub next: Option<Message>,
    pub browse: Option<Message>,
}

/// Show a `picture` over `base`, if there is one. Click the backdrop or
/// corner button, or press Escape, to publish `on_close`.
pub fn lightbox<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    picture: Option<Picture<'a>>,
    on_close: Message,
    actions: Actions<Message>,
) -> Element<'a, Message> {
    let dismissed = on_close.clone();
    let content = move |_: &dialog::Handle| -> View<'a, Message> {
        let Some(picture) = picture else {
            return layout::space().into();
        };
        let browse = actions.browse.clone();
        let view = layout::responsive(move |window| -> Element<'a, Message> {
            picture.view(window, browse.clone())
        });
        let arrow = |icon, align, label: &'static str, message| -> View<'a, Message> {
            let button = button::icon(icon)
                .style(theme::button::floating)
                .on_press(message);
            layout::center_y(tooltip(button, Side::Bottom, label))
                .width(Fill)
                .align_x(align)
                .padding(padding::horizontal((MARGIN - button::ICON) / 2.0))
                .into()
        };
        let previous = actions.previous.clone();
        let next = actions.next.clone();
        let left = previous
            .clone()
            .map(|message| arrow(icon::chevron_left(), Left, "Previous image", message));
        let right = next
            .clone()
            .map(|message| arrow(icon::chevron_right(), Right, "Next image", message));
        let beside = mouse_area(layout::space().width(Fill).height(Fill));
        let panel = layout::stack![beside.on_press(on_close.clone()), view]
            .extend(left)
            .extend(right)
            .width(Fill)
            .height(Fill);
        let panel = listener(panel.into(), move |event, _| {
            let Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                modifiers,
                ..
            }) = event
            else {
                return None;
            };
            match key {
                Named::ArrowLeft if modifiers.is_empty() => previous.clone(),
                Named::ArrowRight if modifiers.is_empty() => next.clone(),
                _ => None,
            }
        });
        container(panel.boxed()).width(Fill).height(TALLEST).into()
    };
    let dialog = layout::dialog(|_| container(layout::space()), content)
        .open(picture.is_some())
        .on_open_change(move |_| dismissed.clone())
        .max_width(f32::INFINITY)
        .margin(0.0)
        .padding(0)
        .style(theme::container::clear);
    layout::stack![base, top(dialog).boxed()]
        .width(Fill)
        .height(Fill)
        .into()
}

impl<'a> Picture<'a> {
    fn view<Message: Clone + 'static>(
        self,
        window: Size,
        browse: Option<Message>,
    ) -> Element<'a, Message> {
        let footer = browse.map(|open| {
            let button = button::small("Open in Browser")
                .style(theme::button::floating)
                .on_press(open);
            container(button).height(FOOT).padding([16, 0, 0, 0]).into()
        });
        let picture: View<'a, Message> = match self {
            Picture::Image { handle, pixels } => {
                let foot = if footer.is_some() { FOOT } else { 0.0 };
                let room = (
                    (window.width - 2.0 * MARGIN).max(1.0),
                    (window.height - 2.0 * MARGIN - foot).max(1.0),
                );
                let (width, height) = fit(pixels, room);
                image(handle.clone())
                    .width(width)
                    .height(height)
                    .border_radius(theme::RADIUS)
                    .into()
            }
            Picture::Loading => spinner().size(24.0).into(),
            Picture::Failed => container(text::body("Couldn't load image"))
                .style(theme::container::floating)
                .padding(12)
                .into(),
        };
        let content = column![opaque(picture)].extend(footer).align_x(Center);
        layout::center(content).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::Modifiers;

    const WINDOW: (f32, f32) = (800.0, 600.0);

    #[test]
    fn the_chevrons_and_plain_arrow_keys_request_the_same_pictures() {
        let handle = Handle::from_rgba(2, 2, vec![255; 16]);
        let picture = Picture::Image {
            handle: &handle,
            pixels: (1600, 1200),
        };
        let actions = Actions {
            previous: Some("previous"),
            next: Some("next"),
            browse: Some("browse"),
        };
        let base = text::body("behind").into();
        let mut ui = testing::view(lightbox(base, Some(picture), "close", actions), WINDOW);
        testing::wait(&mut ui);
        ui.tap_key(Named::ArrowLeft);
        ui.tap_key(Named::ArrowRight);
        ui.simulate([testing::press_named(Modifiers::SHIFT, Named::ArrowRight)]);
        for (icon, x) in [("chevron_left", 24.0), ("chevron_right", 776.0)] {
            let bounds = ui.click(testing::symbol(icon)).unwrap().bounds();
            assert!((bounds.center_x() - x).abs() < 2.0);
            assert!((bounds.center_y() - 300.0).abs() < 2.0);
        }
        ui.click("Open in Browser").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["previous", "next", "previous", "next", "browse"]
        );
    }

    #[test]
    fn only_the_open_dialog_handles_arrows_even_at_an_end_or_without_an_image() {
        for picture in [Some(Picture::Loading), Some(Picture::Failed), None] {
            let base = listener(text::body("behind").into(), |event, _| {
                matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { .. }))
                    .then_some("behind")
            });
            let actions = Actions {
                previous: None,
                next: Some("next"),
                browse: None,
            };
            let viewer = lightbox(base.boxed(), picture, "close", actions);
            let mut ui = testing::view(viewer, WINDOW);
            testing::wait(&mut ui);
            assert!(ui.find("Open in Browser").is_err());
            assert!(ui.find(testing::symbol("chevron_left")).is_err());
            ui.tap_key(Named::ArrowLeft);
            ui.tap_key(Named::ArrowRight);
            if picture.is_some() {
                assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["next"]);
            } else {
                assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["behind", "behind"]);
            }
        }
    }
}
