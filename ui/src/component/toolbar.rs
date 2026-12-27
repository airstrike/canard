//! A row of icon buttons, each with a tooltip.

use std::borrow::Cow;

use iced::widget::Text;

use super::emoji::{self, Symbol};
use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, container, divider, glyph, row};
use crate::{Center, Element, Theme, padding};

/// The height of the divider between two groups of buttons.
const DIVIDER: f32 = 16.0;
/// The width and height of a button.
pub(super) const ACTION: f32 = 28.0;

/// The toolbar of a message or of a header.
pub struct Toolbar<'a, Message> {
    actions: Vec<View<'a, Message>>,
}

/// An empty toolbar.
pub fn toolbar<'a, Message>() -> Toolbar<'a, Message> {
    Toolbar {
        actions: Vec::new(),
    }
}

impl<'a, Message: Clone + 'static> Toolbar<'a, Message> {
    /// Put a clock at the start of the toolbar, even if there are no buttons.
    pub(super) fn time(mut self, time: Cow<'a, str>) -> Self {
        let clock = container(super::message::clock(time))
            .padding(padding::horizontal(8))
            .center_y(ACTION);
        self.actions.insert(0, clock.into());
        self
    }

    /// Add an icon button that publishes `message`, with `name` as its tooltip.
    pub fn action(mut self, icon: Text<'a, Theme>, name: &'a str, message: Message) -> Self {
        let icon = glyph(icon).size(16.0).tone(Tone::Muted);
        let button = button::square(icon, ACTION).on_press(message);
        self.actions.push(tooltip(button, Side::Top, name).into());
        self
    }

    /// Add an emoji button that publishes `message`, with `name` as its
    /// tooltip.
    pub fn emoji(mut self, emoji: Symbol<'a>, name: String, message: Message) -> Self {
        let button = button::square(emoji.view(emoji::Size::Quick), ACTION);
        let button = button.on_press(message);
        self.actions.push(tooltip(button, Side::Top, name).into());
        self
    }

    /// Add a divider between the buttons before and after it.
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
