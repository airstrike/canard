//! Lists to switch between, by their names on a line.

mod keys;

use icedcn::Weight;

use super::{Tone, View, button, column, container, divider, row, text};
use crate::{Element, Fill, layout, padding, theme};

/// The height of a tab above what it belongs to.
const HEIGHT: f32 = 36.0;
/// The line below the open one.
const LINE: f32 = 2.0;
/// At both sides of a name, where it can be pressed too.
const INSET: f32 = 10.0;

/// Tabs on a line across the content below. Each has a name, whether it is the
/// open one, and what it publishes.
pub fn tabs<'a, Message: Clone + 'static>(
    tabs: impl IntoIterator<Item = (&'a str, bool, Message)>,
) -> Element<'a, Message> {
    let line = column![strip(tabs, HEIGHT), divider::card()].width(Fill);
    container(line)
        .padding(padding::bottom(4))
        .width(Fill)
        .into()
}

/// The same for a bar of this height that has a line of its own.
pub(super) fn strip<'a, Message: Clone + 'static>(
    tabs: impl IntoIterator<Item = (&'a str, bool, Message)>,
    height: f32,
) -> Element<'a, Message> {
    let mut messages = Vec::new();
    let mut buttons: Vec<View<'a, Message>> = Vec::new();
    for (name, active, on_press) in tabs {
        messages.push(on_press.clone());
        let name = text::role(name, theme::TEXT_BODY, Weight::Medium, Tone::Inherit);
        // In the middle of the bar, as if there was no line.
        let name = container(name)
            .padding(padding::top(LINE))
            .center_y(height - LINE);
        let line = container(layout::space().height(LINE))
            .width(Fill)
            .style(theme::container::tab(active));
        let button = button::chip(column![name, line])
            .height(height)
            .padding(padding::horizontal(INSET))
            .focus_border(2, |theme| theme.neutral.ring)
            .style(theme::button::tab(active))
            .on_press(on_press);
        buttons.push(button.into());
    }
    // The first name starts where the content does.
    let row = container(row(buttons)).padding(padding::horizontal(-INSET));
    keys::arrows(row.into(), messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::{Modifiers, key::Named};

    #[test]
    fn arrow_keys_go_from_tab_to_tab() {
        let view = || tabs([("One", true, 1), ("Two", false, 2), ("Three", false, 3)]);
        let mut frames = testing::Frames::new((400.0, 60.0));
        let mut press = |name| frames.send(view(), [testing::press_named(Modifiers::NONE, name)]);
        assert!(press(Named::ArrowRight).is_empty(), "nothing has the focus");

        frames.focus(view(), 0);
        let mut press = |name| frames.send(view(), [testing::press_named(Modifiers::NONE, name)]);
        for (name, opened) in [
            (Named::ArrowRight, 2),
            (Named::ArrowRight, 3),
            (Named::ArrowRight, 1),
            (Named::ArrowLeft, 3),
            (Named::Home, 1),
            (Named::End, 3),
        ] {
            assert_eq!(press(name), [opened], "{name:?}");
        }
    }
}
