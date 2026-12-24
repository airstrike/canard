//! The reactions below a message.

mod details;
mod who;

use icedcn::Weight;

use super::button::{self, Button};
use super::emoji::Symbol;
use super::{Tone, glyph, row, text};
use crate::{Center, Element, icon, padding, theme};

pub use details::{Tab, details, person};
pub use who::{Who, who};

const HEIGHT: f32 = 26.0;

/// A chip with an emoji and how many people reacted with it.
pub struct Chip<'a, Message> {
    emoji: Symbol<'a>,
    count: usize,
    own: bool,
    who: Option<Who<'a, Message>>,
    on_press: Option<Message>,
}

/// The chip for `emoji`, with this `count`.
pub fn chip<'a, Message>(emoji: Symbol<'a>, count: usize) -> Chip<'a, Message> {
    Chip {
        emoji,
        count,
        own: false,
        who: None,
        on_press: None,
    }
}

/// The button that opens the emoji picker.
pub fn add<'a, Message: 'a>() -> Button<'a, Message> {
    button::chip(glyph(icon::smile_plus()).size(16.0).tone(Tone::Muted))
        .height(HEIGHT)
        .padding(padding::horizontal(7))
        .style(theme::button::add_reaction)
}

impl<'a, Message> Chip<'a, Message> {
    /// Whether the signed-in user is among those who reacted, which highlights
    /// the chip.
    pub fn own(mut self, own: bool) -> Self {
        self.own = own;
        self
    }

    /// Show who reacted, on a card above the chip that opens on hover.
    pub fn who(mut self, who: Who<'a, Message>) -> Self {
        self.who = Some(who);
        self
    }

    /// Set the message published when the chip is pressed.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'static> Chip<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let tone = if self.own { Tone::Own } else { Tone::Muted };
        let count = text::role(
            self.count.to_string(),
            theme::TEXT_BASE,
            Weight::Semibold,
            tone,
        );
        let emoji = self.emoji.on_chip();
        let chip = button::chip(row![emoji, count].spacing(5).align_y(Center))
            .height(HEIGHT)
            .padding(padding::horizontal(7))
            .style(theme::button::reaction(self.own))
            .disabled(self.on_press.is_none())
            .on_press_maybe(self.on_press)
            .into();
        match self.who {
            Some(who) => who.above(chip),
            None => chip,
        }
    }
}

super::element!(Chip);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_chip_shows_its_count_and_publishes_its_message() {
        for own in [false, true] {
            let mut ui = simulator(Element::from(
                chip(Symbol::Characters("!".into()), 12)
                    .own(own)
                    .on_press(()),
            ));
            ui.draw(&crate::testing::theme());
            ui.click("12").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn a_picture_on_a_chip_has_the_width_of_its_shape() {
        use iced::widget::image::Handle;

        // The position of the count, which comes right after the picture.
        let start = |width: u32, height: u32| {
            let pixels = vec![255; (width * height * 4) as usize];
            let picture = Symbol::Picture(Handle::from_rgba(width, height, pixels));
            let mut ui = simulator(Element::<()>::from(chip(picture, 12)));
            ui.find("12").unwrap().bounds().x
        };
        let square = start(64, 64);
        assert_eq!(start(64, 40) - square, 12.0);
        assert_eq!(start(32, 64) - square, -10.0);
        let widest = start(64, 8) - square;
        assert_eq!(widest, 20.0, "none is wider than twice its height");
    }

    #[test]
    fn a_chip_without_a_message_ignores_clicks() {
        let mut ui = simulator(Element::<()>::from(chip(
            Symbol::Characters("!".into()),
            12,
        )));
        ui.click("12").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }
}
