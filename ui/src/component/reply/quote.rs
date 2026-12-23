//! The line above a message that quotes what it replies to.

use std::borrow::Cow;

use icedcn::Weight;

use crate::component::{Avatar, Tone, View, avatar, row, text};
use crate::{Center, Element, Fill, theme};

/// The message that a reply quotes, on one line above it.
pub struct Quote<'a> {
    tone: Tone,
    sender: Cow<'a, str>,
    preview: Cow<'a, str>,
    avatar: Option<Avatar<'a>>,
}

/// Quote the start of what `sender` wrote.
pub fn quote<'a>(sender: impl Into<Cow<'a, str>>, preview: impl Into<Cow<'a, str>>) -> Quote<'a> {
    Quote {
        tone: Tone::Muted,
        sender: sender.into(),
        preview: preview.into(),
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
        let preview = text::mixed(self.preview, theme::TEXT_LABEL, Weight::Normal, Tone::Muted);
        let avatar = self.avatar.map(View::from);
        row(avatar.into_iter().chain([sender.into(), preview]))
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
    use iced_test::simulator;

    #[test]
    fn a_quote_names_its_sender() {
        let mut ui = simulator(Element::<()>::from(quote("Ada", "Hello")));
        assert!(ui.find("Ada").is_ok());
        assert!(ui.find("Hello").is_ok());
    }
}
