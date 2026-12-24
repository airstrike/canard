//! The "People" page, which lists the people that the user can write to.

use std::borrow::Cow;
use std::iter;

use iced::widget::{Id, Text};

use super::tooltip::{Side, tooltip};
use super::{Avatar, Tone, View, button, column, container, divider, entry, glyph, header, row};
use super::{tabs, tag, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Theme, Widget, icon, layout, padding, theme};

/// The id of the search field.
const FIELD: &str = "search people";
/// The height of a row in the list.
pub const ROW: f32 = 62.0;
/// The space to the left and the right of the list.
const INSET: f32 = 24.0;

/// The header of the page, with its `name` and `tabs`. Each tab has a label,
/// whether it is open, and the message it publishes.
pub fn heading<'a, Message: Clone + 'static>(
    name: &'a str,
    tabs: impl IntoIterator<Item = (&'a str, bool, Message)>,
) -> Element<'a, Message> {
    let mark = glyph(icon::users()).size(20.0).tone(Tone::Muted);
    let dot = container(layout::space().width(4).height(4));
    let parts: [View<'a, Message>; 3] = [
        mark.into(),
        text::heading(name).into(),
        dot.style(theme::container::separator_dot).into(),
    ];
    let tabs = View::from(tabs::strip(tabs, theme::HEADER - 1.0));
    let content = row(parts.into_iter().chain([tabs]))
        .spacing(12)
        .align_y(Center)
        .width(Fill);
    let content = container(content).padding(padding::left(theme::MARGIN));
    header::page(content.width(Fill))
}

/// The page below its header: a search field, a `label` with the number of
/// people, and the `list`.
pub fn page<'a, Message: Clone + 'static>(
    query: &'a str,
    on_query: fn(String) -> Message,
    label: String,
    list: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let field = entry::field("Search")
        .id(FIELD)
        .value(query)
        .on_input(on_query)
        .width(Fill)
        .text_size(theme::TEXT_BODY)
        .padding(padding::vertical(9).left(38).right(12));
    let mark = container(glyph(icon::search()).size(16.0).tone(Tone::Muted))
        .padding(padding::left(12))
        .center_y(Fill);
    let field = layout::stack![
        Element::from(container(field).width(Fill)),
        Element::from(mark)
    ]
    .width(Fill)
    .height(40)
    .boxed();
    let top = column![field, text::label(label)].spacing(20).width(Fill);
    let top = container(top)
        .padding(padding::horizontal(INSET).top(12).bottom(12))
        .width(Fill);
    column![top, container(list.into()).width(Fill).height(Fill)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Focus the search field.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    iced::widget::operation::focus(Id::new(FIELD))
}

/// A person in the list.
pub struct Entry<'a, Message> {
    portrait: Avatar<'a>,
    name: Cow<'a, str>,
    detail: Cow<'a, str>,
    is_app: bool,
    on_write: Message,
    on_menu: Message,
}

/// The row of a person, with a `detail` below the name. Pressing the row or its
/// "Message" button publishes `on_write`. The "More" button at the end
/// publishes `on_menu`.
pub fn person<'a, Message>(
    portrait: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
    detail: impl Into<Cow<'a, str>>,
    on_write: Message,
    on_menu: Message,
) -> Entry<'a, Message> {
    Entry {
        portrait,
        name: name.into(),
        detail: detail.into(),
        is_app: false,
        on_write,
        on_menu,
    }
}

impl<'a, Message: Clone + 'static> Entry<'a, Message> {
    /// Whether this is a bot, which shows an "APP" tag.
    pub fn app(mut self, is_app: bool) -> Self {
        self.is_app = is_app;
        self
    }

    fn element(self) -> Element<'a, Message> {
        let name = text::snug(text::name(self.name).style(Tone::Title));
        let tag = self.is_app.then(tag::app);
        let name = row(iter::once(View::from(name)).chain(tag))
            .spacing(6)
            .align_y(Center)
            .width(Fill);
        let words = column![name, text::line(text::label(self.detail))]
            .spacing(1)
            .width(Fill);
        let content = row![
            self.portrait.size(theme::AVATAR_ROW),
            words,
            round(icon::message_circle(), "Message", self.on_write.clone()),
            round(icon::ellipsis(), "More", self.on_menu),
        ]
        .spacing(12)
        .align_y(Center)
        .width(Fill);
        let row = button::row(content)
            .height(ROW - 1.0)
            .style(theme::button::quiet)
            .on_press(self.on_write);
        let line = container(divider::page()).padding(padding::horizontal(theme::MARGIN));
        container(column![line.width(Fill), row].width(Fill))
            .padding(padding::horizontal(INSET - theme::MARGIN))
            .height(ROW)
            .width(Fill)
            .into()
    }
}

super::element!(Entry);

/// A round icon button, with `name` as its tooltip.
fn round<'a, Message: Clone + 'static>(
    mark: Text<'a, Theme>,
    name: &'a str,
    on_press: Message,
) -> Element<'a, Message> {
    let mark = glyph(mark).size(18.0).tone(Tone::Inherit);
    let button = button::square(mark, 36.0).style(theme::button::round);
    tooltip(button.on_press(on_press), Side::Top, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::avatar;
    use iced_test::simulator;

    #[test]
    fn a_person_is_written_to_or_has_a_menu() {
        let person = person(avatar(7, "Ada"), "Ada Lovelace", "Online", "write", "menu");
        let mut ui = simulator(Element::from(person));
        ui.click("Ada Lovelace").unwrap();
        for symbol in ["message_circle", "ellipsis"] {
            ui.click(crate::testing::symbol(symbol)).unwrap();
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["write", "write", "menu"]);
    }

    #[test]
    fn a_tab_is_pressed() {
        let tabs = [("Online", true, 1), ("All", false, 2)];
        let mut ui = simulator(heading("People", tabs));
        ui.click("All").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [2]);
    }
}
