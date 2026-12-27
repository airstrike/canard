//! The disclosure and numeric fields for Advanced typography.

use icedcn::Weight;

use super::{action, restore};
use crate::component::{Tone, View, button, column, container, entry, glyph, row, text};
use crate::font::typography::{Field, Settings};
use crate::{Center, Element, Fill, icon, padding, theme};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Typed(Field, String),
    Done(Field),
    Set(Field, f32),
    Restore,
}

/// Give the example the full width of the settings page so the message
/// wraps like a real conversation, independently of the short heading.
pub fn preview<'a, Message: 'a>(example: Element<'a, Message>) -> Element<'a, Message> {
    let content = column![text::label("Preview").width(Fill), example]
        .width(Fill)
        .spacing(8);
    container(content)
        .width(Fill)
        .padding(padding::vertical(8))
        .into()
}

/// Keep the group reset separate from the disclosure button.
pub fn heading<'a, Message: Clone + 'static>(
    is_open: bool,
    toggle: Message,
    reset: Option<Message>,
) -> Element<'a, Message> {
    let arrow = if is_open {
        icon::chevron_down()
    } else {
        icon::chevron_right()
    };
    let label = text::role("Advanced", theme::TEXT_BODY, Weight::Semibold, Tone::Title);
    let title = row![label, glyph(arrow).size(15.0).tone(Tone::Muted)]
        .spacing(5)
        .align_y(Center);
    let trigger = button::bare(title).height(34).on_press(toggle);
    let title = View::from(container(trigger).width(Fill));
    let reset = reset.map(|message| View::from(action("Restore defaults").on_press(message)));
    row(std::iter::once(title).chain(reset))
        .width(Fill)
        .align_y(Center)
        .into()
}

/// The field, steppers and unit keep their positions as values change.
pub fn field(
    label: &'static str,
    field: Field,
    settings: Settings,
    draft: Option<&str>,
) -> Element<'static, Event> {
    let value = settings.get(field);
    let default = Settings::default().get(field);
    let unit = match field {
        Field::InterfaceSize | Field::MessageSize | Field::CodeSize => "px",
        Field::MessageSpacing | Field::CodeSpacing => "em",
        Field::MessageHeight | Field::CodeHeight => "×",
    };
    let input = entry::field("")
        .id(iced::widget::Id::new(label))
        .value(
            draft
                .map(str::to_owned)
                .unwrap_or_else(|| rounded(value).to_string()),
        )
        .on_input(move |text| Event::Typed(field, text))
        .on_submit(Event::Done(field))
        .on_blur(Event::Done(field))
        .text_size(theme::interface(theme::TEXT_BASE))
        .align_x(Center)
        .width(76)
        .padding([5, 6]);
    let step = |label, delta, disabled| {
        let sign = text::role(label, 18.0, Weight::Medium, Tone::Muted);
        button::square(sign, 28.0)
            .on_press(Event::Set(field, rounded(value + delta)))
            .disabled(disabled)
    };
    let controls = row![
        restore((value != default).then_some(Event::Set(field, default))),
        step("−", -field.step(), value <= field.min()),
        input,
        step("+", field.step(), value >= field.max()),
        text::label(unit).width(26).align_x(Center),
    ]
    .spacing(4)
    .align_y(Center);
    row![text::name(label).width(Fill), controls]
        .width(Fill)
        .align_y(Center)
        .spacing(8)
        .into()
}

/// Use the same precision on screen and after a step, including a step back
/// to the default message line height (22 / 15).
fn rounded(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;
    use iced::widget::Id;

    use super::*;
    use crate::testing;

    #[test]
    fn keyboard_edits_preserve_an_unfinished_decimal_until_enter_or_blur() {
        let metric = Field::MessageSpacing;
        for enter in [true, false] {
            let row = field("Spacing", metric, Settings::default(), Some("-0.0"));
            let mut ui = testing::view(row, (430.0, 80.0));
            let input = ui.find(Id::new("Spacing")).unwrap().bounds();
            testing::click(&mut ui, input.x + input.width - 8.0, input.center_y());
            ui.typewrite("2");
            if enter {
                ui.tap_key(Named::Enter);
            } else {
                testing::click(&mut ui, 10.0, input.center_y());
            }
            let events: Vec<_> = ui.into_messages().collect();
            assert_eq!(
                events,
                [Event::Typed(metric, "-0.02".into()), Event::Done(metric)]
            );
        }
    }

    #[test]
    fn a_step_each_way_restores_the_exact_default_and_hides_the_cross() {
        let mut settings = Settings::default();
        let metric = Field::MessageHeight;
        for (sign, expected) in [("+", 1.57), ("−", 1.47)] {
            let row = field("Height", metric, settings, None);
            let mut ui = testing::view(row, (430.0, 80.0));
            ui.click(sign).unwrap();
            let events: Vec<_> = ui.into_messages().collect();
            assert_eq!(events, [Event::Set(metric, expected)]);
            settings.set(metric, expected);
        }
        assert_eq!(settings, Settings::default());
        let row = field("Height", metric, settings, None);
        let mut ui = testing::view(row, (430.0, 80.0));
        assert!(ui.find(testing::symbol("x")).is_err());
    }

    #[test]
    fn narrow_controls_stay_separate_at_the_largest_interface_size() {
        let label = "Message Letter Spacing";
        let metric = Field::MessageSpacing;
        let mut settings = Settings::default();
        settings.set(Field::InterfaceSize, Field::InterfaceSize.max());
        settings.set(metric, metric.max());
        for width in [340.0, 480.0, 592.0] {
            let row = settings.with(|| field(label, metric, settings, None));
            let mut ui = testing::view(row, (width, 110.0));
            let label = ui.find(label).unwrap().bounds();
            let cross = testing::symbol("x");
            let reset = ui.find(cross).unwrap().bounds();
            let unit = ui.find("em").unwrap().bounds();
            assert!(reset.x > label.x + label.width);
            assert!(unit.x + unit.width <= width);
            ui.click("+").unwrap();
            ui.click(cross).unwrap();
            let events: Vec<_> = ui.into_messages().collect();
            assert_eq!(
                events,
                [Event::Set(metric, Settings::default().get(metric))]
            );
        }
    }
}
