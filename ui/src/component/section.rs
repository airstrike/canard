//! The heading above a group of rows.

use std::borrow::Cow;

use super::{Tone, button, container, context, glyph, row, text};
use crate::{Center, Element, Fill, icon, padding, theme};

/// The heading of a group of rows, with an optional count.
pub struct Label<'a> {
    name: Cow<'a, str>,
    count: Option<usize>,
}

/// A heading with this name.
pub fn label<'a>(name: impl Into<Cow<'a, str>>) -> Label<'a> {
    Label {
        name: name.into(),
        count: None,
    }
}

/// The space above rows that have no heading.
pub fn top<'a, Message: 'a>() -> Element<'a, Message> {
    container(crate::layout::space().height(theme::MARGIN)).into()
}

/// The heading of a group of rows. Pressing it collapses or expands the group.
pub fn group<'a, Message: Clone + 'static>(
    name: impl Into<Cow<'a, str>>,
    is_open: bool,
    on_toggle: Message,
    on_context: Message,
) -> Element<'a, Message> {
    let name: Cow<'a, str> = name.into();
    let mark = if is_open {
        icon::chevron_down()
    } else {
        icon::chevron_right()
    };
    let heading = row![
        text::snug(text::label(name)),
        glyph(mark).size(12.0).tone(Tone::Muted)
    ]
    .spacing(4)
    .align_y(Center)
    .width(Fill);
    let button = button::row(heading)
        .height(26)
        .style(theme::button::heading)
        .on_press(on_toggle);
    let heading = context::target(button, on_context);
    container(Element::from(heading))
        .padding(padding::horizontal(theme::MARGIN).top(12.0))
        .width(Fill)
        .into()
}

impl<'a> Label<'a> {
    /// Show how many rows the group has.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    fn element<Message: 'a>(self) -> Element<'a, Message> {
        let words = match self.count {
            Some(count) => Cow::Owned(format!("{} \u{2014} {count}", self.name)),
            None => self.name,
        };
        super::container(text::label(words))
            .padding(
                padding::horizontal(2.0 * theme::MARGIN)
                    .top(18.0)
                    .bottom(6.0),
            )
            .into()
    }
}

super::element!(silent Label);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_count_follows_the_name() {
        let mut ui = simulator(Element::<()>::from(label("ACTIVE").count(3)));
        assert!(ui.find("ACTIVE \u{2014} 3").is_ok());
    }

    #[test]
    fn a_heading_toggles_its_group() {
        for is_open in [false, true] {
            let mut ui = simulator(group("Boats", is_open, (), ()));
            ui.click("Boats").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }
}
