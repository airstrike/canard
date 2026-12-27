//! The disclosure and controls for Advanced typography.

use super::{choice_at_width, divider, restore};
use crate::component::conversation::Channel;
use crate::component::{
    Tone, View, button, column, container, entry, glyph, menu, row, tabs, text,
};
use crate::font::typography::{Field, Settings, Weight};
use crate::{Center, Element, Fill, icon, layout, padding, theme};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Typed(Field, String),
    Done(Field),
    Set(Field, f32),
    Restore,
}

/// A read-only channel showing the chosen typography in a conversation.
pub fn preview<'a, Message: 'a>(
    first: Element<'a, Message>,
    second: Element<'a, Message>,
    is_compact: bool,
) -> Element<'a, Message> {
    let header = row![
        Channel::Public.glyph().size(18.0).tone(Tone::Muted),
        text::line(text::heading("pond-watch")),
        text::label("Preview"),
    ]
    .width(Fill)
    .spacing(8)
    .align_y(Center)
    .padding(padding::horizontal(14).vertical(9));
    // Standard posts already leave a gap above each author.
    let messages = column![first, second]
        .width(Fill)
        .padding(padding::bottom(14).top(if is_compact { 12 } else { 0 }));
    let content = column![header, divider::panel(), messages].width(Fill);
    let channel = container(content)
        .width(Fill)
        .padding(1)
        .style(theme::container::preview);
    container(channel)
        .width(Fill)
        .padding(padding::bottom(18))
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
    let label = text::heading("Advanced");
    let title = row![label, glyph(arrow).size(15.0).tone(Tone::Muted)]
        .spacing(5)
        .align_y(Center);
    let trigger = button::bare(title).height(34).on_press(toggle);
    let title = View::from(container(trigger).width(Fill));
    let reset = reset.map(|message| {
        let label = text::label("Restore all defaults").style(Tone::Inherit);
        button::bare(label)
            .height(32)
            .style(theme::button::tab(false))
            .on_press(message)
            .into()
    });
    let heading = row(std::iter::once(title).chain(reset))
        .width(Fill)
        .align_y(Center);
    let mut parts = column![heading]
        .width(Fill)
        .spacing(8)
        .padding(padding::top(8));
    if is_open {
        parts = parts.push(divider::panel().into());
    }
    parts.into()
}

/// Switch between the three kinds of text without navigating away from the preview.
pub fn scopes<'a, Message: Clone + 'static>(
    choices: [(&'static str, bool, Message); 3],
) -> Element<'a, Message> {
    tabs::segments(choices)
}

/// Leave room around the controls and separate them with a single rule.
pub fn group<'a, Message: 'a>(
    fields: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut rows = Vec::new();
    for field in fields {
        if !rows.is_empty() {
            rows.push(View::from(divider::panel()));
        }
        rows.push(View::from(
            container(field).width(Fill).padding(padding::vertical(12)),
        ));
    }
    column(rows).width(Fill).padding(padding::bottom(4)).into()
}

const STEP: f32 = 28.0;
const NUMBER: f32 = 74.0;
const UNIT: f32 = 26.0;
const GAP: f32 = 8.0;

/// A menu or numeric input with a reset button for a non-default value.
pub fn field(
    label: &'static str,
    field: Field,
    settings: Settings,
    draft: Option<&str>,
) -> Element<'static, Event> {
    let value = settings.get(field);
    let default = Settings::default().get(field);
    let number = |unit| number(label, field, value, draft, unit);
    let control = match field {
        Field::InterfaceWeight => weights(field, settings.interface_weight()),
        Field::MessageWeight => weights(field, settings.message().weight),
        Field::CodeWeight => weights(field, settings.code().weight),
        Field::InterfaceSize | Field::MessageSize | Field::CodeSize => number("px"),
        Field::MessageSpacing | Field::CodeSpacing => number("em"),
        Field::MessageHeight | Field::CodeHeight => number("×"),
    };
    let reset = restore((value != default).then_some(Event::Set(field, default)));
    let controls = row![reset, control].spacing(GAP).align_y(Center);
    let controls = if field.is_weight() {
        controls.into()
    } else {
        steppers(field, value, controls.into())
    };
    let label = text::role(label, theme::TEXT_BASE, icedcn::Weight::Medium, Tone::Body);
    row![label.width(Fill), controls]
        .width(Fill)
        .align_y(Center)
        .spacing(8)
        .into()
}

fn weights(field: Field, chosen: Weight) -> Element<'static, Event> {
    let items = Weight::ALL.map(|weight| {
        menu::plain(weight.label(), Event::Set(field, weight.value())).chosen(weight == chosen)
    });
    let width = input_width() + GAP + UNIT;
    choice_at_width(chosen.label(), vec![Vec::from(items)], Some(width))
}

fn input_width() -> f32 {
    NUMBER.max(theme::interface(NUMBER))
}

fn number(
    label: &'static str,
    field: Field,
    value: f32,
    draft: Option<&str>,
    unit: &'static str,
) -> Element<'static, Event> {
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
        .width(input_width())
        .padding([5, 6]);
    row![input, text::label(unit).width(UNIT).align_x(iced::Right)]
        .spacing(GAP)
        .align_y(Center)
        .into()
}

/// Reserve the space so moving between the value and its steps never moves
/// the input. The buttons also appear when reached from the keyboard.
fn steppers(
    field: Field,
    value: f32,
    controls: Element<'static, Event>,
) -> Element<'static, Event> {
    let step = |label, delta, disabled| {
        let sign = text::role(label, 18.0, icedcn::Weight::Medium, Tone::Muted);
        button::square(sign, STEP)
            .on_press(Event::Set(field, rounded(value + delta)))
            .disabled(disabled)
    };
    let steps = row![
        step("−", -field.step(), value <= field.min()),
        step("+", field.step(), value >= field.max()),
    ];
    let base = container(controls).padding(padding::left(2.0 * STEP + GAP));
    layout::hover(base, layout::center_y(steps)).into()
}

/// Use the same precision on screen and after a step, including a step back
/// to the default message line height (22 / 15).
fn rounded(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use iced::keyboard::{Modifiers, key::Named};
    use iced::widget::Id;

    use super::*;
    use crate::{Widget, testing};

    #[test]
    fn the_scope_selector_accepts_arrows_and_takes_focus_out_of_the_field() {
        let view = |metric| {
            let selector = scopes([
                (
                    "Interface",
                    metric == Field::InterfaceSize,
                    Some(Field::InterfaceSize),
                ),
                (
                    "Messages",
                    metric == Field::MessageSize,
                    Some(Field::MessageSize),
                ),
                ("Code", metric == Field::CodeSize, Some(Field::CodeSize)),
            ]);
            let input = field("Font size", metric, Settings::default(), None)
                .map(|_| None)
                .boxed();
            super::column![selector, input].width(Fill).into()
        };
        let mut frames = testing::Frames::new((430.0, 120.0));
        let messages = || view(Field::MessageSize);
        frames.focus(messages(), 1);
        let right = testing::press_named(Modifiers::NONE, Named::ArrowRight);
        assert_eq!(frames.send(messages(), [right]), [Some(Field::CodeSize)]);

        frames.focus(messages(), 3);
        assert!(frames.is_focused(messages(), "Font size"));
        let code = frames.find(messages(), "Code").unwrap().center();
        let events = frames.send_at(messages(), testing::left_click(), code);
        assert!(events.contains(&Some(Field::CodeSize)));
        assert!(!frames.is_focused(view(Field::CodeSize), "Font size"));
    }

    #[test]
    fn the_step_buttons_are_reachable_without_a_pointer() {
        let metric = Field::MessageSize;
        let row = field("Font size", metric, Settings::default(), None);
        let mut ui = testing::view(row, (430.0, 80.0));
        testing::focus_next(&mut ui);
        testing::focus_next(&mut ui);
        testing::redraw(&mut ui);
        ui.tap_key(Named::Enter);
        assert!(ui.into_messages().any(|it| it == Event::Set(metric, 14.0)));
    }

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
            let input = ui.find(Id::new("Height")).unwrap().bounds();
            testing::hover(&mut ui, input.center_x(), input.center_y());
            assert_eq!(ui.find(Id::new("Height")).unwrap().bounds(), input);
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
    fn each_weight_menu_offers_named_choices_and_restores_its_own_default() {
        for (metric, initial) in [
            (Field::InterfaceWeight, Weight::Medium),
            (Field::MessageWeight, Weight::Medium),
            (Field::CodeWeight, Weight::Regular),
        ] {
            let mut settings = Settings::default();
            let row = field("Weight", metric, settings, None);
            let mut ui = testing::view(row, (430.0, 300.0));
            let cross = testing::symbol("x");
            assert!(ui.find(cross).is_err());
            ui.click(initial.label()).unwrap();
            testing::wait(&mut ui);
            for name in ["Regular", "Medium", "Semibold", "Bold"] {
                assert!(ui.find(name).is_ok());
            }
            ui.click("Bold").unwrap();
            assert_eq!(
                ui.into_messages().collect::<Vec<_>>(),
                [Event::Set(metric, 700.0)]
            );
            settings.set(metric, 700.0);
            let row = field("Weight", metric, settings, None);
            let mut ui = testing::view(row, (430.0, 300.0));
            ui.click(cross).unwrap();
            assert_eq!(
                ui.into_messages().collect::<Vec<_>>(),
                [Event::Set(metric, initial.value())]
            );
        }
    }

    #[test]
    fn the_weight_menu_arrow_stays_at_the_right_for_every_choice() {
        let mut settings = Settings::default();
        for weight in Weight::ALL {
            settings.set(Field::MessageWeight, weight.value());
            let row = field("Weight", Field::MessageWeight, settings, None);
            let mut ui = testing::view(row, (430.0, 80.0));
            let arrow = ui.find(testing::symbol("chevron_down")).unwrap().bounds();
            assert_eq!(arrow.x + arrow.width, 430.0 - 10.0);
        }
    }

    #[test]
    fn a_weight_can_be_chosen_from_the_keyboard() {
        let metric = Field::MessageWeight;
        let row = field("Weight", metric, Settings::default(), None);
        let mut ui = testing::view(row, (430.0, 300.0));
        testing::focus_next(&mut ui);
        ui.tap_key(Named::ArrowDown);
        testing::wait(&mut ui);
        assert!(ui.find("Regular").is_ok());
        ui.tap_key(Named::Enter);
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Event::Set(metric, 400.0)]
        );
    }

    #[test]
    fn narrow_controls_stay_separate_at_the_largest_interface_size() {
        let label = "Message Letter Spacing";
        let metric = Field::MessageSpacing;
        let mut settings = Settings::default();
        settings.set(Field::InterfaceSize, Field::InterfaceSize.max());
        settings.set(Field::InterfaceWeight, Weight::Bold.value());
        settings.set(metric, metric.max());
        settings.set(Field::MessageWeight, 600.0);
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
            let row = settings
                .with(|| field("Message Font Weight", Field::MessageWeight, settings, None));
            let mut ui = testing::view(row, (width, 110.0));
            let weight = ui.find("Semibold").unwrap().bounds();
            let arrow = ui.find(testing::symbol("chevron_down")).unwrap().bounds();
            assert!(
                weight.height < 25.0 && weight.x + weight.width < arrow.x,
                "{weight:?}"
            );
            assert_eq!(ui.find(cross).unwrap().bounds().x, reset.x);
            assert!(weight.x > reset.x + reset.width && weight.x + weight.width <= width);
        }
    }
}
