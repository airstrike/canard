//! The line above a message that quotes what it replies to.

use std::borrow::Cow;

use iced::Color;
use iced::advanced::text::Span;
use icedcn::Weight;

use crate::component::mixed::{Mixed, spans};
use crate::component::{Avatar, Tone, View, avatar, row, text};
use crate::content::markdown::Uri;
use crate::{Center, Element, Fill, Theme, theme};

/// A part of what is quoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Words(String),
    /// What stands for an address. It looks like a link and is none, as the
    /// line as a whole leads to the message.
    Link(String),
}

/// The message that a reply quotes, on one line above it.
pub struct Quote<'a> {
    tone: Tone,
    sender: Cow<'a, str>,
    preview: Vec<Span<'static, Uri>>,
    avatar: Option<Avatar<'a>>,
}

/// Quote the start of what `sender` wrote, with its links in the color that
/// they have in `theme`.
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
    /// Show whose words these are: the `tone` of their name and their
    /// `picture`.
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
