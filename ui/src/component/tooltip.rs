//! The tooltip that names a control on hover or focus.

use std::borrow::Cow;

use icedcn::Weight;
use icedcn::widget;
use icedcn::widget::text::Wrapping;
pub use icedcn::widget::tooltip::Side;

use super::layer::passing;
use super::{Tone, View, text};
use crate::{Element, Widget, theme};

/// The gap between the tooltip and its trigger.
const GAP: f32 = 6.0;
/// The maximum number of characters on one line. This many fit into the widest
/// tooltip.
const LINE: usize = 36;

/// Show `words` in a tooltip on this `side` of `trigger`, while that is hovered
/// or focused.
pub(super) fn tooltip<'a, Message: 'a>(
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
        .padding([6, 10])
        .style(theme::container::hint);
    passing(hint).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{layout, testing};

    #[test]
    fn the_arrow_has_the_ground_of_its_bubble() {
        let spot = layout::space().width(100).height(40);
        let named = tooltip(Element::from(spot.boxed()), Side::Bottom, "Name");
        let theme = testing::theme();
        let shown = testing::picture::<()>(named, (100.0, 100.0), Some((50.0, 20.0)), &theme, 1.0);
        let color = |x: usize, y: usize| {
            let start = (y * shown.width as usize + x) * 4;
            shown.pixels[start..start + 3].to_vec()
        };
        // Compare pixels in the arrow, on the border it interrupts, and inside
        // the tooltip.
        assert_eq!(color(50, 44), color(50, 49));
        assert_eq!(color(50, 46), color(50, 49));
        assert_ne!(color(40, 46), color(50, 49), "the line goes on beside it");
    }

    #[test]
    fn only_long_words_take_more_than_one_line() {
        let height = |words: &'static str| {
            let spot = layout::space().width(48).height(48);
            let named = tooltip(Element::from(spot.boxed()), Side::Right, words);
            let mut ui = testing::view::<()>(named, (600.0, 200.0));
            testing::hover(&mut ui, 24.0, 24.0);
            testing::settle(&mut ui);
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
    fn a_hint_leaves_escape_to_the_window() {
        use super::super::column;
        use super::super::listener::{is_escape, listener};
        use iced::keyboard::key::Named;

        let spot = layout::space().width(100).height(40);
        let named = tooltip(Element::from(spot.boxed()), Side::Bottom, "Name");
        let window = column([View::from(named)]).width(200).height(200);
        let window = listener(window.into(), |event, _| is_escape(event).then_some("left"));
        let mut ui = testing::view(window.boxed(), (200.0, 200.0));
        testing::hover(&mut ui, 50.0, 20.0);
        testing::settle(&mut ui);
        assert!(ui.find("Name").is_ok());
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["left"]);
    }
}
