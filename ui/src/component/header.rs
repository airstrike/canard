//! The header bar at the top of a pane.

use std::borrow::Cow;
use std::rc::Rc;

use iced::advanced::text::Span;
use iced::widget::text::LineHeight;
use iced::widget::{Text, rich_text};
use icedcn::Weight;
use icedcn::widget::popover::{self, Align};

use super::button::Button;
use super::conversation::Channel;
use super::layer::top;
use super::mixed::Mixed;
use super::tooltip::{Side, tooltip};
use super::transient::transient;
use super::{
    Avatar, Tone, View, button, column, container, divider, glyph, menu, row, text, thread, toolbar,
};
use crate::content::markdown::{self, Uri};
use crate::{Center, Element, Fill, Shrink, Theme, Widget, icon, layout, padding, theme};

/// The space between two buttons of the bar.
const SPACING: f32 = 4.0;

/// The bar above a conversation.
pub struct Header<'a, Message> {
    mark: Mark<'a>,
    color: Option<[u8; 3]>,
    name: Cow<'a, str>,
    detail: Option<Cow<'a, str>>,
    description: Option<Description<'a, Message>>,
    topic: Option<Topic<'a, Message>>,
    actions: Vec<Element<'a, Message>>,
    search: Option<Element<'a, Message>>,
}

/// The topic or thread that is open in the place of the whole channel.
struct Topic<'a, Message> {
    title: Cow<'a, str>,
    on_back: Message,
    is_thread: bool,
}

/// What shows before the name.
enum Mark<'a> {
    Channel(Channel),
    Avatar(Avatar<'a>),
    /// The icon of Recent or Feed.
    Icon(Text<'a, Theme>),
    Beside {
        is_thread: bool,
    },
}

/// The description of a channel, and what a press on a link in it publishes.
struct Description<'a, Message> {
    parts: Vec<Span<'static, Uri>>,
    on_link: Rc<dyn Fn(Uri) -> Message + 'a>,
}

/// The header of a channel, with its icon and name.
pub fn header<'a, Message>(channel: Channel, name: impl Into<Cow<'a, str>>) -> Header<'a, Message> {
    Header::new(Mark::Channel(channel), name.into())
}

/// The header of a direct conversation, with the avatar and the name of the
/// other person or the group.
pub fn direct<'a, Message>(
    avatar: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
) -> Header<'a, Message> {
    Header::new(Mark::Avatar(avatar), name.into())
}

/// The header of Recent or Feed.
pub fn activity<'a, Message>(icon: Text<'a, Theme>, title: &'static str) -> Header<'a, Message> {
    Header::new(Mark::Icon(icon), title.into())
}

/// The header of a pane that is open beside a channel: a thread, or else a
/// post.
pub fn beside<'a, Message>(title: impl Into<Cow<'a, str>>, is_thread: bool) -> Header<'a, Message> {
    Header::new(Mark::Beside { is_thread }, title.into())
}

/// The button with three dots that opens a menu of further actions.
fn more<'a, Message: Clone + 'static>(
    groups: Vec<Vec<menu::Item<'a, Message>>>,
) -> Element<'a, Message> {
    menu::menu(|is_open| square(icon::ellipsis(), is_open), groups)
}

/// An icon button of the bar. It is highlighted while `active`, when the thing
/// it opens is visible.
fn square<'a, Message: 'a>(icon: Text<'a, Theme>, active: bool) -> Button<'a, Message> {
    let tone = if active { Tone::Title } else { Tone::Muted };
    button::square(glyph(icon).size(16.0).tone(tone), toolbar::ACTION)
}

/// An empty bar, for a pane that has no title.
pub fn blank<'a, Message: 'a>() -> Element<'a, Message> {
    page(layout::space())
}

/// The bar above a page, with this `content`.
pub(super) fn page<'a, Message: 'a>(content: impl Into<View<'a, Message>>) -> Element<'a, Message> {
    container(bar(content, divider::page()))
        .width(Fill)
        .style(theme::container::bar)
        .into()
}

/// Put `content` above a `line`, at the height that all headers have.
pub(super) fn bar<'a, Message: 'a>(
    content: impl Into<View<'a, Message>>,
    line: Element<'a, Message>,
) -> View<'a, Message> {
    let content = container(content.into())
        .padding(padding::horizontal(theme::MARGIN))
        .center_y(theme::HEADER - 1.0)
        .width(Fill);
    column![content, line].width(Fill).into()
}

impl<'a, Message> Header<'a, Message> {
    fn new(mark: Mark<'a>, name: Cow<'a, str>) -> Self {
        Self {
            mark,
            color: None,
            name,
            detail: None,
            description: None,
            topic: None,
            actions: Vec::new(),
            search: None,
        }
    }

    /// Set the color of the channel's icon, as red, green and blue. Without one,
    /// the icon is gray.
    pub fn color(mut self, color: Option<[u8; 3]>) -> Self {
        self.color = color;
        self
    }

    /// Set a second line below the name of a direct conversation, for telling
    /// it apart from others with the same name.
    pub fn detail(mut self, detail: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Show the description of the channel, as Markdown in the colors of
    /// `theme`. `on_link` is published when a link in it is pressed.
    pub fn description(
        mut self,
        description: &str,
        theme: &Theme,
        on_link: impl Fn(Uri) -> Message + 'a,
    ) -> Self {
        let parts = markdown::parts(description, theme);
        self.description = (!parts.is_empty()).then(|| Description {
            parts,
            on_link: Rc::new(on_link),
        });
        self
    }

    /// Show the name of the open topic after the channel. `on_back` returns to
    /// the whole channel.
    pub fn topic(mut self, topic: impl Into<Cow<'a, str>>, on_back: Message) -> Self {
        self.topic = Some(Topic {
            title: topic.into(),
            on_back,
            is_thread: false,
        });
        self
    }

    /// Show the name of the thread that is open in the place of the channel's
    /// chat. `on_back` returns to the chat.
    pub fn thread(mut self, title: impl Into<Cow<'a, str>>, on_back: Message) -> Self {
        self.topic = Some(Topic {
            title: title.into(),
            on_back,
            is_thread: true,
        });
        self
    }
}

impl<'a, Message: Clone + 'static> Header<'a, Message> {
    /// Add an icon button that publishes `message`, with `name` as its tooltip.
    /// It is highlighted while `active`, when the thing it opens is visible.
    pub fn action(
        mut self,
        icon: Text<'a, Theme>,
        name: &'a str,
        active: bool,
        message: Message,
    ) -> Self {
        let button = square(icon, active).on_press(message);
        self.actions.push(tooltip(button, Side::Bottom, name));
        self
    }

    /// Add an icon button that opens a menu, with `name` as its tooltip.
    pub fn choices(
        mut self,
        icon: fn() -> Text<'a, Theme>,
        name: &'a str,
        groups: Vec<Vec<menu::Item<'a, Message>>>,
    ) -> Self {
        let trigger = move |is_open| square(icon(), is_open);
        self.actions.push(menu::hinted(trigger, name, groups));
        self
    }

    /// Put a search or filter field at the end of the bar, above the member
    /// list.
    pub fn search(mut self, field: impl Into<Element<'a, Message>>) -> Self {
        self.search = Some(field.into());
        self
    }

    /// Add the button that opens the list of threads in a popover, which shows
    /// while `is_open`. `list` builds the content.
    pub fn threads(
        mut self,
        is_open: bool,
        on_change: impl Fn(bool) -> Message + 'a,
        list: impl Fn() -> Element<'a, Message> + 'a,
    ) -> Self {
        let trigger = move |handle: &popover::Handle| {
            let button = button::square(
                thread::mark()
                    .size(18.0)
                    .tone(if is_open { Tone::Title } else { Tone::Muted }),
                toolbar::ACTION,
            );
            let button = tooltip(button, Side::Bottom, "Threads");
            handle.trigger(View::from(button))
        };
        let list = layout::popover(trigger, move |_| list())
            .open(is_open)
            .on_open_change(on_change)
            .align(Align::End)
            .align_offset(-theme::MARGIN)
            .side_offset(theme::MARGIN + 1.0)
            .width(thread::list::WIDTH);
        // Only use `top` while the list is open. It also applies to the
        // tooltip of the button, which must not hide other overlays as the list
        // does.
        self.actions.push(if is_open {
            top(list).boxed()
        } else {
            list.into()
        });
        self
    }

    /// Put an x button at the end of the bar, which closes the pane. `name` is
    /// its tooltip.
    pub fn on_close(mut self, name: &'a str, on_close: Message) -> Self {
        let close = square(icon::x(), false).on_press(on_close);
        self.actions.push(tooltip(close, Side::Bottom, name));
        self
    }

    /// Add a button with three dots after the others, which opens this menu.
    pub fn menu(mut self, groups: Vec<Vec<menu::Item<'a, Message>>>) -> Self {
        self.actions.push(more(groups));
        self
    }

    fn element(self) -> Element<'a, Message> {
        const AVATAR: f32 = 24.0;

        // The name of a person can need several fonts, so it uses `mixed`. It
        // also gets the whole width of the bar.
        let (mark, name, width): (View<'a, Message>, View<'a, Message>, _) = match self.mark {
            Mark::Channel(channel) => {
                let tone = match self.topic {
                    Some(_) => Tone::Muted,
                    None => Tone::Title,
                };
                let name = text::heading(self.name).style(tone);
                let mark = channel.glyph().tone(Tone::Muted.with_color(self.color));
                (mark.into(), name.into(), Shrink)
            }
            Mark::Avatar(avatar) => {
                let (size, weight) = (theme::TEXT_LARGE, Weight::Semibold);
                let name = text::mixed(self.name, size, weight, Tone::Title);
                let detail = self.detail.map(|words| text::line(text::caption(words)));
                let words = [name].into_iter().chain(detail.map(View::from));
                let words = column(words).width(Fill);
                (avatar.size(AVATAR).into(), words.into(), Fill)
            }
            Mark::Icon(icon) => {
                let name = text::line(text::heading(self.name));
                (glyph(icon).tone(Tone::Muted).into(), name.into(), Fill)
            }
            Mark::Beside { is_thread } => {
                let (size, weight) = (theme::TEXT_LARGE, Weight::Semibold);
                let mark = if is_thread {
                    thread::mark().size(20.0).into()
                } else {
                    layout::space().into()
                };
                (
                    mark,
                    text::mixed(self.name, size, weight, Tone::Title),
                    Fill,
                )
            }
        };
        let inset = match self.topic {
            Some(_) => 0.0,
            None => theme::MARGIN,
        };
        let content: View<'a, Message> = match self.topic {
            Some(Topic {
                title,
                on_back,
                is_thread,
            }) => {
                let channel = row![mark, name].spacing(theme::MARGIN).align_y(Center);
                let arrow = || {
                    let bar = toolbar();
                    bar.action(icon::arrow_left(), "Back to channel", on_back.clone())
                };
                let arrow = (!is_thread).then(|| View::from(arrow()));
                let channel = button::chip(channel).on_press(on_back.clone());
                let mark = is_thread.then(|| thread::mark().size(20.0).into());
                let title = text::mixed(title, theme::TEXT_LARGE, Weight::Semibold, Tone::Title);
                let title = row(mark.into_iter().chain([title]))
                    .spacing(theme::MARGIN)
                    .align_y(Center)
                    .width(Fill);
                let parts = [
                    channel.into(),
                    glyph(icon::chevron_right())
                        .size(16.0)
                        .tone(Tone::Muted)
                        .into(),
                    container(title)
                        .padding(padding::left(theme::MARGIN))
                        .width(Fill)
                        .into(),
                ];
                row(arrow.into_iter().chain(parts))
                    .spacing(2)
                    .align_y(Center)
                    .width(Fill)
                    .into()
            }
            None => {
                let name = row![mark, name]
                    .spacing(theme::MARGIN)
                    .align_y(Center)
                    .width(width);
                let mut parts: Vec<View<'a, Message>> = vec![name.into()];
                if let Some(description) = self.description {
                    let dot = container(layout::space().width(4).height(4))
                        .style(theme::container::separator_dot);
                    parts.push(dot.into());
                    parts.push(description.view());
                }
                row(parts).spacing(12).align_y(Center).width(Fill).into()
            }
        };
        let actions = row(self.actions.into_iter().map(View::from))
            .spacing(SPACING)
            .align_y(Center);
        // The search field has the same margins as the column below it.
        let margin = match self.search {
            Some(_) => 0.0,
            None => theme::MARGIN,
        };
        let content = [container(content).width(Fill).into(), actions.into()];
        let search = self.search.map(View::from);
        let content = row(content.into_iter().chain(search))
            .spacing(12)
            .align_y(Center)
            .width(Fill);
        let content = container(content)
            .padding(padding::left(inset).right(margin))
            .width(Fill);
        page(content)
    }
}

impl<'a, Message: 'static> Description<'a, Message> {
    /// The description on one line. If it is cut off, pressing it shows the
    /// full text in a popover.
    fn view(self) -> View<'a, Message> {
        const WIDTH: f32 = 380.0;

        let line = {
            let (parts, on_link) = (self.parts.clone(), Rc::clone(&self.on_link));
            move || {
                let on_link = Rc::clone(&on_link);
                let line = Mixed::new(parts.clone(), theme::TEXT_BASE, Weight::Normal, Tone::Muted);
                View::from(line.on_link(move |link| on_link(link)))
            }
        };
        let whole = move || {
            let on_link = Rc::clone(&self.on_link);
            let words = rich_text(self.parts.clone())
                .on_link_click(move |link| on_link(link))
                .letter_spacing(theme::TRACKING)
                .size(theme::interface(theme::TEXT_BASE))
                .line_height(LineHeight::Relative(1.45))
                .width(Fill);
            View::from(words.boxed())
        };
        let (line, whole) = (Rc::new(line), Rc::new(whole));
        transient(move || {
            let (line, whole) = (Rc::clone(&line), Rc::clone(&whole));
            layout::popover(move |handle| handle.trigger(line()), move |_| whole())
                .align(Align::Start)
                .width(WIDTH)
                .into()
        })
        .boxed()
        .into()
    }
}

super::element!(Header);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn the_header_of_a_topic_opens_its_channel() {
        for target in ["general", crate::testing::symbol("arrow_left")] {
            let header = header(Channel::Public, "general").topic("lunch", ());
            let mut ui = simulator(Element::from(header));
            assert!(ui.find("lunch").is_ok());
            ui.click(target).unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn a_name_has_room_beside_its_mark() {
        let person = direct::<()>(super::super::avatar(7, "Ada"), "Ada Lovelace");
        for (header, name) in [
            (header(Channel::Public, "general"), "general"),
            (person, "Ada Lovelace"),
        ] {
            let mut ui = simulator(Element::from(header));
            let shown = ui.find(name).unwrap().visible_bounds();
            assert!(shown.is_some_and(|it| it.width > 40.0), "{name}");
        }
    }

    #[test]
    fn an_action_of_the_header_is_pressed() {
        let mark = crate::testing::symbol("message_square");
        let header = header(Channel::Public, "general")
            .description("Anything", &crate::testing::theme(), |_| ())
            .action(icon::message_square(), "Topics", false, ());
        let mut ui = simulator(Element::from(header));
        ui.click(mark).unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }

    #[test]
    fn the_tooltip_of_the_threads_does_not_change_the_focus() {
        use crate::component::{entry, layer};
        use crate::testing;
        use iced::keyboard::Modifiers;

        let header = header(Channel::Public, "general").threads(
            false,
            |_| "threads",
            || layout::space().boxed(),
        );
        let field = entry::field("Message").value("").on_input(|_| "typed");
        let content = column([View::from(Element::from(header)), field.into()]);
        let window = layer::root(content.width(Fill).height(Fill)).boxed();
        let mut ui = testing::view(window, (600.0, 300.0));
        ui.click("Message").unwrap();
        let mark = ui.find(testing::symbol("spool")).unwrap().bounds().center();
        testing::rest(&mut ui, mark.x, mark.y);
        assert!(ui.find("Threads").is_ok(), "the hint is there");
        let _ = ui.simulate([testing::press(Modifiers::empty(), 'a')]);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["typed"]);
    }

    #[test]
    fn a_header_describes_its_channel() {
        let header = header::<()>(Channel::Forum, "design").description(
            "Shapes and\n\n- `colors`",
            &crate::testing::theme(),
            |_| (),
        );
        let mut ui = simulator(Element::from(header));
        assert!(ui.find("Shapes and colors").is_ok());
    }

    const LONG: &str = "Quick chats about `iced` with [people](https://iced.rs) who use it, \
                        and *some* who do not";

    #[test]
    fn a_link_of_the_description_is_pressed() {
        let theme = crate::testing::theme();
        let header = header(Channel::Public, "general");
        let header = header.description("[here](https://a.example)", &theme, |link| link);
        let mut ui = crate::testing::view(Element::from(header), (900.0, 300.0));
        crate::testing::click(&mut ui, 140.0, 24.0);
        let links: Vec<String> = ui.into_messages().collect();
        assert_eq!(links, ["https://a.example"]);
    }

    #[test]
    fn a_description_that_is_cut_opens() {
        let theme = crate::testing::theme();
        let opens = |width: f32| {
            let header = header::<()>(Channel::Public, "general");
            let header = header.description(LONG, &theme, |_| ());
            let mut ui = crate::testing::view(Element::from(header), (width, 300.0));
            crate::testing::wait(&mut ui);
            let before = crate::testing::words(&mut ui).len();
            crate::testing::click(&mut ui, 140.0, 24.0);
            crate::testing::wait(&mut ui);
            crate::testing::words(&mut ui).len() > before
        };
        assert!(opens(300.0));
        assert!(!opens(1200.0));
    }
}
