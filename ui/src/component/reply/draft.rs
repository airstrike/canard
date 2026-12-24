//! The strip above the composer while a reply is being written, or a message
//! is being changed.

use std::borrow::Cow;

use iced::mouse;
use iced::widget::mouse_area;
use icedcn::Weight;

use crate::component::{Tone, View, button, container, glyph, row, text};
use crate::{Center, Element, Fill, Widget, icon, padding, theme};

/// What the text is for, with a button to stop.
pub struct Draft<'a, Message> {
    words: &'static str,
    name: Option<(Cow<'a, str>, Tone)>,
    on_press: Option<Message>,
    on_cancel: Message,
}

/// Show that a reply is being written to someone with this name, which has the
/// same `tone` as in the conversation.
pub fn draft<'a, Message>(
    name: impl Into<Cow<'a, str>>,
    tone: Tone,
    on_cancel: Message,
) -> Draft<'a, Message> {
    Draft {
        words: "Replying to",
        name: Some((name.into(), tone)),
        on_press: None,
        on_cancel,
    }
}

/// Show that a message is being changed.
pub fn editing<'a, Message>(on_cancel: Message) -> Draft<'a, Message> {
    Draft {
        words: "Editing message",
        name: None,
        on_press: None,
        on_cancel,
    }
}

impl<Message> Draft<'_, Message> {
    /// Set the message published for a press on the words, where that leads
    /// anywhere.
    pub fn on_press(mut self, on_press: Option<Message>) -> Self {
        self.on_press = on_press;
        self
    }
}

impl<'a, Message: Clone + 'static> Draft<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        const HEIGHT: f32 = 36.0;
        const BUTTON: f32 = 20.0;

        let words = text::label(self.words).style(Tone::Body);
        let name = self
            .name
            .map(|(name, tone)| text::phrase(name, theme::TEXT_LABEL, Weight::Semibold, tone));
        let words = row([View::from(words)].into_iter().chain(name))
            .spacing(4)
            .width(Fill)
            .align_y(Center);
        let words: Element<'a, Message> = container(words)
            .padding(padding::left(16))
            .width(Fill)
            .center_y(Fill)
            .into();
        let words: Element<'a, Message> = match self.on_press {
            Some(on_press) => mouse_area(words)
                .on_press(on_press)
                .interaction(mouse::Interaction::Pointer)
                .boxed(),
            None => words,
        };
        let cancel = button::square(glyph(icon::x()).size(14.0).tone(Tone::Inherit), BUTTON)
            .style(theme::button::dismiss)
            .on_press(self.on_cancel);
        let bar = row![words, cancel]
            .spacing(12)
            .width(Fill)
            .height(HEIGHT)
            .align_y(Center)
            .padding(padding::right(14));
        container(bar)
            .width(Fill)
            .style(theme::container::strip)
            .into()
    }
}

crate::component::element!(Draft);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn the_button_at_the_end_cancels_the_reply_and_the_words_lead_to_the_message() {
        let bar = draft("Ada", Tone::Body, "cancel").on_press(Some("go"));
        let mut ui = simulator(Element::from(bar));
        ui.click("Replying to").unwrap();
        ui.click("Ada").unwrap();
        ui.click(crate::testing::symbol("x")).unwrap();
        let messages: Vec<&str> = ui.into_messages().collect();
        assert_eq!(messages, ["go", "go", "cancel"]);
    }
}
