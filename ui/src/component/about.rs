//! The About page in the settings: the logo, who made the app and links.

use std::borrow::Cow;

use iced::widget::mouse_area;
use icedcn::Weight;

use super::button::{self, Button};
use super::{Tone, View, column, container, mark, text};
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

/// The size of the logo.
const LOGO: f32 = 112.0;
/// The width of the logo with room at the right for its speech bubble.
const STAGE: f32 = 272.0;

/// The logo, with the text `says` in a speech bubble beside it. Pressing the
/// logo publishes `on_press`, but nothing in the interface hints at that.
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

/// A link that shows its address.
pub fn link<'a, Message: 'a>(address: &'a str) -> Button<'a, Message> {
    button::bare(text::body(address).style(Tone::Accent))
}

/// Centered lines that belong together, such as a label and its link.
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
