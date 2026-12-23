//! Signing in: a card on an empty window, with labeled fields.

use std::borrow::Cow;

use icedcn::widget::spinner::spinner;
use icedcn::widget::{field, input};

use iced::keyboard::{self, key::Named};
use iced::widget::image;
use iced::widget::image::Handle;
use iced::{Event, widget::Id};
use icedcn::Weight;

use super::listener::listener;
use super::{
    Tone, View, column, community, container, divider, entry, mark, row, scroll_area, text,
};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

/// A field for a line of text.
pub struct Field<'a, Message> {
    label: &'static str,
    input: input::Input<'a, Message>,
}

/// Edit `value` under a `label`. `placeholder` shows while it is empty.
pub fn text_field<'a, Message: Clone + 'static>(
    label: &'static str,
    placeholder: &'a str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Field<'a, Message> {
    Field {
        label,
        input: entry::field(placeholder)
            .value(value)
            .on_input(on_input)
            .width(Fill)
            .text_size(theme::TEXT_BODY)
            .padding([10, 12]),
    }
}

impl<'a, Message: Clone + 'static> Field<'a, Message> {
    /// Hide what is typed.
    pub fn secure(mut self) -> Self {
        self.input = self.input.secure(true);
        self
    }

    /// Set the message published when Enter is pressed.
    pub fn on_submit(mut self, message: Message) -> Self {
        self.input = self.input.on_submit(message);
        self
    }

    /// Name the field, so that [`focus`] finds it.
    pub fn name(mut self, name: &'static str) -> Self {
        self.input = self.input.id(name);
        self
    }

    fn element(self) -> Element<'a, Message> {
        field(self.input)
            .label(text::label(self.label).style(Tone::Body))
            .width(Fill)
            .into()
    }
}

super::element!(Field);

/// Move the focus to the field with this name.
pub fn focus<Message: Send + 'static>(name: &'static str) -> Task<Message> {
    iced::widget::operation::focus(Id::new(name))
}

/// The width and height of the picture on a card.
const EMBLEM: f32 = 72.0;
/// The width and height of the mark in the place of that picture.
const MARK: f32 = 68.0;

/// The card everything about signing in happens on, below the mark.
pub fn card<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    subtitle: Option<&'a str>,
    rows: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let subtitle =
        subtitle.map(|words| text::body(words).style(Tone::Muted).align_x(Center).into());
    stacked(
        container(mark::mark(MARK, Tone::Title).boxed())
            .center(EMBLEM)
            .into(),
        title.into(),
        subtitle,
        rows,
    )
}

/// The card about one place: its picture, or its initials before there is
/// one, and its name above its `address`.
pub fn place_card<'a, Message: 'a>(
    name: &'a str,
    address: String,
    picture: Option<&'a Handle>,
    rows: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let picture = match picture {
        Some(picture) => image(picture.clone())
            .width(EMBLEM)
            .height(EMBLEM)
            .border_radius(theme::RADIUS_TILE)
            .boxed()
            .into(),
        None => community::monogram(name, EMBLEM, theme::TEXT_DISPLAY),
    };
    let address = text::body(address).style(Tone::Muted).align_x(Center);
    stacked(picture, name.into(), Some(address.into()), rows)
}

fn stacked<'a, Message: 'a>(
    picture: View<'a, Message>,
    title: Cow<'a, str>,
    subtitle: Option<View<'a, Message>>,
    rows: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let heading = [
        picture,
        container(text::display(title).align_x(Center))
            .padding(padding::top(8))
            .into(),
    ];
    let heading = column(heading.into_iter().chain(subtitle))
        .spacing(4)
        .align_x(Center)
        .width(Fill);
    let rows = std::iter::once(View::from(heading)).chain(rows.into_iter().map(View::from));
    let card = container(column(rows).spacing(18).width(Fill))
        .padding(32)
        .width(Fill.max(456))
        .style(theme::container::card);
    layout::center_y(scroll_area(layout::center_x(card).padding(24)).width(Fill))
        .width(Fill)
        .into()
}

/// A line with a word in the middle, between two ways to go on.
pub fn or<'a, Message: 'a>() -> Element<'a, Message> {
    container(divider::labeled(divider::card, text::caption("or")))
        .width(Fill)
        .into()
}

/// Words between the fields and buttons of a card.
pub fn words<'a, Message: 'a>(words: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    container(text::small(words)).width(Fill).into()
}

/// What to do elsewhere, one after the other.
pub fn steps<'a, Message: 'a>(steps: impl IntoIterator<Item = String>) -> Element<'a, Message> {
    let steps = steps.into_iter().zip(1..).map(|(words, number): (_, u8)| {
        let number = text::role(
            number.to_string(),
            theme::TEXT_SMALL,
            Weight::Semibold,
            Tone::Inherit,
        );
        let number = container(number)
            .center(24.0)
            .style(theme::container::monogram);
        let words = container(text::small(words).style(Tone::Body)).padding(padding::top(2));
        View::from(row![number, words.width(Fill)].spacing(12).width(Fill))
    });
    column(steps).spacing(10).width(Fill).into()
}

/// A key that leads through the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    Up,
    Down,
}

/// Hear of the keys that lead through a card, also while a field has the
/// focus.
pub fn guided<'a, Message: 'a>(
    card: Element<'a, Message>,
    on_key: impl Fn(Key) -> Option<Message> + 'a,
) -> Element<'a, Message> {
    listener(card, move |event, _| {
        let Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = event else {
            return None;
        };
        on_key(match key {
            keyboard::Key::Named(Named::Escape) => Key::Escape,
            keyboard::Key::Named(Named::ArrowUp) => Key::Up,
            keyboard::Key::Named(Named::ArrowDown) => Key::Down,
            _ => return None,
        })
    })
    .boxed()
}

/// A sign that something else has to happen first, which `words` are about.
pub fn waiting<'a, Message: 'a>(words: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    let words = text::small(words).align_x(Center);
    layout::center_x(
        column![spinner().size(24.0), words]
            .spacing(16)
            .align_x(Center),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_field_is_labeled_and_publishes_what_is_typed() {
        let field = text_field("Email", "you@example.com", "", |value| value);
        let mut ui = simulator(Element::from(field));
        ui.click("Email").unwrap();
        ui.typewrite("a");
        assert!(ui.into_messages().any(|value| value == "a"));
    }

    #[test]
    fn keys_lead_through_a_card_while_a_field_has_the_focus() {
        let field = text_field("Email", "you@example.com", "", |_| None);
        let card = card("Sign in", None, vec![field.into()]);
        let mut ui = simulator(guided(card, |key| Some(Some(key))));
        ui.click("Email").unwrap();
        for key in [Named::ArrowDown, Named::ArrowUp, Named::Escape] {
            let _ = ui.tap_key(key);
        }
        let keys: Vec<_> = ui.into_messages().flatten().collect();
        assert_eq!(keys, [Key::Down, Key::Up, Key::Escape]);
    }
}
