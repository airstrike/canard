//! The frame of the whole window: the strip along its top, and the panes
//! below it.

use iced::widget::image;
use iced::widget::image::Handle;
use iced::widget::{Id, Text, mouse_area, opaque};

use super::edge::Edge;
pub use super::grip::Drag;
use super::grip::grip;
use super::layer::floor;
use super::listener::{Reception, is_escape, listener};
use super::pane::{Pane, cornered, ground, pane};
use super::reveal;
use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, column, container, divider, glyph, row, scroll_area, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Theme, Widget, layout, padding, theme};

/// Whether the app draws the strip that holds the window's own buttons.
pub(crate) const HAS_TITLE_BAR: bool = cfg!(target_os = "macos");

/// Something new to be had, at the end of the strip along the top.
pub fn action<'a, Message: Clone + 'static>(
    icon: Text<'a, Theme>,
    words: &'a str,
    on_press: Message,
) -> Element<'a, Message> {
    let icon = glyph(icon).size(16.0).tone(Tone::Success);
    let button = button::square(icon, ACTION).on_press(on_press);
    tooltip(button, Side::Left, words)
}

/// The width and height of an [`action`].
const ACTION: f32 = 24.0;

/// Put `content` below a strip that names what is open, with an [`action`] at
/// its end. The strip is only there when the window's own buttons sit on top
/// of the app.
pub fn frame<'a, Message: 'a>(
    title: &'a str,
    picture: Option<&'a Handle>,
    action: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut parts: Vec<View<'a, Message>> = Vec::new();
    if HAS_TITLE_BAR {
        let picture = picture.map(|picture| {
            let picture = image(picture.clone()).width(16).height(16).border_radius(4);
            View::<'a, Message>::from(picture.boxed())
        });
        let title = text::label(title).style(Tone::Body);
        let name = row(picture.into_iter().chain([title.into()]))
            .spacing(6)
            .align_y(Center);
        let name = layout::center_x(name).center_y(theme::TITLE_BAR);
        let action = action.map(|action| -> Element<'a, Message> {
            let action = layout::right(action).center_y(theme::TITLE_BAR);
            action.padding(padding::right(theme::MARGIN)).into()
        });
        let strip = layout::stack([Element::from(name)].into_iter().chain(action));
        parts.push(strip.boxed().into());
    }
    parts.push(container(content).width(Fill).height(Fill).into());
    let window = container(column(parts).width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(theme::container::window);
    floor(window).boxed()
}

/// A page of its own in place of a conversation.
pub fn page<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    pane(Pane::Page, content)
}

/// Lay out an organization: the rail and the sidebar with the user bar below
/// both, then the conversation.
pub fn panes<'a, Message: 'a>(
    rail: Element<'a, Message>,
    sidebar: Element<'a, Message>,
    user_bar: Element<'a, Message>,
    conversation: Element<'a, Message>,
) -> Element<'a, Message> {
    // The sidebar goes on behind the user bar.
    let ground = row![
        layout::space().width(theme::RAIL).boxed(),
        ground(Pane::Sidebar, theme::RADIUS_PANEL)
    ];
    let content = column![
        row![rail, panel(sidebar)].width(Fill).height(Fill),
        user_bar
    ];
    let left = layout::stack![
        Element::from(ground.width(Fill).height(Fill)),
        Element::from(content.width(Fill).height(Fill)),
    ]
    .width(theme::RAIL + theme::SIDEBAR)
    .height(Fill)
    .boxed();
    row![
        left,
        divider::panes(),
        column![divider::panel(), conversation]
            .width(Fill)
            .height(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Draw the edge of the panel around what is at its corner.
fn panel<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    let content = container(content).padding(padding::left(1).top(1));
    layout::stack![
        Element::from(content.width(Fill).height(Fill)),
        Edge.boxed()
    ]
    .width(Fill)
    .height(Fill)
    .boxed()
}

/// Lay out the rail beside `content` that is not an organization.
pub fn bare<'a, Message: 'a>(
    rail: Element<'a, Message>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    // Within the edge, which is a pixel wide.
    let content = cornered(Pane::Page, theme::RADIUS_PANEL - 1.0, content);
    row![rail, panel(content)].width(Fill).height(Fill).into()
}

/// The channel sidebar: the `heading` of the organization above rows that
/// scroll.
pub fn sidebar<'a, Message: 'a>(
    heading: Element<'a, Message>,
    rows: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let list = column(rows).width(Fill).padding(padding::bottom(16));
    let list = scroll_area(list).id(SIDEBAR).width(Fill).height(Fill);
    listed(heading, container(list).width(Fill).height(Fill).into())
}

const SIDEBAR: Id = Id::new("sidebar");
const OPEN: Id = Id::new("open in the sidebar");

/// The row of the sidebar that is open, for [`reveal_open`].
pub fn open_row<'a, Message: 'a>(row: Element<'a, Message>) -> Element<'a, Message> {
    container(row).id(OPEN).width(Fill).into()
}

/// Scroll the sidebar to the row that is open, if it is out of sight.
pub fn reveal_open<Message: Send + 'static>() -> Task<Message> {
    reveal::row(SIDEBAR, OPEN)
}

/// A sidebar with a `list` that scrolls on its own below the `heading`.
pub fn listed<'a, Message: 'a>(
    heading: Element<'a, Message>,
    list: Element<'a, Message>,
) -> Element<'a, Message> {
    column![heading, container(list).width(Fill).height(Fill)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Where the members are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// On the right of the conversation.
    Beside,
    /// On top of a conversation that has no room for them beside it, for a
    /// moment.
    Over,
}

/// Put a conversation below its header.
pub fn below<'a, Message: 'a>(
    header: Element<'a, Message>,
    messages: Element<'a, Message>,
) -> Element<'a, Message> {
    let messages = container(messages).width(Fill).height(Fill);
    column![header, messages].width(Fill).height(Fill).into()
}

/// A second conversation, at the right of the first.
pub struct Beside<'a, Message> {
    /// Builds it, given whether it is all that the window has room for.
    pub view: Box<dyn Fn(bool) -> Element<'a, Message> + 'a>,
    /// How wide the person made it, if they did.
    pub width: Option<f32>,
    /// Published while they do.
    pub on_drag: fn(Drag) -> Message,
    /// Closes it.
    pub on_leave: Message,
}

/// The conversation below its header, which is told how high something can be
/// that hangs from it without reaching the composer. Then come the `members`
/// where the window has room for them, if they are shown there. `on_leave`
/// closes those on top.
/// Another conversation can be `beside` it, or cover it in a narrow window.
pub fn conversation<'a, Message: Clone + 'static>(
    header: impl Fn(Room, f32) -> Element<'a, Message> + 'a,
    messages: impl Fn() -> Element<'a, Message> + 'a,
    members: impl Fn(Room) -> Option<Element<'a, Message>> + 'a,
    on_leave: Message,
    beside: Option<Beside<'a, Message>>,
) -> Element<'a, Message> {
    let content = layout::responsive(move |size| -> Element<'a, Message> {
        let room = if size.width < theme::MEMBERS_BREAKPOINT {
            Room::Over
        } else {
            Room::Beside
        };
        let messages = container(messages()).width(Fill).height(Fill);
        let mut across: Vec<View<'a, Message>> = vec![messages.into()];
        let mut above = None;
        match (members(room), room) {
            (Some(members), Room::Beside) => {
                across.extend([divider::panes().into(), members.into()]);
            }
            (Some(members), Room::Over) => above = Some(over(members, on_leave.clone())),
            (None, _) => {}
        }
        let body = row(across).width(Fill).height(Fill);
        let body = layout::stack([Element::from(body)].into_iter().chain(above))
            .width(Fill)
            .height(Fill)
            .boxed();
        let main = column![header(room, most_below(size.height)), body]
            .width(Fill)
            .height(Fill);

        // The first conversation is at the same place in the tree with and
        // without another, so it stays where it was scrolled.
        let mut panes: Vec<View<'a, Message>> = vec![main.into()];
        let mut cover = None;
        if let Some(beside) = &beside {
            let most = size.width - 1.0 - theme::CONVERSATION_LEAST;
            let is_alone = most < theme::CONVERSATION_LEAST;
            let on_leave = beside.on_leave.clone();
            let view = listener((beside.view)(is_alone), move |event, reception| {
                let is_free = reception != Reception::Taken;
                (is_free && is_escape(event)).then(|| on_leave.clone())
            });
            let view = view.boxed();
            if is_alone {
                cover = Some(opaque(pane(Pane::Page, view)).boxed());
            } else {
                let range = theme::CONVERSATION_LEAST..=most;
                let width = beside.width.unwrap_or(size.width * 0.5);
                let width = width.clamp(*range.start(), *range.end()).round();
                let view = container(view).width(width).height(Fill);
                panes.extend([
                    grip(width, range, beside.on_drag).boxed().into(),
                    view.into(),
                ]);
            }
        }
        let panes = row(panes).width(Fill).height(Fill);
        layout::stack([Element::from(panes)].into_iter().chain(cover))
            .width(Fill)
            .height(Fill)
            .boxed()
    });
    pane(Pane::Page, content.boxed())
}

/// How high something is at most that hangs from the header of a conversation
/// and leaves its composer in sight.
fn most_below(height: f32) -> f32 {
    /// Below that it is of no use, and covers the composer.
    const LEAST: f32 = 240.0;
    /// The space around it.
    const AROUND: f32 = 5.0 * theme::MARGIN;

    (height - theme::HEADER - theme::DOCK - AROUND).max(LEAST)
}

/// Members at the right edge, which a press beside them or Escape closes.
fn over<'a, Message: Clone + 'static>(
    members: Element<'a, Message>,
    on_leave: Message,
) -> Element<'a, Message> {
    let beside = layout::space().width(Fill).height(Fill);
    let beside = opaque(mouse_area(beside).on_press(on_leave.clone())).boxed();
    let width = iced::advanced::Widget::size(&members).width;
    let members = container(opaque(pane(Pane::Page, members)).boxed())
        .width(width)
        .height(Fill);
    let content = row![beside, divider::panes(), members]
        .width(Fill)
        .height(Fill);
    listener(content.into(), move |event, _| {
        is_escape(event).then(|| on_leave.clone())
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use iced::keyboard::key::Named;

    #[test]
    fn members_on_top_leave_with_a_press_beside_them_and_escape() {
        let view = |width| {
            let words = |words: &'static str| Element::from(text::body(words));
            let content = conversation(
                move |_, _| words("header"),
                move || words("messages"),
                move |room| Some(words(if room == Room::Over { "over" } else { "beside" })),
                (),
                None,
            );
            testing::view(content, (width, 400.0))
        };
        assert!(view(900.0).find("beside").is_ok());
        let mut ui = view(600.0);
        assert!(ui.find("over").is_ok());
        testing::click(&mut ui, 500.0, 200.0);
        assert_eq!(ui.into_messages().count(), 0);
        let mut ui = view(600.0);
        testing::click(&mut ui, 100.0, 200.0);
        assert_eq!(ui.into_messages().count(), 1);
        let mut ui = view(600.0);
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().count(), 1);
    }

    fn channels(open: usize) -> Element<'static, ()> {
        let rows = (0..40).map(|index| {
            let row = container(text::body(format!("channel {index}"))).height(30);
            if index == open {
                open_row(row.into())
            } else {
                row.into()
            }
        });
        sidebar(layout::space().height(48).boxed(), rows.collect())
    }

    #[test]
    fn the_sidebar_scrolls_no_further_than_to_the_open_row() {
        use iced_test::futures::futures::executor::block_on;

        let mut frames = testing::Frames::new((264.0, 348.0));
        for (open, top) in [(2, 108.0), (20, 318.0), (15, 168.0), (3, 48.0), (0, 48.0)] {
            block_on(frames.run(|| channels(open), reveal_open()));
            let found = frames.find(channels(open), &format!("channel {open}"));
            assert_eq!(found.map(|it| it.y), Some(top), "{open}");
        }
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Event {
        Drag(Drag),
        Leave,
    }

    fn two(width: Option<f32>) -> Element<'static, Event> {
        let words = |words: &'static str| Element::from(text::body(words));
        let beside = Beside {
            view: Box::new(move |is_alone| words(if is_alone { "alone" } else { "second" })),
            width,
            on_drag: Event::Drag,
            on_leave: Event::Leave,
        };
        conversation(
            move |_, _| words("header"),
            move || words("first"),
            |_| None,
            Event::Leave,
            Some(beside),
        )
    }

    #[test]
    fn the_border_of_two_conversations_is_dragged_within_limits() {
        let mut ui = testing::view(two(Some(400.0)), (1000.0, 400.0));
        assert!(ui.find("first").is_ok() && ui.find("second").is_ok());
        testing::drag(&mut ui, [(600.0, 200.0), (550.0, 220.0), (10.0, 200.0)]);
        let least = theme::CONVERSATION_LEAST;
        let drags = [Drag::To(450.0), Drag::To(1000.0 - 1.0 - least), Drag::Done];
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, drags.map(Event::Drag));
        // Elsewhere nothing is dragged.
        let mut ui = testing::view(two(Some(400.0)), (1000.0, 400.0));
        testing::drag(&mut ui, [(300.0, 200.0), (200.0, 200.0)]);
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn a_second_conversation_covers_the_first_in_a_narrow_window() {
        for (width, words) in [(700.0, "alone"), (800.0, "second")] {
            let mut ui = testing::view(two(None), (width, 400.0));
            assert!(ui.find(words).is_ok(), "{width}");
            let _ = ui.tap_key(Named::Escape);
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Event::Leave]);
        }
    }
}
