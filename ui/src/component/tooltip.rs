//! The tooltip that names a control on hover or focus.

use std::borrow::Cow;
use std::time::Duration;

use icedcn::Weight;
use icedcn::widget;
use icedcn::widget::text::Wrapping;
pub use icedcn::widget::tooltip::Side;

use super::layer::hover;
use super::{Tone, View, text};
use crate::{Element, Widget, theme};

/// The gap between the tooltip and its trigger.
const GAP: f32 = 6.0;
/// The maximum number of characters on one line. This many fit into the widest
/// tooltip.
const LINE: usize = 36;
/// How long the pointer rests on a control before its tooltip opens.
const DELAY: Duration = Duration::from_millis(500);

/// Show `words` in a tooltip on this `side` of `trigger`, after that has been
/// hovered or focused for a moment.
pub(super) fn tooltip<'a, Message: 'a>(
    trigger: impl Into<View<'a, Message>>,
    side: Side,
    words: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    after(DELAY, trigger, side, words)
}

/// A tooltip that opens at once. It is for controls that look alike, such as
/// the tiles of the themes, where people read one name after another.
pub(super) fn immediate<'a, Message: 'a>(
    trigger: impl Into<View<'a, Message>>,
    side: Side,
    words: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    after(Duration::ZERO, trigger, side, words)
}

fn after<'a, Message: 'a>(
    delay: Duration,
    trigger: impl Into<View<'a, Message>>,
    side: Side,
    words: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    // The tooltip sets the color of its text. Short text must not wrap at all,
    // since a line that is exactly as wide as the tooltip could wrap anyway.
    let wrapping = if words.chars().count() > LINE {
        Wrapping::Word
    } else {
        Wrapping::None
    };
    let words =
        text::role(words, theme::TEXT_BASE, Weight::Medium, Tone::Inherit).wrapping(wrapping);
    let hint = widget::tooltip(trigger.into(), words)
        .side(side)
        .side_offset(GAP)
        .delay(delay)
        .padding([6, 10])
        .style(theme::container::hint);
    hover(hint).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{layout, testing};

    #[test]
    fn the_arrow_has_the_background_of_its_bubble() {
        for scale in [1, 2] {
            let spot = layout::space().width(100).height(40);
            let named = immediate(Element::from(spot.boxed()), Side::Bottom, "Name");
            let theme = testing::theme();
            let shown = testing::picture::<()>(
                named,
                (100.0, 100.0),
                Some((50.0, 20.0)),
                &theme,
                scale as f32,
            );
            let color = |x: usize, y: usize| {
                let start = (y * scale * shown.width as usize + x * scale) * 4;
                shown.pixels[start..start + 3].to_vec()
            };
            // icedcn paints the arrow on a 2x grid in headless views.
            // Downsampling its half-pixel strips in Vello can darken the
            // arrow by three levels. At 2x both renderers match exactly.
            let arrow = color(50, 44);
            let inside = color(50, 49);
            let tolerance = if scale == 1 && shown.software { 3 } else { 0 };
            assert!(
                arrow
                    .iter()
                    .zip(&inside)
                    .all(|(a, b)| a.abs_diff(*b) <= tolerance)
            );
            assert_eq!(color(50, 46), arrow, "the arrow interrupts the border");
            assert_ne!(color(40, 46), inside, "the line goes on beside it");
        }
    }

    #[test]
    fn a_tooltip_opens_after_the_pointer_has_rested_on_its_control() {
        use std::time::Instant;

        use iced::{Event, window};

        let spot = || Element::from(layout::space().width(100).height(40).boxed());
        let delayed = tooltip(spot(), Side::Bottom, "Name");
        let at_once = immediate(spot(), Side::Bottom, "Name");
        for (named, is_open) in [(delayed, false), (at_once, true)] {
            let mut ui = testing::view::<()>(named, (200.0, 200.0));
            testing::hover(&mut ui, 50.0, 20.0);
            let frame = window::Event::RedrawRequested(Instant::now());
            let _ = ui.simulate([Event::Window(frame)]);
            assert_eq!(ui.find("Name").is_ok(), is_open);
            testing::rest(&mut ui, 50.0, 20.0);
            assert!(ui.find("Name").is_ok());
        }
    }

    #[test]
    fn only_long_words_take_more_than_one_line() {
        let height = |words: &'static str| {
            let spot = layout::space().width(48).height(48);
            let named = immediate(Element::from(spot.boxed()), Side::Right, words);
            let mut ui = testing::view::<()>(named, (600.0, 200.0));
            testing::hover(&mut ui, 24.0, 24.0);
            testing::wait(&mut ui);
            ui.find(words).unwrap().bounds().height
        };
        let line = height("Name");
        for words in [
            "Add an organization",
            "Direct Messages",
            "Catppuccin Macchiato",
            "Finish your current message first",
        ] {
            assert_eq!(height(words), line, "{words}");
        }
        assert!(height("Ada, Grace, Barbara, Katherine, Margaret, Radia and Frances") > line);
    }

    #[test]
    fn a_tooltip_does_not_capture_escape() {
        use super::super::column;
        use super::super::listener::{is_escape, listener};
        use iced::keyboard::key::Named;

        let spot = layout::space().width(100).height(40);
        let named = immediate(Element::from(spot.boxed()), Side::Bottom, "Name");
        let window = column([View::from(named)]).width(200).height(200);
        let window = listener(window.into(), |event, _| is_escape(event).then_some("left"));
        let mut ui = testing::view(window.boxed(), (200.0, 200.0));
        testing::hover(&mut ui, 50.0, 20.0);
        testing::wait(&mut ui);
        assert!(ui.find("Name").is_ok());
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["left"]);
    }
}
