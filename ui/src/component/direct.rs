//! Direct messages: the conversations in the sidebar, and the start of one.

use std::borrow::Cow;
use std::iter;

use iced::widget::{Id, Text};
use icedcn::Weight;

use super::reveal;
use super::tooltip::{Side, tooltip};
use super::unread;
use super::{Avatar, Tone, View, button, column, container, divider, glyph, header, row, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Theme, icon, layout, padding, theme};

/// The id of the list of conversations.
pub const LIST: &str = "conversations";

/// The height of a row, including the gap to the next one.
pub const HEIGHT: f32 = 44.0;

/// A direct conversation in the sidebar.
pub struct Row<'a, Message> {
    avatar: Avatar<'a>,
    name: Cow<'a, str>,
    detail: Option<Cow<'a, str>>,
    active: bool,
    count: usize,
    on_press: Message,
}

/// Scroll the list to the row at this position, if it isn't visible.
pub fn reveal<Message: Send + 'static>(position: usize) -> Task<Message> {
    let top = ABOVE + position as f32 * HEIGHT;
    reveal::span(Id::new(LIST), top, HEIGHT)
}

/// The conversation with this name. Pressing it publishes `on_press`.
pub fn conversation<'a, Message>(
    avatar: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row {
        avatar,
        name: name.into(),
        detail: None,
        active: false,
        count: 0,
        on_press,
    }
}

impl<'a, Message> Row<'a, Message> {
    /// Show a second line below the name.
    pub fn detail(mut self, detail: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Whether this conversation is open, which highlights its row.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Set the number of unread messages. If there are any, the row stands out.
    pub fn unread(mut self, count: usize) -> Self {
        self.count = count;
        self
    }
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let is_unread = self.count > 0;
        let (weight, tone) = match (is_unread, self.active) {
            (true, _) => (Weight::Semibold, Tone::Title),
            (false, true) => (Weight::Medium, Tone::Title),
            (false, false) => (Weight::Medium, Tone::Muted),
        };
        let name = text::mixed(self.name, theme::TEXT_BODY, weight, tone);
        let detail = self.detail.map(|words| text::line(text::caption(words)));
        let words = iter::once(name).chain(detail.map(View::from));
        let avatar = self.avatar.size(theme::AVATAR_ROW).in_sidebar(self.active);
        let content = [View::from(avatar), column(words).width(Fill).into()];
        let content = row(content.into_iter().chain(unread::badge(self.count)))
            .spacing(12)
            .align_y(Center)
            .width(Fill);
        let button = button::row(content)
            .height(HEIGHT - 2.0)
            .style(theme::button::row(self.active))
            .on_press(self.on_press);
        let row = container(button)
            .padding(padding::horizontal(theme::MARGIN))
            .center_y(HEIGHT)
            .width(Fill);
        if is_unread && !self.active {
            layout::stack![row, unread::edge(unread::DOT)].into()
        } else {
            row.into()
        }
    }
}

super::element!(Row);

/// The heading above the conversations. Its plus button publishes `on_add`, to
/// start a new one.
pub fn heading<'a, Message: Clone + 'static>(
    name: &'a str,
    on_add: Message,
) -> Element<'a, Message> {
    let add = button::square(glyph(icon::plus()).size(16.0).tone(Tone::Muted), ADD);
    let add = tooltip(add.on_press(on_add), Side::Top, "Create DM");
    let content = row![container(text::label(name)).width(Fill), add]
        .align_y(Center)
        .width(Fill);
    container(content)
        .padding(padding::horizontal(2.0 * theme::MARGIN).top(HEADING - ADD))
        .height(HEADING)
        .width(Fill)
        .into()
}

/// The button at the top of the sidebar for finding or starting a conversation.
pub fn finder<'a, Message: Clone + 'static>(
    label: &'a str,
    on_press: Message,
) -> Element<'a, Message> {
    let label = text::role(label, theme::TEXT_LABEL, Weight::Medium, Tone::Inherit);
    let find = button::chip(label)
        .width(Fill)
        .height(theme::ROW - 2.0)
        .style(theme::button::secondary)
        .on_press(on_press);
    container(header::bar(View::from(find), divider::sidebar()))
        .width(Fill)
        .into()
}

/// A row above the conversations that opens a page, such as "People".
pub fn page<'a, Message: Clone + 'static>(
    mark: Text<'a, Theme>,
    name: &'a str,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let tone = if active { Tone::Title } else { Tone::Muted };
    let mark = container(glyph(mark).size(20.0).tone(tone)).center_x(theme::AVATAR_ROW);
    let name = text::role(name, theme::TEXT_BODY, Weight::Medium, tone);
    let content = row![mark, name].spacing(12).align_y(Center).width(Fill);
    let button = button::row(content)
        .height(PAGE - 2.0)
        .style(theme::button::row(active))
        .on_press(on_press);
    container(button)
        .padding(padding::horizontal(theme::MARGIN).top(theme::MARGIN))
        .height(PAGE + theme::MARGIN)
        .width(Fill)
        .into()
}

/// Put a [`page`] above the [`heading`].
pub fn above<'a, Message: 'a>(parts: [Element<'a, Message>; 2]) -> Element<'a, Message> {
    column(parts).width(Fill).into()
}

/// The height of everything above the conversations: a [`page`] and the
/// [`heading`].
pub const ABOVE: f32 = PAGE + theme::MARGIN + HEADING;
/// The height of a page's row.
const PAGE: f32 = 42.0;
/// The height of the heading, with the space above it.
const HEADING: f32 = 44.0;
/// The height of the plus button in the heading.
const ADD: f32 = 24.0;

/// The start of a conversation, above its first message.
pub fn welcome<'a, Message: 'a>(
    avatar: Option<Avatar<'a>>,
    name: impl Into<Cow<'a, str>>,
    words: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    const AVATAR: f32 = 80.0;

    let (name, words): (Cow<'a, str>, Cow<'a, str>) = (name.into(), words.into());
    let avatar = avatar.map(|it| View::from(it.size(AVATAR).alone()));
    let lines = [
        text::display(name).into(),
        text::body(words).style(Tone::Muted).into(),
    ];
    let content = column(avatar.into_iter().chain(lines)).spacing(theme::MARGIN);
    container(content.width(Fill))
        .width(Fill)
        .padding(padding::all(theme::GUTTER_INSET).top(48))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::avatar;
    use iced_test::simulator;

    #[test]
    fn a_row_says_who_is_in_it_and_how_much_is_unread() {
        let row = || conversation(avatar(7, "Ada"), "Ada Lovelace", ());
        let mut ui = simulator(Element::from(row().unread(4).detail(Some("3 Members"))));
        assert!(ui.find("4").is_ok());
        assert!(ui.find("3 Members").is_ok());
        ui.click("Ada Lovelace").unwrap();
        assert_eq!(ui.into_messages().count(), 1);
        assert!(simulator(Element::from(row())).find("0").is_err());
    }

    #[test]
    fn a_conversation_is_found_or_started() {
        for (part, target) in [
            (
                heading("Direct Messages", ()),
                crate::testing::symbol("plus"),
            ),
            (
                finder("Find or start a conversation", ()),
                "Find or start a conversation",
            ),
            (page(icon::users(), "People", false, ()), "People"),
        ] {
            let mut ui = simulator(part);
            ui.click(target).unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }
}
