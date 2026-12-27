//! The threads of a chat: the line where one starts, the list of all threads,
//! and the form for a new one.

pub mod form;
pub mod list;

use std::borrow::Cow;

use icedcn::{Top, Weight};

pub use form::{Form, form};
pub use list::{Card, FACE, List, card, heading, list};

use super::{
    Avatar, Glyph, Tone, View, button, column, connector, container, glyph, message, row, text,
    toolbar, unread,
};
use crate::{Alignment, Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The icon for threads.
pub(super) fn mark<'a>() -> Glyph<'a> {
    glyph(icon::spool()).tone(Tone::Muted)
}

/// A person who wrote in a thread.
pub struct Person<'a> {
    avatar: Avatar<'a>,
    name: Cow<'a, str>,
    tone: Tone,
}

/// A person with their `avatar`, and the `tone` of their name.
pub fn person<'a>(avatar: Avatar<'a>, name: impl Into<Cow<'a, str>>, tone: Tone) -> Person<'a> {
    Person {
        avatar,
        name: name.into(),
        tone,
    }
}

impl<'a> Person<'a> {
    fn avatar(self) -> (Avatar<'a>, text::Text<'a>) {
        let name = text::role(self.name, theme::TEXT_BASE, Weight::Semibold, self.tone);
        (self.avatar.size(theme::AVATAR_QUOTE), text::snug(name))
    }
}

/// The line in a chat that says that someone started a thread, with a small
/// card that opens it.
pub struct Start<'a, Message> {
    title: Cow<'a, str>,
    author: (Cow<'a, str>, Tone),
    time: Cow<'a, str>,
    count: Cow<'a, str>,
    latest: (Person<'a>, Cow<'a, str>, String),
    is_compact: bool,
    hides_timestamps: bool,
    is_open: bool,
    is_unread: bool,
    mentions: usize,
    on_open: Message,
    on_all: Message,
}

/// Say that the `author` started a thread with this `title` at this `time`. The
/// card shows `count`, the number of messages, and the `latest` one: who wrote
/// it, its text, and how long ago. `on_open` opens the thread, and `on_all` the
/// list of all threads.
pub fn start<'a, Message>(
    title: impl Into<Cow<'a, str>>,
    author: (impl Into<Cow<'a, str>>, Tone),
    time: impl Into<Cow<'a, str>>,
    count: impl Into<Cow<'a, str>>,
    latest: (Person<'a>, impl Into<Cow<'a, str>>, String),
    on_open: Message,
    on_all: Message,
) -> Start<'a, Message> {
    let (person, words, ago) = latest;
    Start {
        title: title.into(),
        author: (author.0.into(), author.1),
        time: time.into(),
        count: count.into(),
        latest: (person, words.into(), ago),
        is_compact: false,
        hides_timestamps: false,
        is_open: false,
        is_unread: false,
        mentions: 0,
        on_open,
        on_all,
    }
}

impl<'a, Message> Start<'a, Message> {
    /// Use tighter spacing and omit the avatar of the latest author.
    pub fn compact(mut self, is_compact: bool) -> Self {
        self.is_compact = is_compact;
        self
    }

    /// Show the start time and the latest activity only on hover.
    pub fn hide_timestamps(mut self, hide: bool) -> Self {
        self.hides_timestamps = hide;
        self
    }

    /// Whether this thread is open, which highlights its card.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Whether the thread has unread messages, which makes its title stand out.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Set how many unread messages mention the signed-in user.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }
}

impl<'a, Message: Clone + 'static> Start<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        /// The height of the card.
        const CARD: f32 = 56.0;
        /// The maximum width of the card.
        const MAX: f32 = 560.0;
        /// The horizontal center of the avatars of the messages above and
        /// below.
        const MIDDLE: f32 = theme::GUTTER_INSET + theme::AVATAR / 2.0;
        const ICON: f32 = 18.0;

        let plain = |words| text::role(words, theme::TEXT_BODY, Weight::Normal, Tone::Muted);
        let (name, tone) = self.author;
        let name = text::role(name, theme::TEXT_BODY, Weight::Semibold, tone);
        let title = |tone| {
            let words = self.title.clone();
            text::phrase(words, theme::TEXT_BODY, Weight::Semibold, tone)
        };
        let all = text::role("threads", theme::TEXT_BODY, Weight::Semibold, Tone::Title);
        let (person, words, ago) = self.latest;
        let (time, ago, on_hover) = if self.hides_timestamps {
            (None, None, Some((self.time, ago)))
        } else {
            (Some(self.time), Some(ago), None)
        };
        // If the line doesn't fit, it wraps between these parts and not within
        // them.
        let parts = [
            row![text::snug(name), plain("started a thread:")].spacing(4),
            row![
                button::bare(title(Tone::Title)).on_press(self.on_open.clone()),
                plain("."),
            ],
            row![
                plain("See all "),
                button::bare(all).on_press(self.on_all),
                plain("."),
            ],
        ];
        let time = time.map(|time| {
            let time = container(text::caption(time)).padding(padding::left(4).bottom(1.5));
            row![time]
        });
        let parts = parts.into_iter().chain(time);
        let line = row(parts.map(|part| part.align_y(Alignment::End).width(text::own())))
            .spacing(4)
            .align_y(Alignment::End)
            .width(Fill)
            .wrap();
        let icon = container(mark().size(ICON))
            .padding(padding::left(MIDDLE - ICON / 2.0))
            .width(theme::GUTTER)
            .center_y(theme::interface(theme::TEXT_BODY) * theme::LEADING);
        let line = row![icon, line].align_y(Top).width(Fill);

        let tone = if self.is_unread {
            Tone::Title
        } else {
            Tone::Body
        };
        let count = text::role(
            self.count,
            theme::TEXT_LABEL,
            Weight::Semibold,
            Tone::Accent,
        );
        let mut head: Vec<View<'a, Message>> = Vec::new();
        if self.is_unread {
            head.push(list::dot());
        }
        head.push(title(tone));
        head.extend(unread::badge(self.mentions));
        head.push(
            row![
                count,
                glyph(icon::chevron_right()).size(14.0).tone(Tone::Accent)
            ]
            .align_y(Center)
            .into(),
        );
        let (avatar, name) = person.avatar();
        let avatar = (!self.is_compact).then(|| View::from(avatar));
        let words = text::phrase(words, theme::TEXT_BASE, Weight::Normal, Tone::Body);
        let ago = ago.map(|ago| View::from(text::caption(ago)));
        let foot = row(avatar.into_iter().chain([name.into(), words]).chain(ago))
            .spacing(6)
            .align_y(Center)
            .width(text::own());
        let content = column![
            row(head).spacing(6).align_y(Center).width(text::own()),
            foot
        ]
        .spacing(3)
        .width(text::own());
        let card = button::chip(content)
            .width(text::own())
            .height(CARD)
            .padding(padding::horizontal(10))
            .style(theme::button::post(self.is_open))
            .on_press(self.on_open);
        let card = container(card).width(Fill.max(MAX));
        let card = row![
            connector::below(MIDDLE - 1.0, (theme::GUTTER - 4.0, CARD), false).boxed(),
            layout::space().width(4),
            card,
        ]
        .align_y(Top)
        .width(Fill);
        let (line, card) = match on_hover {
            Some((time, ago)) => (
                message::with_actions(line.into(), toolbar().time(time), true),
                message::with_actions(card.into(), toolbar().time(ago.into()), true),
            ),
            None => (line.into(), card.into()),
        };
        let gap = if self.is_compact {
            4.0
        } else {
            theme::GROUP_GAP
        };
        container(column![line, card].spacing(4).width(Fill))
            .padding(padding::top(gap).right(48).bottom(4))
            .width(Fill)
            .into()
    }
}

super::element!(Start);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::avatar;
    use crate::testing;

    fn view(
        width: f32,
        title: &'static str,
        is_compact: bool,
    ) -> testing::View<'static, &'static str> {
        let start = example(title).compact(is_compact);
        testing::view(start.into(), (width, 200.0))
    }

    fn example(title: &'static str) -> Start<'static, &'static str> {
        let ada = person(avatar(1, "Ada Novak"), "Ada Novak", Tone::Body);
        start(
            title,
            ("Ada Novak", Tone::Body),
            "9:41 AM",
            "3 Messages",
            (ada, "On the pier", "2m ago".into()),
            "open",
            "all",
        )
    }

    #[test]
    fn hidden_thread_timestamps_appear_on_the_line_and_card_on_hover() {
        for compact in [false, true] {
            for (words, clock) in [("threads", "9:41 AM"), ("On the pier", "2m ago")] {
                let start = example("timetable").compact(compact).hide_timestamps(true);
                let below =
                    crate::component::column![layout::space().height(80), start].width(Fill);
                let mut ui = testing::view(below.into(), (600.0, 260.0));
                assert!(ui.find("9:41 AM").is_err() && ui.find("2m ago").is_err());
                let bounds = ui.find(words).unwrap().bounds();
                testing::hover(&mut ui, bounds.center_x(), bounds.center_y());
                testing::wait(&mut ui);
                assert!(ui.find(clock).is_ok());
                assert_eq!(ui.find(words).unwrap().bounds(), bounds);
                ui.click(words).unwrap();
                let expected = if words == "threads" { "all" } else { "open" };
                assert_eq!(ui.into_messages().collect::<Vec<_>>(), [expected]);
            }
        }
    }

    #[test]
    fn a_thread_opens_from_its_title_and_card_and_has_a_link_to_all_threads() {
        for (words, message) in [
            ("timetable", "open"),
            ("On the pier", "open"),
            ("threads", "all"),
        ] {
            let mut ui = view(900.0, "timetable", false);
            ui.click(words).unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), [message]);
        }
    }

    #[test]
    fn a_long_title_leaves_room_for_the_rest() {
        let title = "a very long title that goes on and on and does not fit anywhere at all";
        let mut ui = view(520.0, title, false);
        let time = ui.find("9:41 AM").unwrap().bounds();
        assert!(time.x + time.width <= 520.0, "{time:?}");
        let count = ui.find("3 Messages").unwrap().bounds();
        assert!(count.x + count.width <= 520.0, "{count:?}");
        assert!(count.y > time.y);
    }

    #[test]
    fn a_compact_card_omits_the_avatar_but_still_opens_the_thread() {
        for is_compact in [false, true] {
            let mut ui = view(theme::CONVERSATION_MIN, "timetable", is_compact);
            assert_eq!(ui.find("A").is_err(), is_compact);
            ui.click("On the pier").unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open"]);
        }
    }
}
