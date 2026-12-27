//! The line above a reply that quotes the original message.

use std::borrow::Cow;

use iced::Color;
use iced::advanced::text::Span;
use icedcn::Weight;

use crate::component::mixed::{Mixed, spans};
use crate::component::{Avatar, Tone, View, avatar, row, text};
use crate::content::markdown::Uri;
use crate::{Center, Element, Fill, Theme, theme};

/// A part of the quoted text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Words(String),
    /// The text of a link. It has the color of a link but can't be pressed
    /// itself, since pressing the line goes to the original message.
    Link(String),
}

/// The quoted message, on one line above the reply.
pub struct Quote<'a> {
    tone: Tone,
    sender: Cow<'a, str>,
    preview: Vec<Span<'static, Uri>>,
    avatar: Option<Avatar<'a>>,
}

/// Quote the start of a message by `sender`. Its links have the link color of
/// `theme`.
pub fn quote<'a>(
    sender: impl Into<Cow<'a, str>>,
    preview: impl IntoIterator<Item = Piece>,
    theme: &Theme,
) -> Quote<'a> {
    let link = Tone::Accent.color(theme).map(Color::from);
    let preview = preview.into_iter().flat_map(|piece| {
        let (words, color) = match piece {
            Piece::Words(words) => (words, None),
            Piece::Link(words) => (words, link),
        };
        let spans = spans(&words, theme::TEXT_LABEL).into_iter();
        spans.map(move |span| span.color_maybe(color))
    });
    Quote {
        tone: Tone::Muted,
        sender: sender.into(),
        preview: preview.collect(),
        avatar: None,
    }
}

impl<'a> Quote<'a> {
    /// Set the color of the name without adding an avatar.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Show the `picture` of the sender, and their name in this `tone`.
    pub fn person(
        mut self,
        id: i64,
        tone: Tone,
        picture: Option<&'a iced::widget::image::Handle>,
    ) -> Self {
        self.tone = tone;
        self.avatar = Some(
            avatar(id, self.sender.clone())
                .picture(picture)
                .size(theme::AVATAR_QUOTE),
        );
        self
    }

    fn element<Message: 'a>(self) -> Element<'a, Message> {
        let sender = text::role(self.sender, theme::TEXT_LABEL, Weight::Medium, self.tone);
        let sender = text::snug(sender);
        let preview = Mixed::new(self.preview, theme::TEXT_LABEL, Weight::Normal, Tone::Muted);
        let avatar = self.avatar.map(View::from);
        row(avatar.into_iter().chain([sender.into(), preview.into()]))
            .spacing(6)
            .align_y(Center)
            .width(Fill)
            .into()
    }
}

crate::component::element!(silent Quote);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced_test::simulator;

    #[test]
    fn a_quote_names_its_sender() {
        let words = Piece::Words("Hello".into());
        let mut ui = simulator(Element::<()>::from(quote(
            "Ada",
            [words],
            &testing::theme(),
        )));
        assert!(ui.find("Ada").is_ok());
        assert!(ui.find("Hello").is_ok());
    }

    #[test]
    fn a_long_name_leaves_room_for_the_words_in_a_narrow_quote() {
        let sender = "An author whose long name would otherwise take multiple lines";
        let words = Piece::Words("Hello".into());
        let quote = quote(sender, [words], &testing::theme()).tone(Tone::Body);
        let mut ui = testing::view::<()>(quote.into(), (200.0, 80.0));
        let author = ui.find(sender).unwrap().bounds();
        let preview = ui.find("Hello").unwrap().bounds();
        assert_eq!(author.y, preview.y);
        assert!(author.width > 0.0 && author.width <= preview.width);
    }

    #[test]
    fn only_a_link_has_the_color_of_links() {
        let theme = testing::theme();
        let pieces = [
            Piece::Words("See ".into()),
            Piece::Link("the \u{1F6A2} plan".into()),
            Piece::Words(" first".into()),
        ];
        let quote = quote("Ada", pieces, &theme);
        let link: String = quote
            .preview
            .iter()
            .filter(|span| span.color == Tone::Accent.color(&theme).map(Color::from))
            .map(|span| span.text.as_ref())
            .collect();
        assert_eq!(link, "the \u{1F6A2} plan");
        let mut ui = simulator(Element::<()>::from(quote));
        assert!(ui.find("See the \u{1F6A2} plan first").is_ok());
    }
}
