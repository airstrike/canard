//! The list of a channel's threads, which opens below the button in the header.

use std::borrow::Cow;

use icedcn::{Top, Weight};

use iced::widget::Id;

use super::{Person, mark};
use crate::component::listener::{is_escape, listener};
use crate::component::tooltip::{Side, tooltip};
use crate::component::{
    Tone, View, button, column, container, conversation, divider, entry, row, scroll_area,
    skeleton, text, unread,
};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The width of the list, in a window with enough room.
pub(in crate::component) const WIDTH: f32 = 600.0;
/// The height of every card. It is fixed so that the list doesn't jump while
/// cards load.
const CARD: f32 = 72.0;
/// The width and height of the avatars on a card.
pub const FACE: f32 = 24.0;
/// The id of the search field.
const FIELD: &str = "thread name to find";

/// The list of a channel's threads, with a search field.
pub struct List<'a, Message> {
    words: &'a str,
    on_input: Box<dyn Fn(String) -> Message + 'a>,
    on_enter: Option<Message>,
    on_create: Option<Message>,
    on_posts: Option<Message>,
    on_close: Message,
    rows: Vec<Element<'a, Message>>,
    nothing: Option<Cow<'a, str>>,
    height: f32,
}

/// A list of `rows` with this `height`, below a search field that contains
/// `words`. Escape publishes `on_close`.
pub fn list<'a, Message>(
    words: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_close: Message,
    rows: Vec<Element<'a, Message>>,
    height: f32,
) -> List<'a, Message> {
    List {
        words,
        on_input: Box::new(on_input),
        on_enter: None,
        on_create: None,
        on_posts: None,
        on_close,
        rows,
        nothing: None,
        height,
    }
}

impl<'a, Message> List<'a, Message> {
    /// Set the message published for Enter in the search field.
    pub fn on_enter(mut self, on_enter: Option<Message>) -> Self {
        self.on_enter = on_enter;
        self
    }

    /// Show a button for creating a thread. `None` if the user can't create
    /// one.
    pub fn on_create(mut self, on_create: Option<Message>) -> Self {
        self.on_create = on_create;
        self
    }

    /// Show an icon button that shows the channel as posts instead.
    pub fn on_posts(mut self, on_posts: Message) -> Self {
        self.on_posts = Some(on_posts);
        self
    }

    /// Show this text instead of rows. If the search field is empty, an icon, a
    /// title and a button for creating a thread show too.
    pub fn nothing(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.nothing = Some(words.into());
        self
    }
}

impl<'a, Message: Clone + 'static> List<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let field = entry::search(
            FIELD,
            "Search for Thread Name",
            self.words,
            self.on_input,
            self.on_enter,
        );
        let field = container(field).width(Fill.max(280));
        let create = |label| {
            let button = button::small(label).height(entry::SEARCH);
            button.style(theme::button::primary)
        };
        let on_create = self.on_create;
        let action = on_create
            .clone()
            .map(|on_create| View::from(create("Create").on_press(on_create)));
        let parts: [View<'a, Message>; 4] = [
            mark().size(20.0).into(),
            text::heading("Threads").into(),
            container(divider::card_side()).height(24).into(),
            container(field).width(Fill).into(),
        ];
        let posts = self.on_posts.map(|on_posts| {
            let button = button::icon(icon::layout_list()).on_press(on_posts);
            View::from(tooltip(button, Side::Bottom, "View as Posts"))
        });
        let bar = row(parts.into_iter().chain(posts).chain(action))
            .spacing(12)
            .align_y(Center)
            .width(Fill);
        let bar = container(bar)
            .padding(padding::horizontal(6).bottom(10))
            .width(Fill);

        let content: View<'a, Message> = match self.nothing {
            Some(words) => {
                let words = text::body(words).style(Tone::Muted).align_x(Center);
                let action = on_create
                    .filter(|_| self.words.is_empty())
                    .map(|on_create| {
                        let button = create("Create Thread").on_press(on_create);
                        View::from(container(button).padding(padding::top(theme::MARGIN)))
                    });
                let parts: [View<'a, Message>; 3] = [
                    conversation::emblem(mark()),
                    text::title("There are no threads.").into(),
                    words.into(),
                ];
                let parts = if self.words.is_empty() {
                    column(parts.into_iter().chain(action))
                } else {
                    column(parts.into_iter().skip(2))
                };
                container(parts.spacing(12).align_x(Center).width(Fill))
                    .padding(24)
                    .center(Fill)
                    .into()
            }
            None => {
                let rows = column(self.rows).spacing(theme::MARGIN).width(Fill);
                let rows = container(rows)
                    .padding(padding::horizontal(6).bottom(6))
                    .width(Fill);
                scroll_area(rows).width(Fill).height(Fill).into()
            }
        };
        let content = column![bar, divider::card(), content].width(Fill);
        let on_close = self.on_close;
        // This includes Escape in the search field, although the field captures
        // it.
        listener(content.height(self.height).into(), move |event, _| {
            is_escape(event).then(|| on_close.clone())
        })
        .boxed()
    }
}

crate::component::element!(List);

/// Focus the search field.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    iced::widget::operation::focus(Id::new(FIELD))
}

/// The heading above a group of threads.
pub fn heading<'a, Message: 'a>(words: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    container(text::label(words))
        .padding(padding::top(12))
        .into()
}

/// What a card shows below the title.
enum Detail<'a> {
    Loading,
    Missing,
    Latest {
        person: Person<'a>,
        words: Cow<'a, str>,
        ago: String,
    },
    Started {
        by: Person<'a>,
        ago: String,
    },
}

/// A thread in the list.
pub struct Card<'a, Message> {
    title: Cow<'a, str>,
    detail: Detail<'a>,
    people: Vec<Element<'a, Message>>,
    more: usize,
    is_open: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Message,
}

/// The card of the thread with this title. It shows a placeholder for the
/// messages, which are still loading.
pub fn card<'a, Message>(title: impl Into<Cow<'a, str>>, on_press: Message) -> Card<'a, Message> {
    Card {
        title: title.into(),
        detail: Detail::Loading,
        people: Vec::new(),
        more: 0,
        is_open: false,
        is_unread: false,
        mentions: 0,
        on_press,
    }
}

impl<'a, Message> Card<'a, Message> {
    /// Say that the messages couldn't be loaded.
    pub fn missing(mut self) -> Self {
        self.detail = Detail::Missing;
        self
    }

    /// Show the latest message on one line.
    pub fn latest(
        mut self,
        person: Person<'a>,
        words: impl Into<Cow<'a, str>>,
        ago: String,
    ) -> Self {
        self.detail = Detail::Latest {
            person,
            words: words.into(),
            ago,
        };
        self
    }

    /// Show who started the thread, and how long `ago` the last message was
    /// written.
    pub fn started(mut self, by: Person<'a>, ago: String) -> Self {
        self.detail = Detail::Started { by, ago };
        self
    }

    /// Show the avatars of people who wrote in the thread. Create them at the
    /// size of [`FACE`]. `more` is how many people are left out.
    pub fn people(mut self, people: Vec<Element<'a, Message>>, more: usize) -> Self {
        self.people = people;
        self.more = more;
        self
    }

    /// Whether this thread is open, which highlights its card.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Whether the thread has unread messages, which shows a dot before its
    /// title.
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

/// The dot before the title of an unread thread.
pub(super) fn dot<'a, Message: 'a>() -> View<'a, Message> {
    container(layout::space().width(8).height(8))
        .style(theme::container::unread)
        .into()
}

impl<'a, Message: Clone + 'static> Card<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let small = |words: Cow<'a, str>| text::role(words, 14.0, Weight::Normal, Tone::Muted);
        let title = text::phrase(self.title, theme::TEXT_BODY, Weight::Semibold, Tone::Title);
        let mark = self.is_unread.then(dot);
        let count = unread::badge(self.mentions);
        let title = row(mark.into_iter().chain([title]).chain(count))
            .spacing(6)
            .align_y(Center)
            .width(Fill);
        let parts: Vec<View<'a, Message>> = match self.detail {
            Detail::Loading => {
                let bar = skeleton().width(Fill).height(12).radius(6.0);
                vec![container(bar).width(Fill.max(220.0)).into()]
            }
            Detail::Missing => vec![small("Couldn't load messages.".into()).into()],
            Detail::Latest { person, words, ago } => {
                let (avatar, name) = person.portrait();
                let words = text::phrase(words, theme::TEXT_BASE, Weight::Normal, Tone::Body);
                let ago = small(format!("\u{2022} {ago}").into());
                vec![avatar.into(), name.into(), words, ago.into()]
            }
            Detail::Started { by, ago } => {
                let (avatar, name) = by.portrait();
                let ago = small(format!("\u{2022} Last active {ago}").into());
                vec![
                    avatar.into(),
                    small("Started by".into()).into(),
                    name.into(),
                    ago.into(),
                ]
            }
        };
        let detail = row(parts).spacing(6).align_y(Center).width(Fill).height(20);
        let words = column![title, detail].spacing(4).width(Fill);
        let content = row![words, faces(self.people, self.more)]
            .spacing(16)
            .align_y(Center)
            .width(Fill);
        button::block(content, CARD)
            .padding(padding::horizontal(16))
            .style(theme::button::post(self.is_open))
            .on_press(self.on_press)
            .into()
    }
}

crate::component::element!(Card);

/// Overlapping avatars, and how many more people there are.
fn faces<'a, Message: 'a>(people: Vec<Element<'a, Message>>, more: usize) -> View<'a, Message> {
    /// The distance from the left edge of one avatar to that of the next.
    const STEP: f32 = 17.0;

    let more = (more > 0).then(|| {
        let count = format!("+{more}");
        let count = text::role(count, theme::TEXT_TINY, Weight::Semibold, Tone::Body);
        let disc = container(count).center(FACE);
        Element::from(disc.style(theme::container::emblem))
    });
    let faces = people.into_iter().chain(more);
    let mut left = 0.0;
    let mut width = 0.0;
    let faces = faces.map(|face| {
        let ring = container(face)
            .padding(2)
            .style(theme::container::card_ring);
        let face = container(ring).padding(padding::left(left)).align_y(Top);
        width = left + FACE + 4.0;
        left += STEP;
        Element::from(face)
    });
    let faces: Vec<_> = faces.collect();
    layout::stack(faces)
        .width(width)
        .height(FACE + 4.0)
        .boxed()
        .into()
}

#[cfg(test)]
mod tests {
    use super::super::person;
    use super::*;
    use crate::component::avatar;
    use crate::testing;
    use iced::keyboard::key::Named;

    fn view(words: &'static str, count: usize) -> testing::View<'static, String> {
        let ada = || person(avatar(1, "Ada Novak"), "Ada Novak", Tone::Body);
        let rows = (0..count).map(|index| {
            let card = card(format!("thread {index}"), format!("open {index}"));
            let people = (0..5)
                .map(|id| avatar(id, "Bo").size(FACE).into())
                .collect();
            card.started(ada(), "9d ago".into())
                .people(people, 5)
                .into()
        });
        let list = list(
            words,
            |words| words,
            "close".to_owned(),
            rows.collect(),
            500.0,
        );
        let list = list.on_create(Some("create".into()));
        let list = if count == 0 {
            list.nothing("Nothing here.")
        } else {
            list
        };
        testing::view(list.into(), (600.0, 500.0))
    }

    #[test]
    fn a_thread_is_chosen_with_a_press() {
        let mut ui = view("", 3);
        assert!(ui.find("+5").is_ok());
        ui.click("thread 1").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open 1"]);
    }

    #[test]
    fn a_list_without_threads_offers_to_start_one_unless_it_is_filtered() {
        let mut ui = view("", 0);
        ui.click("Create Thread").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["create"]);
        let mut ui = view("bo", 0);
        assert!(ui.find("Create Thread").is_err());
        assert!(ui.find("Nothing here.").is_ok());
    }

    #[test]
    fn escape_closes_the_list_also_from_its_field() {
        let mut ui = view("", 1);
        testing::click(&mut ui, 250.0, 16.0);
        let _ = ui.typewrite("b");
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["b", "close"]);
    }
}
