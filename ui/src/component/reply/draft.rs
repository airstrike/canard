//! The "Replying to" and "Editing message" bar above the composer.

use std::borrow::Cow;

use iced::mouse;
use iced::widget::mouse_area;
use icedcn::Weight;

use crate::component::{Tone, View, button, container, glyph, row, text};
use crate::{Center, Element, Fill, Widget, icon, padding, theme};

/// The bar that says what the text in the composer is for, with an x button to
/// cancel.
pub struct Draft<'a, Message> {
    words: &'static str,
    name: Option<(Cow<'a, str>, Tone)>,
    on_press: Option<Message>,
    on_cancel: Message,
}

/// The "Replying to" bar, with the name of the person whose message it is. The
/// `tone` is the color of their name in the conversation.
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

/// The "Editing message" bar.
pub fn editing<'a, Message>(on_cancel: Message) -> Draft<'a, Message> {
    Draft {
        words: "Editing message",
        name: None,
        on_press: None,
        on_cancel,
    }
}

impl<Message> Draft<'_, Message> {
    /// Set the message published for a press on the bar's text, to go to the
    /// message. `None` if that isn't possible.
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
