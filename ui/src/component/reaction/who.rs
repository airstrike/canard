//! The card over a reaction that tells who it is from.

use std::time::Duration;

use iced::Color;
use iced::Font;
use iced::advanced::text::Span;
use iced::widget::Anchored;
use iced::widget::anchored::Side;
use iced::widget::rich_text;
use iced::widget::text::{LineHeight, Wrapping};
use icedcn::Weight;

use crate::component::emoji::{Size, Symbol};
use crate::component::layer::passing;
use crate::component::mixed::spans;
use crate::component::{Tone, View, button, column, container, glyph, row, text};
use crate::content::markdown::Uri;
use crate::{Center, Element, Fill, Shrink, Theme, Widget, font, icon, padding, theme};

/// The widest that the card gets.
const WIDTH: f32 = 300.0;
/// Between the card and the chip.
const GAP: f32 = 6.0;
/// How long the pointer rests on a chip before the card opens. None opens on
/// the way to something else.
const OPENS: Duration = Duration::from_millis(250);
/// How long the card stays while the pointer is on its way there.
const CLOSES: Duration = Duration::from_millis(200);

/// Who reacted with an emoji.
pub struct Who<'a, Message> {
    symbol: Symbol<'a>,
    emoji: String,
    names: Vec<&'a str>,
    on_details: Message,
    link: Option<Color>,
}

/// Tell that the people with these `names` reacted with the emoji of this
/// name. Where they are too many for that, `on_details` is published to see
/// them all.
pub fn who<'a, Message>(
    symbol: Symbol<'a>,
    emoji: &str,
    names: Vec<&'a str>,
    on_details: Message,
    theme: &Theme,
) -> Who<'a, Message> {
    Who {
        symbol,
        emoji: format!(":{emoji}:"),
        names,
        on_details,
        link: Tone::Accent.color(theme).map(Color::from),
    }
}

impl<'a, Message: Clone + 'static> Who<'a, Message> {
    /// Show the card above `chip` while the pointer is on either.
    pub(super) fn above(self, chip: Element<'a, Message>) -> Element<'a, Message> {
        let card = Anchored::new(chip, self.card())
            .side(Side::Top)
            .offset(GAP)
            .padding(theme::MARGIN)
            .hover(OPENS, CLOSES);
        passing(card.boxed()).boxed()
    }

    fn card(self) -> Element<'a, Message> {
        let (words, others) = sentence(&self.emoji, &self.names);
        let details = others
            .is_some()
            .then(|| details(self.on_details.clone()).into());
        let others = others.map(|it| Span::new(it).link(Uri::new()).color_maybe(self.link));
        let mut words = spans(&words, theme::TEXT_BASE);
        words.extend(others);
        let words = rich_text(words)
            .on_link_click(move |_| self.on_details.clone())
            .font(Font {
                weight: Weight::Medium.into(),
                ..font::UI
            })
            .letter_spacing(theme::TRACKING)
            .size(theme::TEXT_BASE)
            .line_height(LineHeight::Relative(theme::LEADING))
            .wrapping(Wrapping::WordOrGlyph)
            .boxed();
        // An emoji without a picture is among the words already.
        let symbol = match self.symbol {
            Symbol::Name(_) => None,
            symbol => Some(symbol.view(Size::Huge)),
        };
        let top = row(symbol.into_iter().chain([View::from(words)]))
            .spacing(12)
            .align_y(Center);
        let content = column([View::from(top)].into_iter().chain(details)).spacing(12);
        container(content)
            .padding(12)
            .width(Shrink.max(WIDTH))
            .style(theme::container::floating)
            .into()
    }
}

/// The button that shows everyone.
fn details<'a, Message: Clone + 'static>(on_press: Message) -> button::Button<'a, Message> {
    let words = text::role(
        "See emoji details",
        theme::TEXT_BASE,
        Weight::Medium,
        Tone::Inherit,
    );
    let chevron = glyph(icon::chevron_right()).size(16.0).tone(Tone::Muted);
    let content = row![container(words).width(Fill), chevron]
        .align_y(Center)
        .width(Fill);
    button::row(content)
        .height(34)
        .padding(padding::horizontal(12))
        .style(theme::button::secondary)
        .on_press(on_press)
}

/// What the card says, and the others at the end of that, if there are any.
fn sentence(emoji: &str, names: &[&str]) -> (String, Option<String>) {
    let (list, others) = match names {
        [] => (String::new(), None),
        [one] => ((*one).to_owned(), None),
        [one, two] => (format!("{one} and {two}"), None),
        [one, two, three] => (format!("{one}, {two}, and {three}"), None),
        [one, two, three, others @ ..] => {
            let others = match others.len() {
                1 => "1 other".to_owned(),
                count => format!("{count} others"),
            };
            (format!("{one}, {two}, {three}, and "), Some(others))
        }
    };
    (format!("{emoji} reacted by {list}"), others)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::reaction::chip;
    use crate::{layout, testing};

    const SIZE: (f32, f32) = (600.0, 300.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Toggle,
        Details,
    }

    fn view(names: &[&'static str]) -> testing::View<'static, Message> {
        let symbol = || Symbol::Characters("\u{1F389}".into());
        let theme = testing::theme();
        let who = who(symbol(), "tada", names.to_vec(), Message::Details, &theme);
        let chip = chip(symbol(), names.len()).who(who);
        let chip = chip.on_press(Message::Toggle);
        let place = container(layout::center_x(Element::from(chip)))
            .padding(padding::top(250))
            .width(Fill)
            .height(Fill);
        testing::view(place.into(), SIZE)
    }

    #[test]
    fn up_to_three_people_are_named_and_the_others_counted() {
        let said = |names: &[&str]| {
            let (words, others) = sentence(":tada:", names);
            words + &others.unwrap_or_default()
        };
        let names = ["Ada", "Bo", "Cy", "Di", "Ed"];
        for (count, list) in [
            (1, "Ada"),
            (2, "Ada and Bo"),
            (3, "Ada, Bo, and Cy"),
            (4, "Ada, Bo, Cy, and 1 other"),
            (5, "Ada, Bo, Cy, and 2 others"),
        ] {
            assert_eq!(said(&names[..count]), format!(":tada: reacted by {list}"));
        }
    }

    #[test]
    fn the_card_opens_over_the_chip_and_the_pointer_can_go_there() {
        let mut ui = view(&["Ada", "Bo", "Cy", "Di", "Ed"]);
        assert!(ui.find("See emoji details").is_err());
        testing::rest(&mut ui, 300.0, 262.0);
        let button = ui.find("See emoji details").unwrap().bounds();
        assert!(button.y + button.height < 250.0, "{button:?}");
        let middle = button.center();
        testing::rest(&mut ui, middle.x, middle.y);
        ui.click("See emoji details").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Details]);
    }

    #[test]
    fn a_press_on_the_chip_still_counts() {
        let mut ui = view(&["Ada", "Bo"]);
        testing::rest(&mut ui, 300.0, 262.0);
        assert!(ui.find(":tada: reacted by Ada and Bo").is_ok());
        assert!(ui.find("See emoji details").is_err());
        testing::click(&mut ui, 300.0, 262.0);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Toggle]);
    }
}
