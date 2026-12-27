//! Message search: the field at the end of the header, and the column with the
//! results.

use std::borrow::Cow;

use iced::advanced::text::Span;
use iced::widget::text::LineHeight;
use iced::widget::{Id, rich_text};
use icedcn::Weight;
use icedcn::widget::spinner::spinner;
use icedcn::widget::text::Wrapping;

use super::listener::{Outcome, is_escape, listener};
use super::tooltip::{Side, tooltip};
use super::{
    Tone, View, button, column, container, divider, entry, glyph, notice, row, scroll_area, text,
};
use crate::content::markdown::Uri;
use crate::runtime::Task;
use crate::{Center, Element, Fill, Theme, Widget, icon, layout, padding, theme};

/// The id of the search field.
const FIELD: &str = "search messages";
/// The height of the field.
const HEIGHT: f32 = 32.0;

/// The search field. The members column is wider than the field by one margin
/// on each side.
pub struct Field<'a, Message> {
    hint: Cow<'a, str>,
    words: &'a str,
    on_input: Box<dyn Fn(String) -> Message + 'a>,
    on_submit: Message,
    on_close: Option<Message>,
}

/// A search field that contains `words`, with `hint` as its placeholder. Enter
/// publishes `on_submit`.
pub fn field<'a, Message>(
    hint: impl Into<Cow<'a, str>>,
    words: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Message,
) -> Field<'a, Message> {
    Field {
        hint: hint.into(),
        words,
        on_input: Box::new(on_input),
        on_submit,
        on_close: None,
    }
}

impl<'a, Message: Clone + 'static> Field<'a, Message> {
    /// Show an x button that closes the search. Without one, a magnifying glass
    /// shows.
    pub fn on_close(mut self, on_close: Option<Message>) -> Self {
        self.on_close = on_close;
        self
    }

    fn element(self) -> Element<'a, Message> {
        /// Roughly how many letters of the placeholder fit. The field would cut
        /// a longer one in the middle of a letter.
        const MAX: usize = 25;

        let hint = if self.hint.chars().count() > MAX {
            let start: String = self.hint.chars().take(MAX - 1).collect();
            let start = start.trim_end_matches([' ', ',']);
            Cow::Owned(format!("{start}\u{2026}"))
        } else {
            self.hint
        };
        let field = entry::field(hint)
            .id(FIELD)
            .value(self.words)
            .on_input(self.on_input)
            .on_submit(self.on_submit)
            .width(Fill)
            .text_size(theme::interface(theme::TEXT_BASE))
            .padding(
                padding::vertical(entry::search_padding())
                    .left(10)
                    .right(HEIGHT),
            );
        let end: View<'a, Message> = match self.on_close {
            Some(on_close) => {
                let close = button::square(glyph(icon::x()).size(16.0).tone(Tone::Muted), 24.0);
                tooltip(close.on_press(on_close), Side::Bottom, "Close").into()
            }
            None => container(glyph(icon::search()).size(16.0).tone(Tone::Muted))
                .center(24.0)
                .into(),
        };
        let end = container(end)
            .padding(padding::right(4))
            .width(Fill)
            .align_x(crate::Alignment::End)
            .center_y(Fill);
        layout::stack![container(field).width(Fill).height(HEIGHT), end]
            .width(theme::MEMBERS - 2.0 * theme::MARGIN)
            .height(HEIGHT)
            .into()
    }
}

super::element!(Field);

/// Close the search with Escape, unless something in `content` captures the
/// key. `content` is the conversation, with the search beside it or on top of
/// it.
pub fn closing<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
    on_close: Option<Message>,
) -> Element<'a, Message> {
    listener(content, move |event, outcome| {
        let is_free = outcome != Outcome::Captured && is_escape(event);
        on_close.clone().filter(|_| is_free)
    })
    .boxed()
}

/// Focus the search field.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    iced::widget::operation::focus(Id::new(FIELD))
}

/// The search column, in the place of the member list. The `field` goes above
/// the `content` if the header has no room for it.
pub fn panel<'a, Message: 'a>(
    field: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let field = field.map(|field| {
        let field = container(field).padding(theme::MARGIN).width(Fill);
        View::from(column![field, divider::page()].width(Fill))
    });
    let content = container(content).width(Fill).height(Fill);
    container(column(field.into_iter().chain([content.into()])).width(Fill))
        .width(theme::MEMBERS)
        .height(Fill)
        .into()
}

/// The search results, in a list that scrolls.
pub fn results<'a, Message: 'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = column(rows)
        .spacing(theme::MARGIN)
        .padding(theme::MARGIN)
        .width(Fill);
    scroll_area(rows).width(Fill).height(Fill).into()
}

/// The search is running.
pub fn searching<'a, Message: 'a>() -> Element<'a, Message> {
    layout::center_x(spinner().size(20.0))
        .padding(padding::vertical(24))
        .into()
}

/// The search has no results.
pub fn nothing<'a, Message: 'a>() -> Element<'a, Message> {
    layout::center_x(text::small("No results"))
        .padding(padding::vertical(24))
        .into()
}

/// An error, with a button to retry.
pub fn problem<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_retry: Message,
) -> Element<'a, Message> {
    container(notice::problem(words, on_retry))
        .padding(theme::MARGIN)
        .width(Fill)
        .into()
}

/// A message in the search results.
pub struct Found<'a, Message> {
    place: Option<Cow<'a, str>>,
    author: Cow<'a, str>,
    tone: Tone,
    time: Cow<'a, str>,
    text: Vec<Span<'static, Uri>>,
    on_press: Message,
}

/// A search result, with the author and the time of the message. Pressing it
/// opens the message.
pub fn found<'a, Message>(
    author: impl Into<Cow<'a, str>>,
    time: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Found<'a, Message> {
    Found {
        place: None,
        author: author.into(),
        tone: Tone::Body,
        time: time.into(),
        text: Vec::new(),
        on_press,
    }
}

impl<'a, Message: Clone + 'static> Found<'a, Message> {
    /// Say which channel or conversation the message is in, if the search
    /// covers several.
    pub fn place(mut self, place: impl Into<Cow<'a, str>>) -> Self {
        self.place = Some(place.into());
        self
    }

    /// Set the color of the author's name.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Show the text of the message in the colors of `theme`. Parts that match
    /// the search are highlighted.
    pub fn text(mut self, parts: impl IntoIterator<Item = (String, bool)>, theme: &Theme) -> Self {
        let parts = parts.into_iter().map(|(words, is_match)| {
            let span = Span::new(words);
            if is_match {
                let mark = theme::container::matched(theme);
                span.background_maybe(mark.background)
                    .color_maybe(mark.text_color)
                    .border(mark.border)
            } else {
                span
            }
        });
        self.text = parts.collect();
        self
    }

    fn element(self) -> Element<'a, Message> {
        let place = self.place.map(|it| text::line(text::caption(it)).into());
        let author = text::role(self.author, theme::TEXT_BASE, Weight::Semibold, self.tone);
        let author = row![
            text::snug(author),
            text::caption(self.time).wrapping(Wrapping::None)
        ]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill);
        let words = rich_text(self.text)
            .letter_spacing(theme::TRACKING)
            .size(theme::interface(theme::TEXT_BASE))
            .line_height(LineHeight::Relative(theme::LEADING))
            .width(Fill);
        let parts = [View::from(author), View::from(words.boxed())];
        let content = column(place.into_iter().chain(parts))
            .spacing(4)
            .width(Fill);
        button::block(
            container(content).padding(padding::vertical(10)),
            crate::Shrink,
        )
        .style(theme::button::closed_post)
        .on_press(self.on_press)
        .into()
    }
}

super::element!(Found);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::key::Named;

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Input,
        Submit,
        Close,
        Open,
    }

    fn search(is_open: bool) -> Element<'static, Message> {
        let on_close = is_open.then_some(Message::Close);
        let field = field("Search Harbor", "trim", |_| Message::Input, Message::Submit);
        closing(field.on_close(on_close.clone()).into(), on_close)
    }

    #[test]
    fn a_field_is_as_wide_as_the_members_without_their_margins() {
        let mut ui = testing::view(search(false), (400.0, 60.0));
        testing::click(&mut ui, 180.0, 16.0);
        ui.typewrite("s");
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Input]);
    }

    #[test]
    fn escape_and_the_button_close_a_search() {
        let mut ui = testing::view(search(true), (400.0, 60.0));
        testing::click(&mut ui, 30.0, 16.0);
        ui.tap_key(Named::Enter);
        ui.tap_key(Named::Escape);
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, [Message::Submit, Message::Close]);

        let mut ui = testing::view(search(true), (400.0, 60.0));
        ui.click(testing::symbol("x")).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Close]);
    }

    #[test]
    fn a_field_without_a_search_has_nothing_to_close() {
        let mut ui = testing::view(search(false), (400.0, 60.0));
        testing::click(&mut ui, 30.0, 16.0);
        ui.tap_key(Named::Escape);
        assert!(ui.find(testing::symbol("x")).is_err());
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn escape_is_first_for_what_is_on_top() {
        let menu = closing(text::body("menu").into(), Some(Message::Open));
        let mut ui = testing::view(closing(menu, Some(Message::Close)), (400.0, 60.0));
        ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Open]);
    }

    fn result() -> Element<'static, Message> {
        let parts = [("Set the ".to_owned(), false), ("trim".to_owned(), true)];
        let result = found("Wren", "Today", Message::Open).place("#drafting");
        let result = result.text(parts, &testing::theme());
        panel(None, results(vec![result.into()]))
    }

    #[test]
    fn a_long_hint_ends_where_the_field_does() {
        for (hint, shown) in [
            ("Search Quarry Lane", "Search Quarry Lane"),
            (
                "Search Bram Okonjo-Vance, Odalys Fennimore",
                "Search Bram Okonjo-Vance\u{2026}",
            ),
        ] {
            let field = field(hint, "", |_| Message::Input, Message::Submit);
            let mut ui = testing::view(field.into(), (240.0, 40.0));
            assert!(ui.find(shown).is_ok());
        }
    }

    #[test]
    fn a_press_anywhere_on_a_result_opens_it() {
        for y in [24.0, 44.0, 64.0] {
            let mut ui = testing::view(result(), (240.0, 400.0));
            testing::click(&mut ui, 40.0, y);
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Open]);
        }
        let mut ui = testing::view(result(), (240.0, 400.0));
        assert!(ui.find("#drafting").is_ok());
        assert!(ui.find("Set the trim").is_ok());
    }
}
