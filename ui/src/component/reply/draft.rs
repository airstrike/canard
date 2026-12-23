//! The strip above the composer while a reply is being written, or a message
//! is being changed.

use std::borrow::Cow;

use crate::component::{button, row, text};
use crate::{Center, Element, Fill, icon, padding};

/// What the text is for, with a button to stop.
pub struct Draft<'a, Message> {
    words: Cow<'a, str>,
    on_cancel: Message,
}

/// Show that a reply to `sender` is being written.
pub fn draft<'a, Message>(sender: &str, on_cancel: Message) -> Draft<'a, Message> {
    Draft {
        words: format!("Replying to {sender}").into(),
        on_cancel,
    }
}

/// Show that a message is being changed.
pub fn editing<'a, Message>(on_cancel: Message) -> Draft<'a, Message> {
    Draft {
        words: "Editing message".into(),
        on_cancel,
    }
}

impl<'a, Message: Clone + 'static> Draft<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let words = text::line(text::label(self.words));
        row![
            words,
            button::icon(icon::x()).height(24).on_press(self.on_cancel)
        ]
        .width(Fill)
        .align_y(Center)
        .padding(padding::vertical(6).left(16).right(8))
        .into()
    }
}

crate::component::element!(Draft);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn the_button_at_the_end_cancels_the_reply() {
        let mut ui = simulator(Element::from(draft("Ada", ())));
        assert!(ui.find("Replying to Ada").is_ok());
        ui.click(crate::testing::symbol("x")).unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }
}
