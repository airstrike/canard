//! The strip above the composer that says which topic a message goes to.
//! Pressing it opens a list above it, for choosing or creating another topic.

use std::borrow::Cow;

use iced::widget::Id;
use icedcn::Weight;
use icedcn::widget::popover::{self, Align, Side, popover};

use super::layer::top;
use super::listener::{is_escape, listener};
use super::switcher::{Step, step};
use super::{Tone, View, button, column, container, entry, glyph, reveal, row, scroll_area, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The id of the list.
const LIST: &str = "topics to write to";
/// The width of the list.
const WIDTH: f32 = 320.0;
/// The height of a row.
const ROW: f32 = 34.0;
/// How many rows show at most without scrolling.
const MAX: usize = 8;

/// The topic that a message goes to.
pub struct Destination<'a, Message> {
    topic: Option<Cow<'a, str>>,
    on_open: Message,
    on_close: Message,
    choice: Option<Choice<'a, Message>>,
}

/// Say that a message goes to `topic`, or that a topic has to be chosen.
/// `on_open` is published to open the list of topics, and `on_close` to close
/// it.
pub fn destination<'a, Message>(
    topic: Option<impl Into<Cow<'a, str>>>,
    on_open: Message,
    on_close: Message,
) -> Destination<'a, Message> {
    Destination {
        topic: topic.map(Into::into),
        on_open,
        on_close,
        choice: None,
    }
}

/// The list for choosing a topic.
#[derive(Clone)]
pub struct Choice<'a, Message> {
    /// The id of the search field. It has to differ between lists that are open
    /// at the same time.
    pub name: &'static str,
    /// The text in the search field.
    pub query: &'a str,
    pub on_query: fn(String) -> Message,
    pub rows: Vec<Row<'a, Message>>,
    /// The index of the selected row, which Enter chooses.
    pub active: usize,
    /// The number of rows without a search. The list keeps the height for them,
    /// so that the search field above it doesn't move.
    pub count: usize,
}

/// A topic in the list.
#[derive(Clone)]
pub struct Row<'a, Message> {
    pub kind: Kind,
    pub name: Cow<'a, str>,
    /// Published to select this row, so that Enter chooses it.
    pub on_reach: Message,
    pub on_choose: Message,
}

/// What kind of topic a row is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Topic,
    /// The topic that the message goes to at the moment.
    Current,
    /// A topic that doesn't exist yet.
    New,
}

/// Focus the search field with this name.
pub fn focus<Message: Send + 'static>(name: &'static str) -> Task<Message> {
    iced::widget::operation::focus(Id::new(name))
}

/// Scroll the list to the row at this position.
pub fn reveal<Message: Send + 'static>(position: usize) -> Task<Message> {
    reveal::span(Id::new(LIST), position as f32 * ROW, ROW)
}

impl<'a, Message: Clone + 'static> Destination<'a, Message> {
    /// Set the list of topics to show. It is open while there is one.
    pub fn choice(mut self, choice: Option<Choice<'a, Message>>) -> Self {
        self.choice = choice;
        self
    }

    fn element(self) -> Element<'a, Message> {
        let (label, name, tone) = match self.topic {
            Some(topic) => ("Posting in", topic, Tone::Title),
            None => ("No topic selected", "Choose a topic".into(), Tone::Accent),
        };
        let is_open = self.choice.is_some();
        let (on_open, on_close) = (self.on_open, self.on_close.clone());
        let on_escape = self.on_close;
        let trigger = move |handle: &popover::Handle| handle.trigger(chip(name.clone(), tone));
        let content = move |_: &popover::Handle| match self.choice.clone() {
            Some(choice) => {
                let on_escape = on_escape.clone();
                // This includes Escape in the search field, although the field
                // captures it.
                let list = listener(choice.element(), move |event, _| {
                    is_escape(event).then(|| on_escape.clone())
                });
                View::from(list.boxed())
            }
            None => row![].into(),
        };
        let list = popover(trigger, content)
            .open(is_open)
            .on_open_change(move |opens| if opens { &on_open } else { &on_close }.clone())
            .side(Side::Top)
            .align(Align::Start)
            .side_offset(theme::MARGIN)
            .width(WIDTH);
        // Keep the keyboard from the rest of the window while the list is open.
        let chip: Element<'a, Message> = if is_open {
            top(list).boxed()
        } else {
            list.into()
        };
        let strip = row![text::label(label), chip]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill);
        container(strip)
            .padding(padding::vertical(6).left(16).right(8))
            .width(Fill)
            .into()
    }
}

/// The button with the name of the topic.
fn chip<'a, Message: Clone + 'static>(name: Cow<'a, str>, tone: Tone) -> View<'a, Message> {
    button::chip(
        row![
            glyph(icon::message_square()).size(14.0).tone(Tone::Muted),
            text::role(name, theme::TEXT_LABEL, Weight::Semibold, tone),
            glyph(icon::chevron_down()).size(14.0).tone(Tone::Muted),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .style(theme::button::topic)
    .into()
}

impl<'a, Message: Clone + 'static> Choice<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let active = self.active;
        let on_enter = self.rows.get(active).map(|row| row.on_choose.clone());
        let messages: Vec<Message> = self.rows.iter().map(|row| row.on_reach.clone()).collect();
        let field = entry::search(
            self.name,
            "Find or create a topic",
            self.query,
            self.on_query,
            on_enter,
        );
        let field = listener(field, move |event, _| {
            let count = messages.len().max(1);
            let next = match step(event)? {
                Step::Up => (active + count - 1) % count,
                Step::Down => (active + 1) % count,
            };
            messages.get(next).cloned()
        });
        let is_empty = self.rows.is_empty();
        let height = self.rows.len().max(self.count).min(MAX) as f32 * ROW;
        let rows = self.rows.into_iter().enumerate();
        let rows = rows.map(|(index, row)| View::from(row.element(index == active)));
        let list: View<'a, Message> = if is_empty {
            layout::center_x(text::small("No topics found"))
                .center_y(height)
                .into()
        } else {
            scroll_area(column(rows).width(Fill))
                .id(LIST)
                .width(Fill)
                .height(height)
                .into()
        };
        column![field.boxed(), list]
            .spacing(theme::MARGIN)
            .width(Fill)
            .into()
    }
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    fn element(self, is_active: bool) -> Element<'a, Message> {
        let (sign, name) = match self.kind {
            Kind::New => (icon::plus(), format!("Create \"{}\"", self.name).into()),
            Kind::Topic | Kind::Current => (icon::message_square(), self.name),
        };
        let name = text::role(name, theme::TEXT_LABEL, Weight::Medium, Tone::Title);
        let check = (self.kind == Kind::Current)
            .then(|| glyph(icon::check()).size(16.0).tone(Tone::Title).into());
        let content = [
            glyph(sign).size(16.0).tone(Tone::Muted).into(),
            View::from(text::line(name)),
        ];
        let content = row(content.into_iter().chain(check))
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill);
        button::row(content)
            .height(ROW)
            .style(theme::button::section(is_active))
            .on_press(self.on_choose)
            .into()
    }
}

super::element!(Destination);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout;
    use crate::testing;
    use iced::keyboard::Modifiers;
    use iced::keyboard::key::Named;
    use iced_test::futures::futures::executor::block_on;

    const SIZE: (f32, f32) = (500.0, 500.0);

    /// The strip at the bottom of a window, with the list of these topics.
    fn window(rows: &[(Kind, &'static str)], active: usize) -> Element<'static, String> {
        let rows = rows.iter().map(|(kind, name)| Row {
            kind: *kind,
            name: (*name).into(),
            on_reach: format!("reach {name}"),
            on_choose: format!("choose {name}"),
        });
        let rows: Vec<_> = rows.collect();
        let choice = (!rows.is_empty()).then_some(Choice {
            name: "topic",
            query: "",
            on_query: |query| query,
            count: rows.len(),
            rows,
            active,
        });
        let strip = destination(Some("lunch"), "open".into(), "close".into()).choice(choice);
        let room = layout::space().height(Fill);
        super::column![room.boxed(), strip].height(Fill).into()
    }

    const ROWS: &[(Kind, &str)] = &[
        (Kind::Current, "general chat"),
        (Kind::Topic, "tea"),
        (Kind::New, "ferries"),
    ];

    #[test]
    fn a_message_says_where_it_goes_or_that_it_needs_a_topic() {
        for (topic, words) in [(Some("lunch"), "lunch"), (None, "Choose a topic")] {
            let strip = destination(topic, "open", "close");
            let mut ui = testing::view(strip.into(), SIZE);
            ui.click(words).unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open"]);
        }
    }

    #[test]
    fn the_topic_is_changed_with_the_keyboard() {
        let mut ui = testing::view(window(&[], 0), SIZE);
        testing::focus_next(&mut ui);
        let _ = ui.tap_key(Named::Enter);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open"]);
    }

    #[test]
    fn the_topics_are_listed_above_the_strip_below_the_field() {
        let mut ui = testing::view(window(ROWS, 0), SIZE);
        testing::wait(&mut ui);
        let mut y = |words: &str| ui.find(words).unwrap().bounds().y;
        let below = [
            y("general chat"),
            y("tea"),
            y("Create \"ferries\""),
            y("Posting in"),
        ];
        assert!(below.is_sorted(), "{below:?}");
    }

    #[test]
    fn keys_move_the_choice_and_make_it() {
        let mut frames = testing::Frames::new(SIZE);
        let view = || window(ROWS, 0);
        frames.send(view(), []);
        block_on(frames.run(view, focus("topic")));
        assert!(frames.is_focused(view(), "topic"));
        let none = Modifiers::empty();
        let keys = [
            Named::ArrowDown,
            Named::ArrowUp,
            Named::Enter,
            Named::Escape,
        ];
        let sent = frames.send(view(), keys.map(|key| testing::press_named(none, key)));
        let expected = ["reach tea", "reach ferries", "choose general chat", "close"];
        assert_eq!(sent, expected);
    }

    #[test]
    fn a_press_chooses_a_topic_and_one_outside_closes_the_list() {
        let pressed = |press: fn(&mut testing::View<'_, String>)| {
            let mut ui = testing::view(window(ROWS, 0), SIZE);
            testing::wait(&mut ui);
            press(&mut ui);
            ui.into_messages().collect::<Vec<_>>()
        };
        let chosen = pressed(|ui| drop(ui.click("tea").unwrap()));
        assert_eq!(chosen, ["choose tea"]);
        let elsewhere = pressed(|ui| testing::click(ui, 450.0, 20.0));
        assert_eq!(elsewhere, ["close"]);
        let again = pressed(|ui| drop(ui.click("lunch").unwrap()));
        assert_eq!(again, ["close"]);
    }
}
