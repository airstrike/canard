//! The buttons of the app, in all their shapes and styles.

use std::borrow::Cow;

use iced::mouse::Interaction;
use iced::widget::Text;
use icedcn::Weight;
use icedcn::widget::button::button;

use super::{Tone, View, container, glyph, text};
use crate::{Fill, Shrink, Theme, layout, padding, theme};

/// A button around content of any kind.
pub type Button<'a, Message> = icedcn::widget::Button<'a, Message, View<'a, Message>>;

/// The main action of a form.
pub fn primary<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    labeled(label, Tone::Inherit).style(theme::button::primary)
}

/// The secondary button, next to a primary one.
pub fn secondary<'a, Message: 'a>(label: impl Into<Cow<'a, str>>) -> Button<'a, Message> {
    labeled(label, Tone::Inherit).style(theme::button::secondary)
}

/// An action that signs out or destroys something.
pub fn danger<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    labeled(label, Tone::Inherit).style(theme::button::danger)
}

/// A button without a background, for leaving a form or a dialog.
pub fn cancel<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    labeled(label, Tone::Muted).style(theme::button::quiet)
}

/// A smaller secondary button, placed beside the thing it acts on.
pub fn small<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    let label = text::role(label, theme::TEXT_BASE, Weight::Medium, Tone::Inherit);
    chip(label)
        .height(34)
        .padding(padding::horizontal(14))
        .style(theme::button::secondary)
}

/// [`small`], for an action that signs out or destroys something.
pub fn small_danger<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    small(label).style(theme::button::danger)
}

/// A square button around a muted icon.
pub fn icon<'a, Message: 'a>(icon: Text<'a, Theme>) -> Button<'a, Message> {
    square(glyph(icon).size(18.0).tone(Tone::Muted), ICON)
}

/// The width and height of a round button.
pub(super) const ROUND: f32 = 28.0;

/// A round button around a muted icon, for the bar with the signed-in user.
pub fn round<'a, Message: 'a>(icon: Text<'a, Theme>) -> Button<'a, Message> {
    square(glyph(icon).size(18.0).tone(Tone::Muted), ROUND).style(theme::button::disc)
}

/// A button without a background or padding, such as a link.
pub(super) fn bare<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Button<'a, Message> {
    button(content.into())
        .width(Shrink)
        .height(Shrink)
        .padding(0)
        .interaction(Interaction::Pointer)
        .translate(false)
        .style(theme::button::bare)
}

/// The width and height of an icon button.
pub(super) const ICON: f32 = 32.0;

/// A square button of a given size.
pub(super) fn square<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
    size: f32,
) -> Button<'a, Message> {
    button(content.into())
        .square()
        .height(size)
        .translate(false)
        .style(theme::button::quiet)
}

/// A small button that is as wide as its content.
pub(super) fn chip<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Button<'a, Message> {
    button(content.into())
        .height(28)
        .padding(padding::horizontal(theme::MARGIN))
        .translate(false)
        .style(theme::button::quiet)
}

/// A button across the available width, with its content at the left.
pub(super) fn row<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Button<'a, Message> {
    button(container(content.into()).width(Fill).into())
        .width(Fill)
        .height(theme::ROW - 2.0)
        .padding(padding::horizontal(theme::MARGIN))
        .translate(false)
        .animate_hover(false)
}

/// A card of a given height that is one large button.
pub(super) fn block<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
    height: impl Into<iced::Length>,
) -> Button<'a, Message> {
    button(container(content.into()).width(Fill).into())
        .width(Fill)
        .height(height)
        .padding(padding::horizontal(12))
        .interaction(Interaction::Pointer)
        .translate(false)
        .animate_hover(false)
}

fn labeled<'a, Message: 'a>(label: impl Into<Cow<'a, str>>, tone: Tone) -> Button<'a, Message> {
    let label: Cow<'a, str> = label.into();
    let label = text::role(label, theme::TEXT_BASE, Weight::Medium, tone);
    button(layout::center_x(label).into())
        .width(Fill)
        .height(40)
        .translate(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Element;
    use iced_test::simulator;

    #[test]
    fn a_button_publishes_its_message_when_clicked() {
        for button in [primary("Go"), secondary("Go"), cancel("Go"), danger("Go")] {
            let mut ui = simulator(Element::from(button.on_press("pressed")));
            ui.click("Go").unwrap();
            let messages: Vec<_> = ui.into_messages().collect();
            assert_eq!(messages, ["pressed"]);
        }
    }

    #[test]
    fn a_disabled_button_publishes_nothing() {
        let mut ui = simulator(Element::from(
            primary("Sign In").on_press(()).disabled(true),
        ));
        ui.click("Sign In").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn an_icon_button_publishes_its_message_when_clicked() {
        let mut ui = simulator(Element::from(icon(crate::icon::x()).on_press(())));
        ui.click(crate::testing::symbol("x")).unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }
}
