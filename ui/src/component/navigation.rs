//! The rows of the channel sidebar.

use std::borrow::Cow;

use icedcn::Weight;

use super::conversation::Channel;
use super::{Tone, View, button, connector, container, row, text, unread};
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Channel(Channel),
    Topic(Place),
}

/// A channel, forum or topic to open.
pub struct Row<'a, Message> {
    kind: Kind,
    name: Cow<'a, str>,
    active: bool,
    open: bool,
    muted: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Option<Message>,
}

/// A channel, with the mark of its kind.
pub fn channel<'a, Message>(kind: Channel, name: impl Into<Cow<'a, str>>) -> Row<'a, Message> {
    Row::new(Kind::Channel(kind), name.into())
}

/// A topic at this place among those of its channel, joined to that by a line.
pub fn topic<'a, Message>(name: impl Into<Cow<'a, str>>, place: Place) -> Row<'a, Message> {
    Row::new(Kind::Topic(place), name.into())
}

/// Where a topic is among those that its channel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    index: usize,
    count: usize,
}

impl Place {
    /// The one with this `index` out of `count`.
    pub fn new(index: usize, count: usize) -> Self {
        Self { index, count }
    }

    /// Whether no other topic follows.
    fn is_last(self) -> bool {
        self.index + 1 >= self.count
    }
}

impl<'a, Message> Row<'a, Message> {
    fn new(kind: Kind, name: Cow<'a, str>) -> Self {
        Self {
            kind,
            name,
            active: false,
            open: false,
            muted: false,
            is_unread: false,
            mentions: 0,
            on_press: None,
        }
    }

    /// Whether this is the open conversation.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Whether this is open beside the active one.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Whether the signed-in person does not want to hear of it.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Whether something in it is unread, which makes it stand out.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Say how many unread messages mention the signed-in person.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }

    /// Set the message published when the row is pressed. Without one the row
    /// is disabled.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    fn tone(&self) -> Tone {
        if self.active || self.is_unread {
            Tone::Title
        } else if self.open {
            Tone::Body
        } else if self.muted {
            Tone::Faint
        } else {
            Tone::Muted
        }
    }
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        const ICON: f32 = 18.0;

        let tone = self.tone();
        let mark = match self.kind {
            Kind::Channel(channel) => Some(channel.glyph()),
            Kind::Topic { .. } => None,
        };
        let size = match self.kind {
            Kind::Topic { .. } => theme::TEXT_BASE,
            _ => theme::TEXT_BODY,
        };
        let weight = if self.is_unread {
            Weight::Semibold
        } else {
            Weight::Medium
        };
        let name = text::mixed(self.name, size, weight, tone);
        // Only the name of what is unread stands out, and not its mark.
        let mark_tone = if self.active || !self.is_unread {
            tone
        } else {
            Tone::Muted
        };
        let name = match unread::badge(self.mentions) {
            Some(count) => row![name, count]
                .spacing(theme::MARGIN)
                .align_y(Center)
                .width(Fill)
                .into(),
            None => name,
        };
        let content: View<'a, Message> = match mark {
            Some(mark) => row![mark.size(ICON).tone(mark_tone), name]
                .spacing(theme::ROW_LABEL - theme::MARGIN - ICON)
                .align_y(Center)
                .width(Fill)
                .into(),
            None => name,
        };
        let button = button::row(content)
            .style(theme::button::row(self.active))
            .disabled(self.on_press.is_none())
            .on_press_maybe(self.on_press);

        let row: View<'a, Message> = match self.kind {
            Kind::Topic(place) => {
                // The line runs down in the middle of the channel's icon, from
                // below the channel's surface to where the topic's starts.
                let gutter = theme::ROW_LABEL;
                let x = theme::MARGIN + theme::MARGIN + ICON / 2.0 - 1.0;
                row![
                    connector::below(x, (gutter, theme::ROW), !place.is_last()).boxed(),
                    button
                ]
                .align_y(Center)
                .width(Fill)
                .into()
            }
            _ => container(button)
                .padding(padding::left(theme::MARGIN))
                .width(Fill)
                .center_y(theme::ROW)
                .into(),
        };
        let row = container(row)
            .padding(padding::right(theme::MARGIN))
            .width(Fill);
        if self.is_unread && !self.active {
            layout::stack![Element::from(row), unread::edge(unread::DOT)].boxed()
        } else {
            row.into()
        }
    }
}

super::element!(Row);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_row_publishes_its_message_when_clicked() {
        for row in [
            channel(Channel::Public, "general"),
            channel(Channel::Forum, "general"),
            topic("general", Place::new(0, 1)),
        ] {
            let mut ui = simulator(Element::from(row.on_press(())));
            ui.click("general").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn what_is_unread_stands_out_and_can_still_be_pressed() {
        let row = || channel(Channel::Public, "general").on_press(());
        assert_ne!(row().tone(), row().unread(true).tone());
        assert_eq!(
            row().muted(true).tone(),
            row().muted(true).mentions(2).tone()
        );
        let mut ui = simulator(Element::from(row().unread(true).mentions(2)));
        ui.click("general").unwrap();
        ui.click("2").unwrap();
        assert_eq!(ui.into_messages().count(), 2);
    }

    #[test]
    fn a_topic_lines_up_with_the_name_of_its_channel() {
        let left = |row: Row<'_, ()>| {
            let mut ui = simulator(Element::from(row));
            ui.find("name").unwrap().bounds().x
        };
        assert_eq!(
            left(topic("name", Place::new(0, 1))),
            left(channel(Channel::Public, "name"))
        );
    }

    #[test]
    fn the_line_to_a_topic_starts_below_the_surface_of_its_channel() {
        let rows = crate::component::column![
            Element::<()>::from(channel(Channel::Public, "").active(true)),
            Element::from(topic("", Place::new(0, 2)).active(true)),
            Element::from(topic("", Place::new(1, 2))),
        ]
        .width(Fill);
        let size = (200.0, 3.0 * theme::ROW);
        let theme = crate::testing::theme();
        let picture = crate::testing::picture(rows.into(), size, None, &theme, 1.0);
        let at = |x: usize, y: usize| {
            let start = (y * picture.width as usize + x) * 4;
            &picture.pixels[start..start + 4]
        };
        let row = theme::ROW as usize;
        // In the middle of the icon, and beside that.
        let (line, beside) = (25, 36);
        for y in row - 6..row {
            assert_eq!(at(line, y), at(beside, y), "nothing is on the surface");
        }
        for y in row..2 * row + row / 2 - 6 {
            assert_ne!(at(line, y), at(4, y), "the line has no gap at {y}");
        }
        // The surface of a topic is all of one color too.
        let middle = row + row / 2;
        let inside = theme::ROW_LABEL as usize + 1;
        assert_eq!(at(inside, middle), at(150, middle));
        assert_ne!(at(inside - 2, middle), at(inside - 2, row + 4));
    }

    #[test]
    fn a_row_without_a_message_ignores_clicks() {
        let mut ui = simulator(Element::<()>::from(channel(Channel::Public, "general")));
        ui.click("general").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn an_active_row_renders_and_stands_out() {
        let row = channel(Channel::Public, "general").active(true);
        assert_ne!(row.tone(), channel::<()>(Channel::Public, "general").tone());
        let mut ui = simulator(Element::from(row.on_press(())));
        ui.draw(&crate::testing::theme());
        assert!(ui.find("general").is_ok());
    }
}
