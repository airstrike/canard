//! A color picker: a round chip that shows the color, and a small panel for
//! changing it.

mod field;

use iced::widget::Id;
use icedcn::Right;
use icedcn::widget::popover::{self, Align, popover};
use icedcn::widget::slider::slider;

use super::layer::top;
use super::listener::{is_escape, listener};
use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, column, container, entry, glyph, row, text};
use crate::theme::scheme::Tint;
use crate::{Center, Element, Fill, Widget, icon, layout, theme};

/// The diameter of a chip.
const CHIP: f32 = 28.0;
/// The space around a chip, for the ring that shows that its panel is open.
const MARGIN: f32 = 4.0;
/// The width of the panel.
const PANEL: f32 = 248.0;
/// The height of the panel's heading, with or without the action button.
const HEADING: f32 = 28.0;

/// What the user did in the color picker.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The panel was opened (`true`) or closed.
    Open(bool),
    /// The color changed. Published continuously during a drag.
    To(Tint),
    /// The drag ended.
    Done,
    /// The text of the hex code field changed.
    Typed(String),
    /// The action button of the panel was pressed.
    Pressed,
}

/// A color, and what its panel shows.
#[derive(Debug, Clone, Copy)]
pub struct Color<'a> {
    pub name: &'a str,
    pub tint: Tint,
    /// The unfinished text in the hex code field, shown instead of the color's
    /// code.
    pub typed: Option<&'a str>,
    pub is_open: bool,
    /// The label of the action button in the panel, such as "Reset" or
    /// "Remove".
    pub action: Option<&'a str>,
}

/// The chip of a color, with its panel while `is_open`.
pub fn chip<'a>(color: Color<'a>) -> Element<'a, Event> {
    let trigger = move |handle: &popover::Handle| {
        let sample = container(layout::space().width(CHIP).height(CHIP))
            .style(theme::container::sample(color.tint));
        handle.trigger(round(sample, color.name, color.is_open))
    };
    let panel = popover(trigger, move |_| {
        // Without this, Escape in the field would only remove the focus from
        // it.
        listener(panel(color), |event, _| {
            is_escape(event).then_some(Event::Open(false))
        })
        .boxed()
    })
    .open(color.is_open)
    .on_open_change(Event::Open)
    .align(Align::Start)
    .width(PANEL);
    if color.is_open {
        top(panel).boxed()
    } else {
        panel.into()
    }
}

/// A chip with a plus sign, for adding a color that isn't set.
pub fn add<'a, Message: Clone + 'static>(name: &'a str, on_press: Message) -> Element<'a, Message> {
    let plus = container(glyph(icon::plus()).size(16.0).tone(Tone::Muted))
        .center(CHIP)
        .style(theme::container::no_sample);
    let button = round_button(plus, false).on_press(on_press);
    named(button, name)
}

/// The chip that shows more colors, or hides them again.
pub fn more<'a, Message: Clone + 'static>(
    is_open: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let (icon, name) = if is_open {
        (icon::chevron_left(), "Less")
    } else {
        (icon::ellipsis(), "More")
    };
    let mark = container(glyph(icon).size(16.0).tone(Tone::Muted)).center(CHIP);
    named(round_button(mark, false).on_press(on_press), name)
}

/// Chips in a row, left-aligned with the text above them.
pub fn line<'a, Message: 'a>(chips: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(row(chips)).padding(-MARGIN).into()
}

/// The tile of a theme, with the chips of its colors beside it.
pub fn beside<'a, Message: 'a>(
    tile: Element<'a, Message>,
    chips: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let line = row![tile, row(chips)].spacing(8).align_y(Center);
    // Left-align the tile with the text above it.
    container(line).padding(-MARGIN).into()
}

fn round<'a>(content: impl Into<View<'a, Event>>, name: &'a str, is_open: bool) -> View<'a, Event> {
    named(round_button(content, is_open), name).into()
}

fn round_button<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
    is_open: bool,
) -> button::Button<'a, Message> {
    button::square(content, CHIP + 2.0 * MARGIN).style(theme::button::color(is_open))
}

/// Add a tooltip with this name to a chip. The name is also the [`Id`] of its
/// container, so that the chip can be found by it.
fn named<'a, Message: Clone + 'static>(
    button: button::Button<'a, Message>,
    name: &'a str,
) -> Element<'a, Message> {
    let button = iced::widget::container(Element::from(button)).id(Id::from(name.to_owned()));
    tooltip(button.boxed(), Side::Top, name)
}

fn panel(color: Color<'_>) -> Element<'_, Event> {
    let Color { name, tint, .. } = color;
    let action: View<'_, Event> = match color.action {
        Some(label) => {
            let label = text::label(label).style(Tone::Muted);
            button::chip(label).on_press(Event::Pressed).into()
        }
        None => layout::space().into(),
    };
    let heading = row![
        container(text::name(name)).width(Fill),
        container(action).align_x(Right)
    ]
    .align_y(Center)
    .width(Fill)
    .height(HEADING);

    let strip = container(layout::space().height(theme::slider::RAIL))
        .width(Fill)
        .style(theme::container::hues);
    let hue = slider(0.0..=360.0)
        .value(tint.hue())
        .step(1.0)
        .on_value_change(move |hue| Event::To(tint.with_hue(hue)))
        .on_release(Event::Done)
        .style(theme::slider::over_colors);
    let hue = layout::stack![
        Element::from(layout::center_y(strip).width(Fill)),
        hue.boxed()
    ]
    .width(Fill)
    .boxed();

    let hex = color.typed.map_or_else(|| tint.hex(), str::to_owned);
    let hex = entry::field("#000000")
        .value(hex)
        .on_input(Event::Typed)
        .width(Fill)
        .text_size(theme::TEXT_BASE)
        .padding([8, 10]);
    column![heading, field::field(tint).boxed(), hue, hex]
        .spacing(10)
        .width(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::key::Named;

    const SIZE: (f32, f32) = (400.0, 400.0);
    const BLUE: Tint = Tint::new(250.0, 0.5, 0.5);

    fn color<'a>(is_open: bool) -> Color<'a> {
        Color {
            name: "Accent",
            tint: BLUE,
            typed: None,
            is_open,
            action: Some("Reset"),
        }
    }

    fn published(ui: testing::View<'_, Event>) -> Vec<Event> {
        ui.into_messages().collect()
    }

    #[test]
    fn a_chip_opens_its_panel() {
        let mut ui = testing::view(chip(color(false)), SIZE);
        assert!(ui.find("Reset").is_err());
        testing::click(&mut ui, 18.0, 18.0);
        assert_eq!(published(ui), [Event::Open(true)]);
    }

    #[test]
    fn the_panel_has_one_action_and_the_color_as_text() {
        let mut ui = testing::view(chip(color(true)), SIZE);
        ui.click("Reset").unwrap();
        ui.click(BLUE.hex().as_str()).unwrap();
        let _ = ui.typewrite("f");
        let typed = Event::Typed(format!("{}f", BLUE.hex()));
        assert_eq!(published(ui), [Event::Pressed, typed]);
    }

    #[test]
    fn escape_closes_the_panel_from_everywhere() {
        for is_writing in [false, true] {
            let mut ui = testing::view(chip(color(true)), SIZE);
            if is_writing {
                ui.click(BLUE.hex().as_str()).unwrap();
            }
            let _ = ui.tap_key(Named::Escape);
            assert_eq!(published(ui), [Event::Open(false)]);
        }
    }
}
