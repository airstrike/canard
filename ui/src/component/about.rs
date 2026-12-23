//! The page about the app: its logo, who made it and where to find it.

use std::borrow::Cow;

use iced::widget::mouse_area;
use icedcn::Weight;

use super::button::{self, Button};
use super::{Tone, View, column, container, mark, text};
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

/// The size of the logo.
const LOGO: f32 = 112.0;
/// The logo with the room beside it for what it says.
const STAGE: f32 = 272.0;

/// The logo, and what it `says` at the moment. Nothing shows that `on_press`
/// is published for it.
pub fn logo<'a, Message: Clone + 'static>(
    says: Option<&'a str>,
    on_press: Message,
) -> Element<'a, Message> {
    let mark: Element<'a, Message> = mark::mark(LOGO, Tone::Title).boxed();
    let mark: Element<'a, Message> =
        layout::center_x(mouse_area(mark).on_press(on_press).boxed()).into();
    let bubble = says.map_or_else(
        || layout::space().boxed(),
        |words| {
            let words = text::role(words, theme::TEXT_BODY, Weight::Semibold, Tone::Inherit);
            container(words)
                .padding([6, 12])
                .style(theme::container::hint)
                .into()
        },
    );
    let bubble: Element<'a, Message> = layout::right(bubble).into();
    let layers = layout::stack![mark, bubble];
    container(layers.boxed()).width(STAGE).into()
}

/// An address to open.
pub fn link<'a, Message: 'a>(address: &'a str) -> Button<'a, Message> {
    button::bare(text::body(address).style(Tone::Accent))
}

/// Lines that belong together.
pub fn group<'a, Message: 'a>(
    lines: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let lines = lines.into_iter().map(View::from);
    column(lines).spacing(2).align_x(Center).into()
}

/// Lay out the `logo`, the `name` of the app with its `version`, and the
/// `groups` below.
pub fn page<'a, Message: 'a>(
    logo: Element<'a, Message>,
    name: &'a str,
    version: impl Into<Cow<'a, str>>,
    groups: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let version: Cow<'a, str> = version.into();
    let title = group([text::display(name).into(), text::small(version).into()]);
    let parts = [logo, title].into_iter().chain(groups).map(View::from);
    let content = column(parts).spacing(20).align_x(Center).width(Fill);
    container(content)
        .padding(padding::vertical(8))
        .width(Fill)
        .into()
}
