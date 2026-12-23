//! A row of icon actions, each with a tooltip.

use iced::widget::Text;

use super::emoji::{self, Symbol};
use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, container, divider, glyph, row};
use crate::{Center, Element, Theme, padding};

/// The height of the line between two groups of actions.
const DIVIDER: f32 = 16.0;
/// The width and height of an action.
pub(super) const ACTION: f32 = 28.0;

/// The actions over a message or in a header.
pub struct Toolbar<'a, Message> {
    actions: Vec<View<'a, Message>>,
}

/// A toolbar without actions.
pub fn toolbar<'a, Message>() -> Toolbar<'a, Message> {
    Toolbar {
        actions: Vec::new(),
    }
}

impl<'a, Message: Clone + 'static> Toolbar<'a, Message> {
    /// Add an action that publishes `message`. `name` says what it does.
    pub fn action(mut self, icon: Text<'a, Theme>, name: &'a str, message: Message) -> Self {
        let icon = glyph(icon).size(16.0).tone(Tone::Muted);
        let button = button::square(icon, ACTION).on_press(message);
        self.actions.push(tooltip(button, Side::Top, name).into());
        self
    }

    /// Add an emoji that publishes `message`. `name` says what it does.
    pub fn emoji(mut self, emoji: Symbol<'a>, name: String, message: Message) -> Self {
        let button = button::square(emoji.view(emoji::Size::Quick), ACTION);
        let button = button.on_press(message);
        self.actions.push(tooltip(button, Side::Top, name).into());
        self
    }

    /// Set what follows apart from what came before.
    pub fn divider(mut self) -> Self {
        let line = container(divider::card_side()).height(DIVIDER);
        let line = line.padding(padding::horizontal(2));
        self.actions.push(line.into());
        self
    }

    fn element(self) -> Element<'a, Message> {
        row(self.actions).align_y(Center).into()
    }
}

super::element!(Toolbar);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon;
    use iced_test::simulator;

    #[test]
    fn each_action_publishes_its_own_message() {
        let mut ui = simulator(Element::from(
            toolbar()
                .action(icon::x(), "Close", "x")
                .action(icon::hash(), "Open", "hash"),
        ));
        for name in ["x", "hash"] {
            ui.click(crate::testing::symbol(name)).unwrap();
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["x", "hash"]);
    }
}
