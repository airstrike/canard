//! The dialog that finds a place to go to.

use std::borrow::Cow;

use iced::keyboard::{self, key};
use iced::widget::image;
use iced::widget::image::Handle;
use iced::{Event, widget::Id};
use icedcn::Weight;
use icedcn::widget::dialog;
use icedcn::widget::kbd::kbd;

use super::community::monogram;
use super::conversation::Channel;
use super::layer::above;
use super::listener::listener;
use super::reveal;
use super::{
    Avatar, Tone, View, button, column, container, divider, entry, glyph, lines, row, text, unread,
};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Shrink, Widget, icon, layout, padding, theme};

/// The name of the list.
const LIST: &str = "places";
/// The height of a row.
const ROW: f32 = 40.0;
/// The height of the list, where the window has room for it.
const HEIGHT: f32 = 8.0 * ROW;
/// The space around the parts of the dialog.
const INSET: f32 = 16.0;
/// The most that the words beside a name take, on each side.
const CAPTION: f32 = 180.0;
/// The room for the mark of a place.
const MARK: f32 = 24.0;

/// A place to go to.
pub struct Row<'a, Message> {
    mark: Mark<'a>,
    name: Cow<'a, str>,
    detail: Option<Cow<'a, str>>,
    organization: Option<Cow<'a, str>>,
    active: bool,
    is_muted: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Message,
}

/// What is in front of a name.
enum Mark<'a> {
    Channel(Channel),
    Topic,
    Portrait(Avatar<'a>),
    Organization(Option<&'a Handle>),
}

impl<'a, Message> Row<'a, Message> {
    fn new(mark: Mark<'a>, name: Cow<'a, str>, on_press: Message) -> Self {
        Self {
            mark,
            name,
            detail: None,
            organization: None,
            active: false,
            is_muted: false,
            is_unread: false,
            mentions: 0,
            on_press,
        }
    }

    /// Say more beside the name, such as the channel of a topic.
    pub fn detail(mut self, detail: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Name the organization that it is in.
    pub fn organization(mut self, name: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.organization = name.map(Into::into);
        self
    }

    /// Whether Enter goes there.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Whether the signed-in person does not want to hear of it.
    pub fn muted(mut self, is_muted: bool) -> Self {
        self.is_muted = is_muted;
        self
    }

    /// Whether something in it is unread.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Say how many unread messages mention the signed-in person.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }
}

/// A channel, with the mark of its kind.
pub fn channel<'a, Message>(
    kind: Channel,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row::new(Mark::Channel(kind), name.into(), on_press)
}

/// A topic of a channel.
pub fn topic<'a, Message>(name: impl Into<Cow<'a, str>>, on_press: Message) -> Row<'a, Message> {
    Row::new(Mark::Topic, name.into(), on_press)
}

/// The conversation with one person or with several.
pub fn conversation<'a, Message>(
    portrait: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row::new(Mark::Portrait(portrait), name.into(), on_press)
}

/// An organization, with its icon if there is one.
pub fn organization<'a, Message>(
    picture: Option<&'a Handle>,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row::new(Mark::Organization(picture), name.into(), on_press)
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let is_unread = self.is_unread || self.mentions > 0;
        let tone = if self.is_muted && !is_unread {
            Tone::Faint
        } else if self.active || is_unread {
            Tone::Title
        } else {
            Tone::Body
        };
        let quiet = if self.is_muted && !is_unread {
            Tone::Faint
        } else {
            Tone::Muted
        };
        let mark: View<'a, Message> = match self.mark {
            Mark::Channel(kind) => kind.glyph().size(20.0).tone(quiet).into(),
            Mark::Topic => glyph(icon::message_square()).size(18.0).tone(quiet).into(),
            Mark::Portrait(portrait) => portrait.size(MARK).on_card().into(),
            Mark::Organization(Some(picture)) => image(picture.clone())
                .width(MARK)
                .height(MARK)
                .border_radius(6)
                .boxed()
                .into(),
            Mark::Organization(None) => monogram(&self.name, MARK, theme::TEXT_TINY),
        };
        let weight = if is_unread {
            Weight::Semibold
        } else {
            Weight::Medium
        };
        let name = text::snug(text::role(self.name, theme::TEXT_BODY, weight, tone));
        let caption = |words: Cow<'a, str>| {
            let words = text::role(words, theme::TEXT_LABEL, Weight::Normal, quiet);
            // The name gets what is left.
            View::from(text::line(words).width(Shrink.max(CAPTION)))
        };
        let words = row([View::from(name)]
            .into_iter()
            .chain(self.detail.map(caption)))
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill);
        let content = [container(mark).center_x(MARK).into(), View::from(words)]
            .into_iter()
            .chain(self.organization.map(caption))
            .chain(unread::badge(self.mentions));
        let content = row(content).spacing(12).align_y(Center).width(Fill);
        let button = button::row(content)
            .height(ROW)
            .style(theme::button::section(self.active))
            .on_press(self.on_press);
        let row = container(button)
            .padding(padding::horizontal(theme::MARGIN))
            .width(Fill)
            .height(ROW);
        if is_unread {
            layout::stack![Element::from(row), unread::edge(unread::DOT)].boxed()
        } else {
            row.into()
        }
    }
}

super::element!(Row);

/// A key that moves the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
}

/// What is in the dialog.
pub struct Switcher<'a, Message> {
    pub query: &'a str,
    pub on_query: fn(String) -> Message,
    /// Goes to the row that is active.
    pub on_enter: Message,
    pub on_step: fn(Step) -> Message,
    /// How many places there are, and what builds the row of one.
    pub count: usize,
    pub row: Box<dyn Fn(usize) -> Element<'a, Message> + 'a>,
    pub scrolled: f32,
    pub on_scroll: fn(f32) -> Message,
    /// What the list says while it is empty.
    pub nothing: &'a str,
    /// What to type for one kind of place, and what they are.
    pub hints: Vec<(char, &'a str)>,
}

impl<'a, Message: Clone + 'static> Switcher<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let field = entry::field("Where would you like to go?")
            .value(self.query)
            .on_input(self.on_query)
            .on_submit(self.on_enter)
            .width(Fill)
            .text_size(theme::TEXT_TITLE)
            .padding([12, 14]);
        let on_step = self.on_step;
        let field = listener(Element::from(field), move |event, _| {
            step(event).map(on_step)
        });
        let field = container(field.boxed())
            .padding(padding::all(INSET).bottom(12))
            .width(Fill);
        let list: View<'a, Message> = if self.count == 0 {
            layout::center_x(text::small(self.nothing))
                .padding(padding::vertical(INSET))
                .into()
        } else {
            let list = lines(self.count, ROW, self.row, self.scrolled, self.on_scroll);
            list.id(LIST).into()
        };
        let list = container(list).width(Fill).height(Fill.max(HEIGHT));
        let hints = self.hints.into_iter().map(|(letter, words)| {
            let letter = letter.to_string();
            let hint = row![kbd(text::caption(letter)), text::caption(words)];
            View::from(hint.spacing(6).align_y(Center))
        });
        let hints = container(row(hints).spacing(16).wrap())
            .padding(padding::horizontal(INSET).vertical(10))
            .width(Fill);
        column![
            field,
            list,
            container(layout::space()).height(theme::MARGIN),
            divider::card(),
            hints
        ]
        .width(Fill)
        .into()
    }
}

super::element!(Switcher);

/// Where a key moves the choice, while the field has the focus.
pub(super) fn step(event: &Event) -> Option<Step> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    match key {
        keyboard::Key::Named(key::Named::ArrowUp) => return Some(Step::Up),
        keyboard::Key::Named(key::Named::ArrowDown) => return Some(Step::Down),
        _ => {}
    }
    if *modifiers != keyboard::Modifiers::CTRL {
        return None;
    }
    match key.to_latin(*physical_key)? {
        'p' => Some(Step::Up),
        'n' => Some(Step::Down),
        _ => None,
    }
}

/// Lay the dialog over `base` while there is one. `on_close` is published by
/// a press beside it and the Escape key. Its field has the focus.
pub fn over<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    switcher: Option<impl Fn() -> Element<'a, Message> + 'a>,
    on_close: Message,
) -> Element<'a, Message> {
    let is_open = switcher.is_some();
    let content = move |_: &dialog::Handle| match &switcher {
        Some(switcher) => View::from(switcher()),
        None => View::from(layout::space().boxed()),
    };
    let dialog = dialog::dialog(|_| container(layout::space()), content)
        .open(is_open)
        .on_open_change(move |_| on_close.clone())
        .show_close_button(false)
        .max_width(600.0)
        .top(0.14)
        .padding(0);
    layout::stack![base, above(dialog).boxed()].boxed()
}

/// Bring the row at this position into view.
pub fn reveal<Message: Send + 'static>(position: usize) -> Task<Message> {
    reveal::span(Id::new(LIST), position as f32 * ROW, ROW)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::Modifiers;

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Find(String),
        Enter,
        Step(Step),
        Scrolled,
        Go(usize),
        Close,
    }

    fn window<'a>(query: &'a str, count: usize) -> Element<'a, Message> {
        let switcher = move || {
            let row = |index| {
                let row = topic(format!("place {index}"), Message::Go(index));
                row.active(index == 0).into()
            };
            Switcher {
                query,
                on_query: Message::Find,
                on_enter: Message::Enter,
                on_step: Message::Step,
                count,
                row: Box::new(row),
                scrolled: 0.0,
                on_scroll: |_| Message::Scrolled,
                nothing: "Nothing found",
                hints: vec![('#', "Channels")],
            }
            .into()
        };
        let base = layout::space().width(Fill).height(Fill).boxed();
        over(base, Some(switcher), Message::Close)
    }

    /// What is published besides that the list is there.
    fn send(events: impl IntoIterator<Item = Event>) -> Vec<Message> {
        let mut frames = testing::Frames::new((800.0, 700.0));
        frames.send(window("", 40), []);
        let mut messages = frames.send(window("", 40), events);
        messages.retain(|message| *message != Message::Scrolled);
        messages
    }

    #[test]
    fn it_is_typed_and_moved_with_keys_at_once() {
        let none = Modifiers::empty();
        let sent = send([
            testing::press(none, 'f'),
            testing::press_named(none, key::Named::ArrowDown),
            testing::press_named(none, key::Named::ArrowUp),
            testing::press(Modifiers::CTRL, 'n'),
            testing::press(Modifiers::CTRL, 'p'),
            testing::press_named(none, key::Named::Enter),
            testing::press_named(none, key::Named::Escape),
        ]);
        let expected = [
            Message::Find("f".into()),
            Message::Step(Step::Down),
            Message::Step(Step::Up),
            Message::Step(Step::Down),
            Message::Step(Step::Up),
            Message::Enter,
            Message::Close,
        ];
        assert_eq!(sent, expected);
    }

    #[test]
    fn a_row_is_pressed_and_a_press_beside_closes() {
        let mut ui = testing::view(window("", 40), (800.0, 700.0));
        ui.click("place 3").unwrap();
        testing::click(&mut ui, 5.0, 690.0);
        let mut messages: Vec<_> = ui.into_messages().collect();
        messages.retain(|message| *message != Message::Scrolled);
        assert_eq!(messages, [Message::Go(3), Message::Close]);
        let mut ui = testing::view(window("x", 0), (800.0, 700.0));
        assert!(ui.find("Nothing found").is_ok());
    }
}
