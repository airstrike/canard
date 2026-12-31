//! The quick switcher (Cmd+K), a dialog for jumping to a channel, a topic, a
//! conversation or an organization.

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
use super::layer::top;
use super::listener::listener;
use super::reveal;
use super::{
    Avatar, Tone, View, button, column, container, divider, entry, glyph, lines, row, text, unread,
};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Shrink, Widget, icon, layout, padding, theme};

/// The id of the list.
const LIST: &str = "places";
/// The height of a row.
const ROW: f32 = 40.0;
/// The height of the list, in a window with enough room.
const HEIGHT: f32 = 8.0 * ROW;
/// The padding around the parts of the dialog.
const INSET: f32 = 16.0;
/// The maximum width of the detail and of the organization's name in a row.
const CAPTION: f32 = 180.0;
/// The width of the icon or the picture in a row.
const MARK: f32 = 24.0;

/// A channel, topic, direct conversation or organization in the list.
pub struct Row<'a, Message> {
    mark: Mark<'a>,
    color: Option<[u8; 3]>,
    name: Cow<'a, str>,
    detail: Option<Cow<'a, str>>,
    organization: Option<Cow<'a, str>>,
    active: bool,
    is_muted: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Message,
}

/// What shows in front of the name.
enum Mark<'a> {
    Channel(Channel),
    Topic,
    Avatar(Avatar<'a>),
    Organization(Option<&'a Handle>),
}

impl<'a, Message> Row<'a, Message> {
    fn new(mark: Mark<'a>, name: Cow<'a, str>, on_press: Message) -> Self {
        Self {
            mark,
            color: None,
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

    /// Set the color of a channel's icon, as red, green and blue. Without one,
    /// the icon is gray.
    pub fn color(mut self, color: Option<[u8; 3]>) -> Self {
        self.color = color;
        self
    }

    /// Show a detail beside the name, such as the channel of a topic.
    pub fn detail(mut self, detail: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Show the name of the organization at the end of the row.
    pub fn organization(mut self, name: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.organization = name.map(Into::into);
        self
    }

    /// Whether this row is selected, so that Enter opens it.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Whether this is muted, which dims its row.
    pub fn muted(mut self, is_muted: bool) -> Self {
        self.is_muted = is_muted;
        self
    }

    /// Whether this has unread messages.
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

/// The row of a channel, with the icon for its kind.
pub fn channel<'a, Message>(
    kind: Channel,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row::new(Mark::Channel(kind), name.into(), on_press)
}

/// The row of a topic.
pub fn topic<'a, Message>(name: impl Into<Cow<'a, str>>, on_press: Message) -> Row<'a, Message> {
    Row::new(Mark::Topic, name.into(), on_press)
}

/// The row of a direct conversation, with one person or a group.
pub fn conversation<'a, Message>(
    avatar: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Row<'a, Message> {
    Row::new(Mark::Avatar(avatar), name.into(), on_press)
}

/// The row of an organization, with its icon or, without one, its initials.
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
            Mark::Channel(kind) => {
                let mark = kind.glyph().size(20.0);
                mark.tone(quiet.with_color(self.color)).into()
            }
            Mark::Topic => glyph(icon::message_square()).size(18.0).tone(quiet).into(),
            Mark::Avatar(avatar) => avatar.size(MARK).on_card().into(),
            Mark::Organization(Some(picture)) => image(picture.clone())
                .width(MARK)
                .height(MARK)
                .border_radius(6)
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
            // The name gets the remaining width.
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
            layout::stack![row, unread::edge(unread::DOT)].into()
        } else {
            row.into()
        }
    }
}

super::element!(Row);

/// Which way a key moves the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
}

/// The content of the dialog.
pub struct Switcher<'a, Message> {
    pub query: &'a str,
    pub on_query: fn(String) -> Message,
    /// Published when Enter is pressed, to open the selected row.
    pub on_enter: Message,
    pub on_step: fn(Step) -> Message,
    /// The number of rows. `row` builds the one at an index.
    pub count: usize,
    pub row: Box<dyn Fn(usize) -> Element<'a, Message> + 'a>,
    pub scrolled: f32,
    pub on_scroll: fn(f32) -> Message,
    /// The text to show while the list is empty.
    pub nothing: &'a str,
    /// The prefixes that limit the search to one kind of place, each with the
    /// name of that kind.
    pub hints: Vec<(char, &'a str)>,
}

impl<'a, Message: Clone + 'static> Switcher<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let field = entry::field("Where would you like to go?")
            .value(self.query)
            .on_input(self.on_query)
            .on_submit(self.on_enter)
            .width(Fill)
            .text_size(theme::interface(theme::TEXT_TITLE))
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

/// Which way a key press moves the selection. Besides the arrow keys, Ctrl+P
/// and Ctrl+N work, as they do on macOS and in shells.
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

/// Show the dialog over `base`, if there is a `switcher`. `on_close` is
/// published for a press outside of it and the Escape key. Its search field
/// gets the focus.
pub fn over<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    switcher: Option<impl Fn() -> Element<'a, Message> + 'a>,
    on_close: Message,
) -> Element<'a, Message> {
    let is_open = switcher.is_some();
    let content = move |_: &dialog::Handle| match &switcher {
        Some(switcher) => View::from(switcher()),
        None => layout::space().into(),
    };
    let dialog = layout::dialog(|_| container(layout::space()), content)
        .open(is_open)
        .on_open_change(move |_| on_close.clone())
        .show_close_button(false)
        .max_width(600.0)
        .top(0.14)
        .padding(0);
    layout::stack![base, top(dialog).boxed()].into()
}

/// Scroll the list to the row at this position.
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

    /// The messages that these events publish, without those about the scroll
    /// position.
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
