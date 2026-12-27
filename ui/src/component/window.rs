//! The layout of the whole window: the title bar at the top, and the panes
//! below it.

use iced::widget::Id;
use iced::widget::image;
use iced::widget::image::Handle;
use iced::{Event, mouse};

use super::edge::Edge;
pub use super::grip::Drag;
use super::grip::grip;
use super::layer::root;
use super::listener::{Outcome, is_escape, listener};
use super::pane::{Pane, cornered, ground, pane};
use super::reveal;
use super::tooltip::{Side, tooltip};
use super::{
    Tone, View, button, column, container, context, divider, footer, glyph, row, scroll_area, text,
    toolbar,
};
use crate::interaction::{mouse_area, opaque};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// Whether the app draws its own title bar, behind the window buttons.
pub(crate) const HAS_TITLE_BAR: bool = cfg!(target_os = "macos");

/// Put `content` below a title bar with the name of what is open. The bar only
/// exists on macOS, where the window buttons are drawn over the app.
pub fn frame<'a, Message: 'a>(
    title: &'a str,
    picture: Option<&'a Handle>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    window(title, picture, content, None)
}

/// The main window. The two mouse buttons retrace the same visits as the
/// arrows next to the window controls.
pub fn navigable<'a, Message: Clone + 'a>(
    title: &'a str,
    picture: Option<&'a Handle>,
    content: Element<'a, Message>,
    back: Option<Message>,
    forward: Option<Message>,
) -> Element<'a, Message> {
    let action = |mark, name: &'static str, message: Option<Message>| {
        let mark = glyph(mark).size(18.0).tone(Tone::Inherit);
        let button = button::square(mark, toolbar::ACTION)
            .style(theme::button::navigation)
            .disabled(message.is_none())
            .on_press_maybe(message);
        tooltip(button, Side::Bottom, name)
    };
    let arrows = row![
        action(icon::chevron_left(), "Back", back.clone()),
        action(icon::chevron_right(), "Forward", forward.clone()),
    ]
    .spacing(GAP);
    let controls = container(arrows)
        .padding(padding::left(LEFT))
        .center_y(theme::TITLE_BAR);
    let window = window(title, picture, content, Some(controls.into()));
    listener(window, move |event, _| match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => back.clone(),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => forward.clone(),
        _ => None,
    })
    .boxed()
}

const GAP: f32 = 4.0;
const ARROWS: f32 = 2.0 * toolbar::ACTION + GAP;
/// Leave room for the traffic lights on macOS. With a native title elsewhere,
/// center both arrows over the rail.
const LEFT: f32 = if HAS_TITLE_BAR {
    83.0
} else {
    (theme::RAIL - ARROWS) / 2.0
};

fn window<'a, Message: 'a>(
    title: &'a str,
    picture: Option<&'a Handle>,
    content: Element<'a, Message>,
    mut controls: Option<View<'a, Message>>,
) -> Element<'a, Message> {
    let mut parts: Vec<View<'a, Message>> = Vec::new();
    if HAS_TITLE_BAR {
        let picture = picture.map(|picture| {
            let picture = image(picture.clone()).width(16).height(16).border_radius(4);
            View::<'a, Message>::from(picture)
        });
        let title = text::snug(text::label(title).style(Tone::Body));
        let name = row(picture.into_iter().chain([title.into()]))
            .spacing(6)
            .align_y(Center)
            .width(text::own());
        let inset = if controls.is_some() {
            LEFT + ARROWS + theme::MARGIN
        } else {
            0.0
        };
        let name = layout::center_x(name)
            .center_y(theme::TITLE_BAR)
            .padding(padding::horizontal(inset));
        parts.push(layout::stack![name].extend(controls.take()).into());
    }
    let body = container(content).width(Fill).height(Fill);
    parts.push(match controls {
        // The top of the rail is left clear for these controls.
        Some(arrows) => layout::stack![body].push_under(arrows).into(),
        None => body.into(),
    });
    let window = container(column(parts).width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(theme::container::window);
    root(window).boxed()
}

/// A page that shows in the place of a conversation.
pub fn page<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    pane(Pane::Page, content)
}

/// The rail, sidebar and conversation of an organization. The compact footer
/// starts under the sidebar, leaving the full height of the window to the rail.
pub fn panes<'a, Message: 'a>(
    rail: Element<'a, Message>,
    sidebar: Element<'a, Message>,
    user_bar: Element<'a, Message>,
    conversation: Element<'a, Message>,
    is_compact: bool,
) -> Element<'a, Message> {
    // The background of the sidebar continues behind the user bar.
    let ground = row![
        layout::space().width(theme::RAIL),
        ground(Pane::Sidebar, theme::RADIUS_PANEL)
    ];
    // Only the insets change between layouts. Keep the sidebar and the
    // account controls in their slots to preserve scroll position and focus.
    let (edge, rail_bottom, bar_left) = if is_compact {
        (Edge::Compact, 0.0, theme::RAIL + 1.0)
    } else {
        (Edge::Panel, theme::DOCK + theme::MARGIN, 0.0)
    };
    let rail = container(rail)
        .padding(padding::bottom(rail_bottom))
        .width(theme::RAIL)
        .height(Fill);
    let sidebar = container(sidebar)
        .padding(padding::left(theme::RAIL + 1.0).top(1))
        .width(Fill)
        .height(Fill);
    let user_bar = container(user_bar)
        .padding(padding::left(bar_left))
        .width(Fill);
    let edge = container(edge.boxed())
        .padding(padding::left(theme::RAIL).bottom(rail_bottom))
        .width(Fill)
        .height(Fill);
    let left = layout::stack![
        ground.width(Fill).height(Fill),
        rail,
        column![sidebar, user_bar].width(Fill).height(Fill),
        edge,
    ]
    .width(theme::RAIL + theme::SIDEBAR)
    .height(Fill);
    let divider = if is_compact {
        footer::divider()
    } else {
        divider::panes()
    };
    row![
        left,
        divider,
        column![divider::panel(), conversation]
            .width(Fill)
            .height(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Put the content on the panel, inside its border.
fn panel<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    let content = container(content).padding(padding::left(1).top(1));
    layout::stack![content.width(Fill).height(Fill), Edge::Panel.boxed()]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The layout for a page without an organization: only the rail and `content`.
pub fn plain<'a, Message: 'a>(
    rail: Element<'a, Message>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    // The border is one pixel wide, so the content's corner is that much
    // smaller.
    let content = cornered(Pane::Page, theme::RADIUS_PANEL - 1.0, content);
    row![rail, panel(content)].width(Fill).height(Fill).into()
}

/// The channel sidebar. Right clicks anywhere in the scrolling area outside
/// the rows open the sidebar menu, even when every row is hidden.
pub fn sidebar<'a, Message: Clone + 'a>(
    heading: Element<'a, Message>,
    rows: Vec<Element<'a, Message>>,
    on_context: Message,
) -> Element<'a, Message> {
    let list = column(rows).width(Fill).padding(padding::bottom(16));
    let list = scroll_area(list).id(SIDEBAR).width(Fill).height(Fill);
    let area = context::target(container(list).width(Fill).height(Fill), on_context);
    directory(heading, area.into())
}

const SIDEBAR: Id = Id::new("sidebar");
const OPEN: Id = Id::new("open in the sidebar");

/// Marks the open row of the sidebar, so that [`reveal_open`] can find it.
pub fn open_row<'a, Message: 'a>(row: Element<'a, Message>) -> Element<'a, Message> {
    container(row).id(OPEN).width(Fill).into()
}

/// Scroll the sidebar to the open row, if it isn't visible.
pub fn reveal_open<Message: Send + 'static>() -> Task<Message> {
    reveal::row(SIDEBAR, OPEN)
}

/// A sidebar with a `heading` above a `list` that does its own scrolling.
pub fn directory<'a, Message: 'a>(
    heading: Element<'a, Message>,
    list: Element<'a, Message>,
) -> Element<'a, Message> {
    column![heading, container(list).width(Fill).height(Fill)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Where the member list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// At the right of the conversation.
    Beside,
    /// On top of the conversation, in a window too narrow to show both. It
    /// closes on a press beside it.
    Over,
}

/// Put the messages of a conversation below its header.
pub fn with_header<'a, Message: 'a>(
    header: Element<'a, Message>,
    messages: Element<'a, Message>,
) -> Element<'a, Message> {
    let messages = container(messages).width(Fill).height(Fill);
    column![header, messages].width(Fill).height(Fill).into()
}

/// A second conversation at the right of the first, such as a thread.
pub struct Beside<'a, Message> {
    /// Builds it. The argument is whether it covers the first conversation,
    /// because the window has no room for both.
    pub view: Box<dyn Fn(bool) -> Element<'a, Message> + 'a>,
    /// The width that the user dragged it to, if they did.
    pub width: Option<f32>,
    /// Published while the user resizes it.
    pub on_drag: fn(Drag) -> Message,
    /// Published when Escape is pressed, to close it.
    pub on_leave: Message,
}

/// A conversation: the `header` above the `messages`, with the `members` beside
/// or on top of them.
///
/// `header` gets where the member list goes, and the maximum height of a
/// popover that opens below the header without covering the composer. `members`
/// returns `None` while the list is hidden. `on_leave` is published to close
/// the list while it is on top.
///
/// The second conversation in `beside` is at the right, or covers the first one
/// in a narrow window.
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
            .height(Fill);
        let main = column![header(room, most_below(size.height)), body]
            .width(Fill)
            .height(Fill);

        // The first conversation has the same place in the widget tree with and
        // without a second one, so it keeps its scroll position.
        let mut panes: Vec<View<'a, Message>> = vec![main.into()];
        let mut cover = None;
        if let Some(beside) = &beside {
            let most = size.width - 1.0 - theme::CONVERSATION_MIN;
            let is_alone = most < theme::CONVERSATION_MIN;
            let on_leave = beside.on_leave.clone();
            let view = listener((beside.view)(is_alone), move |event, outcome| {
                let is_free = outcome != Outcome::Captured;
                (is_free && is_escape(event)).then(|| on_leave.clone())
            });
            let view = view.boxed();
            if is_alone {
                cover = Some(opaque(pane(Pane::Page, view)).into());
            } else {
                let range = theme::CONVERSATION_MIN..=most;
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
            .into()
    });
    pane(Pane::Page, content.boxed())
}

/// The maximum height of a popover that opens below the header of a
/// conversation without covering its composer.
fn most_below(height: f32) -> f32 {
    /// Lower than this it would be useless, so it covers the composer instead.
    const MIN: f32 = 240.0;
    /// The space around the popover.
    const AROUND: f32 = 5.0 * theme::MARGIN;

    (height - theme::HEADER - theme::DOCK - AROUND).max(MIN)
}

/// The member list on top of the conversation. A press beside it or Escape
/// closes it.
fn over<'a, Message: Clone + 'static>(
    members: Element<'a, Message>,
    on_leave: Message,
) -> Element<'a, Message> {
    let beside = layout::space().width(Fill).height(Fill);
    let beside = opaque(mouse_area(beside).on_press(on_leave.clone()));
    let width = iced::advanced::Widget::size(&members).width;
    let members = container(opaque(pane(Pane::Page, members)))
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
    use crate::component::organization;
    use crate::testing;
    use iced::keyboard::key::Named;
    use iced::mouse::Button;

    const SIZE: (f32, f32) = (720.0, 480.0);

    fn history(
        back: Option<&'static str>,
        forward: Option<&'static str>,
    ) -> Element<'static, &'static str> {
        let home = organization::tile("Home").on_press("home");
        let org = organization::tile("Zoo").on_press("org");
        let rail = organization::rail([home.into()], [org.into()], organization::add("add"));
        let body = plain(rail, text::body("Chat").into());
        navigable("Tidepool", None, body, back, forward)
    }

    #[test]
    fn navigation_clears_the_window_controls_title_and_first_tile() {
        let mut ui = testing::view(history(Some("back"), Some("forward")), SIZE);
        let back = ui.click(testing::symbol("chevron_left")).unwrap().bounds();
        let forward = ui.click(testing::symbol("chevron_right")).unwrap().bounds();
        let home = ui.click("H").unwrap().bounds();
        assert_eq!(back.center_x(), if HAS_TITLE_BAR { 97.0 } else { 20.0 });
        assert_eq!(forward.center_x() - back.center_x(), 32.0);
        assert_eq!(back.center_y(), 16.0);
        assert_eq!(forward.center_y(), back.center_y());
        assert!(home.y >= theme::TITLE_BAR);
        if HAS_TITLE_BAR {
            let title = ui.find("Tidepool").unwrap().bounds();
            assert!((title.center_x() - SIZE.0 / 2.0).abs() <= 0.5, "{title:?}");
            testing::click(&mut ui, 60.0, 16.0);
            testing::click(&mut ui, 180.0, 16.0);
        } else {
            assert!(ui.find("Tidepool").is_err());
            assert!(ui.find("Chat").unwrap().bounds().y < theme::TITLE_BAR);
        }
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["back", "forward", "home"]
        );
    }

    #[test]
    fn mouse_history_buttons_navigate_once_on_press_and_leave_focus_alone() {
        let mut ui = testing::view(history(Some("back"), Some("forward")), SIZE);
        ui.click("H").unwrap();
        for button in [Button::Back, Button::Forward, Button::Middle, Button::Right] {
            let _ = ui.simulate([
                iced::Event::Mouse(mouse::Event::ButtonPressed(button)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(button)),
            ]);
        }
        ui.tap_key(Named::Enter);
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["home", "back", "forward", "home"]
        );
    }

    #[test]
    fn disabled_navigation_ignores_clicks_mouse_buttons_and_tab() {
        let mut ui = testing::view(history(None, None), SIZE);
        ui.click(testing::symbol("chevron_left")).unwrap();
        ui.click(testing::symbol("chevron_right")).unwrap();
        let _ = ui.simulate([
            iced::Event::Mouse(mouse::Event::ButtonPressed(Button::Back)),
            iced::Event::Mouse(mouse::Event::ButtonPressed(Button::Forward)),
        ]);
        testing::focus_next(&mut ui);
        ui.tap_key(Named::Enter);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["home"]);
    }

    #[test]
    fn the_compact_footer_joins_both_dividers_and_stops_at_the_rail() {
        let dock = theme::compact_dock();
        for id in ["blood", "light"] {
            let scheme = theme::scheme::find(id).unwrap().with_gradient(true);
            let theme = crate::Theme::from(&scheme);
            for scale in [1, 2] {
                let bar = || footer::footer(layout::space().width(Fill).height(dock));
                let blank = || layout::space().width(Fill).height(Fill).boxed();
                let chat = crate::component::column![blank(), bar()]
                    .width(Fill)
                    .height(Fill);
                let rail = layout::space().width(theme::RAIL).height(Fill).boxed();
                let content = panes::<()>(rail, blank(), bar(), page(chat.into()), true);
                let window = frame("Chat", None, content);
                let size = (760.0, 140.0);
                let picture = testing::picture(window, size, None, &theme, scale as f32);
                let bare = frame("Chat", None, blank());
                let bare = testing::picture(bare, size, None, &theme, scale as f32);
                let stride = 4 * picture.width as usize;
                let title = testing::TITLE_BAR as usize * scale;
                let corner = title + theme::RADIUS_PANEL as usize * scale;
                let top = picture.height as usize - (dock as usize + 1) * scale;
                let rail = theme::RAIL as usize * scale;
                let divider = (theme::RAIL + theme::SIDEBAR) as usize * scale;
                let pixel = |y| {
                    let at = y * stride + (rail + scale) * 4;
                    &picture.pixels[at..at + 4]
                };
                let line = pixel(top);
                let fill = pixel(top + scale);
                assert_ne!(line, fill);
                let rows = picture.pixels.chunks_exact(stride);
                for (y, row) in rows.enumerate().skip(title) {
                    let start = y * stride;
                    assert_eq!(&row[..rail * 4], &bare.pixels[start..start + rail * 4]);
                    let pixels = row.as_chunks::<4>().0;
                    for (x, pixel) in pixels.iter().enumerate().skip(rail) {
                        let side = y >= corner && x < rail + scale;
                        let middle = (divider..divider + scale).contains(&x);
                        if side || middle || (top..top + scale).contains(&y) {
                            assert_eq!(pixel, line, "{id} {scale}× at {x},{y}");
                        } else if y >= top {
                            assert_eq!(pixel, fill, "{id} {scale}× at {x},{y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_last_rail_button_can_be_clicked_beside_the_compact_footer() {
        use crate::component::{Presence, button, person};

        let size = (760.0, 300.0);
        for compact in [false, true] {
            let add = button::small("Add").on_press("add");
            let rail = layout::bottom(add).width(theme::RAIL);
            let bar = if compact {
                person::compact(Presence::Active, vec![])
            } else {
                person::bar(7, "Ada", None, Presence::Active, vec![])
            };
            let blank = || layout::space().width(Fill).height(Fill).boxed();
            let window = panes(rail.into(), blank(), bar, blank(), compact);
            let mut ui = testing::view(window, size);
            let button = ui.click("Add").unwrap().bounds();
            let bottom = if compact {
                size.1
            } else {
                size.1 - theme::DOCK - theme::MARGIN
            };
            assert!((button.center_y() - (bottom - 17.0)).abs() < 1.0);
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["add"]);
        }
    }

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
        sidebar(layout::space().height(48).boxed(), rows.collect(), ())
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
        let least = theme::CONVERSATION_MIN;
        let drags = [Drag::To(450.0), Drag::To(1000.0 - 1.0 - least), Drag::Done];
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, drags.map(Event::Drag));
        // A drag that starts anywhere else does nothing.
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
