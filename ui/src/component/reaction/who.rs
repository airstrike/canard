//! The card above a reaction that shows who reacted.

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

/// The maximum width of the card.
const WIDTH: f32 = 320.0;
/// The gap between the card and the chip.
const GAP: f32 = 6.0;
/// How long a chip has to be hovered before the card opens. This keeps cards
/// closed when the pointer only passes over a chip.
const OPENS: Duration = Duration::from_millis(250);
/// How long the card stays open after the pointer leaves the chip, so that the
/// pointer can reach the card.
const CLOSES: Duration = Duration::from_millis(200);

/// The people who reacted with an emoji.
pub struct Who<'a, Message> {
    symbol: Symbol<'a>,
    emoji: String,
    names: Vec<&'a str>,
    on_details: Message,
    link: Option<Color>,
}

/// Say that the people with these `names` reacted with this `emoji`, given by
/// its name. With more than three people, the card counts the others and has a
/// button for seeing everyone, which publishes `on_details`.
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
    /// Show the card above `chip` while either of them is hovered.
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
        let mut words = spans(&words, theme::TEXT_LABEL);
        words.extend(others);
        let words = rich_text(words)
            .on_link_click(move |_| self.on_details.clone())
            .font(Font {
                weight: Weight::Medium.into(),
                ..font::UI
            })
            .letter_spacing(theme::TRACKING)
            .size(theme::TEXT_LABEL)
            .line_height(LineHeight::Relative(theme::LEADING))
            .wrapping(Wrapping::WordOrGlyph)
            .boxed();
        // Without a picture, the name of the emoji is already in the text.
        let symbol = match self.symbol {
            Symbol::Name(_) => None,
            symbol => Some(symbol.view(Size::Huge)),
        };
        let top = row(symbol.into_iter().chain([View::from(words)]))
            .spacing(12)
            .align_y(Center);
        let content = column([View::from(top)].into_iter().chain(details)).spacing(8);
        container(content)
            .padding(16)
            .width(Shrink.max(WIDTH))
            .style(theme::container::floating)
            .into()
    }
}

/// The button that opens the Reactions dialog.
fn details<'a, Message: Clone + 'static>(on_press: Message) -> button::Button<'a, Message> {
    let words = text::role(
        "See emoji details",
        theme::TEXT_LABEL,
        Weight::Medium,
        Tone::Inherit,
    );
    let chevron = glyph(icon::chevron_right()).size(14.0).tone(Tone::Inherit);
    let content = row![words, chevron].spacing(4).align_y(Center);
    button::row(container(content).center_x(Fill))
        .height(30)
        .padding(padding::horizontal(12))
        .style(theme::button::secondary)
        .on_press(on_press)
}

/// The text of the card, and its end such as "2 others", if there are more than
/// three people.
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
