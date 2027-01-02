//! The messages of a conversation: the list that scrolls, the welcome at its
//! start, and the date and "NEW" lines between messages.

mod jump;

use std::borrow::Cow;

use iced::Task;
use iced::mouse::Interaction;
use iced::widget::Id;
use icedcn::widget::scroller::{self, Animation, Position, Target};
use icedcn::{Top, Weight};

use super::anchor::{self, Edges};
use super::{
    Tone, View, button, column, container, distance, divider, footer, glyph, message, notice, row,
    skeleton, text, thread, toolbar, tooltip, typing,
};
use crate::interaction::opaque;
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The kind of channel, which decides its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Channel {
    /// Open to everyone in the organization.
    #[default]
    Public,
    /// Open to invited people only.
    Private,
    /// Organized by topic.
    Forum,
    /// For announcements.
    Announcements,
    /// For the rules of the organization.
    Rules,
}

impl Channel {
    /// The icon of this kind of channel.
    pub(super) fn glyph<'a>(self) -> super::Glyph<'a> {
        super::glyph::channel(self)
    }
}

/// A row of a [`list`], with a key that no other row has.
pub struct Item<'a, Message> {
    key: u64,
    content: Element<'a, Message>,
}

/// Create a row with this key.
pub fn item<'a, Message>(key: u64, content: impl Into<Element<'a, Message>>) -> Item<'a, Message> {
    Item {
        key,
        content: content.into(),
    }
}

/// How a list behaves at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    /// Whether the list stays scrolled to the end when messages arrive.
    pub is_followed: bool,
    /// Whether to show the "You're Viewing Older Messages" bar, with a button
    /// that jumps to the end.
    pub has_button: bool,
    /// The last row rests just above the typing strip.
    pub has_composer: bool,
}

/// Which part of a list is visible.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Viewport {
    /// Whether the end of the list is visible.
    pub is_at_end: bool,
    /// The keys of the visible rows. Rows at the very top are left out, since
    /// they are easily missed.
    pub rows: Vec<u64>,
}

/// Where a list is scrolled to when it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// At its last row.
    End,
    /// At the row with this key.
    Row(u64),
}

/// A list of `items` that scrolls. If they don't fill the list, they are at the
/// bottom. It opens at `opening`, and keeps its position when earlier items are
/// added above.
///
/// `on_scroll` is published with what is visible when that changes. `on_far` is
/// published with whether the end is more than the height of the list away.
/// `on_end` is published by the button that jumps to the end.
pub fn list<'a, Message: Clone + 'static>(
    id: impl Into<Id>,
    items: impl IntoIterator<Item = Item<'a, Message>>,
    opening: Opening,
    end: End,
    on_scroll: impl Fn(Viewport) -> Message + 'a,
    on_far: impl Fn(bool) -> Message + 'a,
    on_end: Message,
) -> Element<'a, Message> {
    let (position, start) = match opening {
        Opening::End => (Position::End, None),
        Opening::Row(row) => (Position::LastAnchor, Some(row)),
    };
    let items: Vec<_> = items.into_iter().collect();
    let keys: Vec<u64> = items.iter().map(|item| item.key).collect();
    let id = id.into();
    let bottom = if end.has_composer {
        typing::HEIGHT
    } else {
        0.0
    };
    let last = keys.last().copied();
    let list = scroller::scroller(items.into_iter().map(|item| {
        let is_opening = opening == Opening::Row(item.key);
        let content = container(item.content).id(jump::row(item.key)).width(Fill);
        // Pad outside the row's jump target. A separate permanent spacer
        // key would make unrelated conversations look like the same list.
        let content = if end.has_composer {
            let pad = if Some(item.key) == last { bottom } else { 0.0 };
            View::from(
                container(content)
                    .id(distance::ROW)
                    .padding(padding::bottom(pad))
                    .width(Fill),
            )
        } else {
            View::from(content)
        };
        scroller::item(item.key, content).anchor(is_opening)
    }))
    .id(id.clone())
    .height(iced::Shrink)
    .spacing(0.0)
    .padding(0.0)
    .default_scroll_position(position)
    // Keep some of the earlier messages visible above the opening row.
    .scroll_margin(jump::MARGIN)
    .auto_scroll(end.is_followed)
    .preserve_scroll_on_prepend(true)
    .end_control(
        end.has_button,
        container(older(on_end)).padding(padding::bottom(bottom)),
    );
    let list = if end.has_composer {
        distance::distance(list.into(), start, on_far).above_composer(
            id,
            keys,
            jump::MARGIN,
            on_scroll,
        )
    } else {
        let list = list.on_reader_change(move |reader| {
            // At the start of the list the rows at the top count too, since they
            // can't be scrolled any further into view.
            let rows = match (reader.can_scroll_up, reader.visible.last()) {
                (false, _) if !reader.can_scroll_down => keys.clone(),
                (false, Some(last)) => {
                    let end = keys.iter().position(|key| key == last);
                    keys[..end.map_or(0, |end| end + 1)].to_vec()
                }
                _ => reader.visible,
            };
            on_scroll(Viewport {
                is_at_end: !reader.can_scroll_down,
                rows,
            })
        });
        distance::distance(list.into(), start, on_far)
    };
    // Put a list with few rows at the bottom, next to the composer.
    layout::bottom(list.boxed()).width(Fill).into()
}

/// The bar that says that the visible messages are older ones, with a button
/// that jumps to the latest.
fn older<'a, Message: Clone + 'static>(on_latest: Message) -> View<'a, Message> {
    let present = button::small("Jump to Present").on_press(on_latest);
    pill("You're Viewing Older Messages".into(), present)
}

/// A floating bar over the messages, with text and a button. The messages behind
/// it don't react to the pointer.
fn pill<'a, Message: Clone + 'static>(
    words: Cow<'a, str>,
    button: button::Button<'a, Message>,
) -> View<'a, Message> {
    let words = text::role(words, theme::TEXT_BASE, Weight::Semibold, Tone::Title);
    let button = button
        .style(theme::button::primary)
        .interaction(Interaction::Pointer);
    let pill = row![text::snug(words), button]
        .spacing(12)
        .align_y(Center)
        .width(text::own());
    let pill = container(pill)
        .width(text::own())
        .padding(padding::vertical(8).left(16).right(8))
        .style(theme::container::floating);
    container(opaque(pill))
        .width(text::own())
        .padding(padding::horizontal(theme::MARGIN))
        .into()
}

/// Put the composer below the messages, with the line that says who is `typing`
/// between them.
pub fn with_composer<'a, Message: Clone + 'static>(
    messages: Element<'a, Message>,
    typing: Option<Element<'a, Message>>,
    composer: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let strip = layout::bottom(typing::strip(typing)).width(Fill);
    let messages = layout::stack![container(messages).width(Fill).height(Fill), strip];
    column![messages, composer.into()]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Put a bar with the `reason` why the user can't write here in the place of
/// the composer.
pub fn read_only<'a, Message: Clone + 'static>(
    messages: Element<'a, Message>,
    reason: impl Into<Cow<'a, str>>,
    is_compact: bool,
) -> Element<'a, Message> {
    let reason: Cow<'a, str> = reason.into();
    let bar = layout::center_x(text::small(reason));
    let bar = if is_compact {
        // A long reason can wrap in a narrow thread.
        footer::footer(bar.center_y(iced::Shrink.min(theme::compact_dock())))
    } else {
        footer::card(bar.center_y(theme::DOCK).style(theme::container::dock))
    };
    column![
        container(messages)
            .padding(padding::bottom(theme::MARGIN))
            .width(Fill)
            .height(Fill),
        bar
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Move the list with this id to its latest message.
pub fn scroll_to_end<Message: Send + 'static>(id: impl Into<Id>) -> Task<Message> {
    scroller::scroll_to(id, Target::End, Animation::Instant)
}

/// Scroll the list with this id to the row with this key, unless the row is
/// fully visible. Some of the earlier messages stay visible above it. Set
/// `has_bar` while the bar of [`unread`] covers the top of the list.
pub fn scroll_to_row<Message: Send + 'static>(
    id: impl Into<Id>,
    key: u64,
    has_bar: bool,
) -> Task<Message> {
    let list = id.into();
    let covered = if has_bar { BAR } else { 0.0 };
    jump::target(list.clone(), key, covered)
        .then(move |target| scroller::scroll_to(list.clone(), target, Animation::Instant))
}

/// Show a bar over `messages`, if there is one. The messages don't move when it
/// appears or disappears.
pub fn overlay<'a, Message: 'a>(
    messages: Element<'a, Message>,
    bar: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let bar = bar.unwrap_or_else(|| layout::space().boxed());
    layout::stack![messages, bar].into()
}

/// The bar that says that a message to jump to couldn't be loaded, over the
/// messages that are shown instead. Its button retries.
pub fn failed<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_retry: Message,
) -> Element<'a, Message> {
    let pill = pill(words.into(), button::small("Retry").on_press(on_retry));
    layout::center_x(pill)
        .padding(padding::top(theme::MARGIN))
        .into()
}

/// The height of the bar of [`unread`].
const BAR: f32 = 32.0;

/// The bar over the messages that says that there are new ones out of view.
/// Pressing it publishes `on_jump`, to go to them. Its button publishes
/// `on_read`, to mark them as read.
pub fn unread<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_jump: Message,
    on_read: Message,
) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    let role = |words| text::role(words, theme::TEXT_LABEL, Weight::Semibold, Tone::Inherit);
    let read = row![
        role("Mark as Read".into()),
        glyph(icon::check()).size(14.0).tone(Tone::Inherit),
    ]
    .spacing(6)
    .align_y(Center);
    let read = button::chip(read)
        .height(24)
        .style(theme::button::notice)
        .on_press(on_read);
    let content = row![text::line(role(words)), read]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill);
    let bar = button::block(content, BAR)
        .padding(padding::left(12).right(4))
        .style(theme::button::notice_bar)
        .on_press(on_jump);
    container(bar)
        .padding(padding::horizontal(theme::GUTTER_INSET))
        .width(Fill)
        .into()
}

/// The "NEW" line above the first new message. If a new day starts at that
/// message too, pass the `date`: this line then replaces the one of [`day`],
/// and has the date in the same place.
pub fn divider<'a, Message: 'a>(date: Option<String>) -> Element<'a, Message> {
    let tag = text::role("NEW", theme::TEXT_TINY, Weight::Bold, Tone::Inherit);
    let tag = container(tag)
        .padding(padding::horizontal(5))
        .center_y(16)
        .style(theme::container::alert);
    match date {
        Some(date) => dated(divider::unread, date, Tone::Danger, Some(tag.into())),
        None => {
            let line = container(divider::unread()).width(Fill);
            container(row![line, tag].align_y(Center).width(Fill))
                .padding(padding::horizontal(theme::GUTTER_INSET).top(12).bottom(2))
                .width(Fill)
                .into()
        }
    }
}

/// An error above the messages, with a button to retry.
pub fn problem<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_retry: Message,
) -> Element<'a, Message> {
    container(notice::problem(words, on_retry))
        .padding(padding::all(theme::GUTTER_INSET))
        .width(Fill)
        .into()
}

/// The start of a channel, above its first message. `color` is the color of the
/// icon, as red, green and blue.
pub fn welcome<'a, Message: 'a>(
    channel: Channel,
    color: Option<[u8; 3]>,
    title: impl Into<Cow<'a, str>>,
    description: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    let title: Cow<'a, str> = title.into();
    let description: Cow<'a, str> = description.into();
    container(
        column![
            emblem(channel.glyph().tone(Tone::Body.with_color(color))),
            text::display(title),
            text::body(description).style(Tone::Muted)
        ]
        .spacing(theme::MARGIN)
        .width(Fill),
    )
    .width(Fill)
    .padding(padding::all(theme::GUTTER_INSET).top(48))
    .into()
}

/// The start of a thread or a post, above its first message. It shows the title
/// and who started it. Pressing the name, which is in this `tone`, publishes
/// `on_press`.
pub fn beginning<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    author: Option<(Cow<'a, str>, Tone)>,
    on_press: impl Fn(Edges) -> Message + 'a,
) -> Element<'a, Message> {
    let title: Cow<'a, str> = title.into();
    let title = text::mixed(title, theme::TEXT_DISPLAY, Weight::Bold, Tone::Title);
    let author = author.map(|(name, tone)| {
        let role = |words, weight, tone| text::role(words, theme::TEXT_BODY, weight, tone);
        let name = Element::from(role(name, Weight::Semibold, tone));
        row![
            role(Cow::from("Started by"), Weight::Normal, Tone::Muted),
            Element::from(anchor::pressable(name, on_press)),
        ]
        .spacing(4)
        .into()
    });
    let parts: [View<'a, Message>; 2] = [emblem(thread::mark()), title];
    let parts = column(parts.into_iter().chain(author));
    container(parts.spacing(theme::MARGIN).width(Fill))
        .width(Fill)
        .padding(padding::all(theme::GUTTER_INSET).top(48))
        .into()
}

/// A round icon at the start of a conversation.
pub(super) fn emblem<'a, Message: 'a>(mark: super::Glyph<'a>) -> View<'a, Message> {
    const SIZE: f32 = 68.0;

    container(mark.size(36.0))
        .center(SIZE)
        .style(theme::container::emblem)
        .into()
}

/// The line with the date between the messages of two days.
pub fn day<'a, Message: 'a>(date: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    dated(divider::page, date, Tone::Muted, None)
}

/// A `line` with the date in its middle, and with a `tag` over its right end.
/// The tag doesn't change the layout.
fn dated<'a, Message: 'a>(
    line: fn() -> Element<'a, Message>,
    date: impl Into<Cow<'a, str>>,
    tone: Tone,
    tag: Option<View<'a, Message>>,
) -> Element<'a, Message> {
    let date: Cow<'a, str> = date.into();
    let date = text::caption(date)
        .weight(text::weight(Weight::Semibold))
        .style(tone);
    // The space above and below is room for a tag that is higher than the date.
    let line = container(divider::labeled(line, date))
        .padding(padding::vertical(4))
        .width(Fill);
    let tag = tag.map(|tag| layout::right(tag).center_y(Fill).into());
    container(layout::stack![line].extend(tag).width(Fill))
        .padding(padding::horizontal(theme::GUTTER_INSET).top(16))
        .width(Fill)
        .into()
}

/// The name of a topic above its messages, in a chat that mixes several topics.
/// Pressing it publishes `on_open`, to open the thread. `on_write` is for the
/// "Reply in Thread" button that shows on hover, and is `None` where the user
/// can't write.
pub fn topic<'a, Message: Clone + 'static>(
    name: impl Into<Cow<'a, str>>,
    on_open: Message,
    on_write: Option<Message>,
) -> Element<'a, Message> {
    let name: Cow<'a, str> = name.into();
    let chip = button::chip(
        row![
            glyph(icon::message_square()).size(14.0).tone(Tone::Muted),
            text::role(name, theme::TEXT_LABEL, Weight::Semibold, Tone::Title),
            glyph(icon::chevron_right()).size(14.0).tone(Tone::Muted),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .style(theme::button::topic)
    .on_press(on_open);
    let chip = tooltip::tooltip(chip, tooltip::Side::Top, "Open Thread");
    let line = row![chip, container(divider::page()).width(Fill)]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill);
    let line = container(line)
        .padding(padding::horizontal(theme::GUTTER_INSET))
        .width(Fill);
    let line: Element<'a, Message> = match on_write {
        Some(on_write) => {
            let write = toolbar().action(icon::reply(), "Reply in Thread", on_write);
            message::with_actions(line.into(), write, false)
        }
        None => line.into(),
    };
    // The gap is outside the hover area, so the button doesn't show there.
    container(line).padding(padding::top(18)).width(Fill).into()
}

/// Placeholders for messages that are still loading.
pub fn loading<'a, Message: 'a>() -> Element<'a, Message> {
    const LINES: [&[f32]; 7] = [
        &[340.0, 220.0],
        &[180.0],
        &[420.0, 380.0, 120.0],
        &[260.0],
        &[300.0, 160.0],
        &[400.0, 240.0],
        &[140.0],
    ];
    let rows = LINES.iter().enumerate().map(|(index, lines)| {
        let block = |width: f32, height: f32| {
            View::<'a, Message>::from(
                container(skeleton().width(Fill).height(height).radius(height / 2.0))
                    .width(Fill.max(width)),
            )
        };
        let name = block([96.0, 132.0, 80.0][index % 3], 14.0);
        let text = lines.iter().map(|&width| block(width, 14.0));
        row![
            skeleton()
                .width(theme::AVATAR)
                .height(theme::AVATAR)
                .radius(theme::AVATAR / 2.0),
            column(std::iter::once(name).chain(text))
                .spacing(theme::MARGIN)
                .width(Fill)
        ]
        .spacing(theme::GUTTER_INSET)
        .align_y(Top)
        .width(Fill)
    });
    layout::bottom(column(rows).spacing(24).width(Fill))
        .padding(theme::GUTTER_INSET)
        .width(Fill)
        .clip(true)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_topic_opens_its_thread_and_has_a_button_to_write_there() {
        use crate::testing;

        let line = topic("lunch", "open", Some("write"));
        let window = container(line).padding(padding::top(60)).width(Fill);
        let mut ui = testing::view(window.into(), (600.0, 200.0));
        assert!(ui.find(testing::symbol("reply")).is_err());
        ui.click("lunch").unwrap();
        testing::hover(&mut ui, 300.0, 92.0);
        testing::wait(&mut ui);
        ui.click(testing::symbol("reply")).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open", "write"]);
    }

    const LATEST: End = End {
        is_followed: true,
        has_button: false,
        has_composer: false,
    };

    /// Ten fully readable 30px lines, the strip and a single-line composer.
    const WINDOW: (f32, f32) = (600.0, 300.0 + typing::HEIGHT + 36.0);

    fn composing(
        count: u64,
        opening: Opening,
        active: bool,
        button: bool,
    ) -> Element<'static, Option<Viewport>> {
        let rows = (0..count).map(|key| {
            let line = container(text::body(format!("line {key}"))).height(30);
            item(key, Element::from(line))
        });
        let end = End {
            is_followed: true,
            has_button: button,
            has_composer: true,
        };
        let list = list("list", rows, opening, end, Some, |_| None, None);
        let note = active.then(|| typing::typing("Ada", "is typing"));
        with_composer(list, note, container(text::body("composer")).height(36))
    }

    #[test]
    fn typing_never_moves_a_short_or_scrolled_conversation() {
        for count in [3, 60] {
            let mut frames = crate::testing::Frames::new(WINDOW);
            let last = format!("line {}", count - 1);
            let mut show = |active, scroll, words: &str| {
                frames.show(composing(count, Opening::End, active, false), scroll, words)
            };
            for active in [false, true, false] {
                assert_eq!(show(active, 0.0, &last), Some(270.0));
                assert_eq!(show(active, 0.0, "composer"), Some(300.0 + typing::HEIGHT));
            }
            if count > 10 {
                show(false, 5.0, "line 52");
                for active in [false, true, false] {
                    assert_eq!(show(active, 0.0, "line 52"), Some(210.0));
                }
            }
        }
    }

    #[test]
    fn scrolling_rows_reach_the_strip_before_they_count_as_read() {
        use crate::testing;

        for active in [false, true] {
            let view = composing(100, Opening::Row(50), active, false);
            let mut ui = testing::view(view, WINDOW);
            testing::wait(&mut ui);
            // A row beginning at y=306 is drawn in the 22px strip, below
            // the 300px of fully readable space.
            assert!(ui.find("line 57").unwrap().visible_bounds().is_some());
            testing::hover(&mut ui, 300.0, 310.0);
            testing::scroll(&mut ui, -1.0);
            testing::wait(&mut ui);
            let mut reports = ui.into_messages().flatten();
            let before = reports.next().unwrap();
            assert_eq!(before.rows, (50..=56).collect::<Vec<_>>());
            assert!(!before.is_at_end);
            let after = reports.last().expect("the wheel scrolls through the strip");
            assert!(after.rows.contains(&57));
        }
    }

    #[test]
    fn jump_to_present_stays_above_the_typing_strip() {
        use crate::testing;

        let view = composing(100, Opening::Row(50), true, true);
        let mut ui = testing::view(view, WINDOW);
        testing::wait(&mut ui);
        let button = ui.find("Jump to Present").unwrap().bounds();
        assert!(button.y + button.height <= 300.0);
        ui.click("Jump to Present").unwrap();
        // The initial distance report is followed by the click.
        assert_eq!(ui.into_messages().filter(Option::is_none).count(), 2);
    }

    #[test]
    fn later_messages_move_nothing_where_the_end_is_not_followed() {
        let end = |is_followed| End {
            is_followed,
            has_button: false,
            has_composer: false,
        };
        let place = |is_followed: bool| {
            let mut frames = crate::testing::Frames::new((400.0, 300.0));
            let mut line = |count: u64| {
                let items = (0..count).map(|key| {
                    let line = container(text::body(format!("line {key}"))).height(30);
                    item(key, Element::from(line))
                });
                let list = list(
                    "list",
                    items,
                    Opening::End,
                    end(is_followed),
                    |_| (),
                    |_| (),
                    (),
                );
                frames.show(list, 0.0, "line 29")
            };
            (line(30), line(60))
        };
        let (before, after) = place(false);
        assert_eq!(before, after);
        let (before, after) = place(true);
        assert_ne!(before, after);
    }

    #[test]
    fn a_list_opens_at_a_row_with_some_of_what_is_before_it() {
        let mut frames = crate::testing::Frames::new((400.0, 300.0));
        let mut place = |first: u64, words: &str| {
            let items = (first..100).map(|key| {
                let line = container(text::body(format!("line {key}"))).height(30);
                item(key, Element::from(line))
            });
            let end = End {
                is_followed: false,
                has_button: false,
                has_composer: false,
            };
            let list = list("list", items, Opening::Row(50), end, |_| (), |_| (), ());
            frames.show(list, 0.0, words).unwrap()
        };
        let before = place(40, "line 50");
        assert!((60.0..130.0).contains(&before), "{before}");
        assert_eq!(place(10, "line 50"), before, "earlier ones move nothing");
    }

    #[test]
    fn other_messages_open_at_their_row_even_if_some_were_there_before() {
        let mut frames = crate::testing::Frames::new((400.0, 300.0));
        let mut show = |rows: std::ops::Range<u64>, opening, words: &str| {
            let rows = rows.map(|key| {
                let line = container(text::body(format!("line {key}"))).height(30);
                item(key, Element::from(line))
            });
            let list = list("list", rows, opening, LATEST, |_| (), |_| (), ());
            frames.show(list, 0.0, words).map(f32::round)
        };
        assert!(show(60..160, Opening::End, "line 159").is_some());
        let place = show(20..90, Opening::Row(50), "line 50");
        assert_eq!(place, Some(jump::MARGIN));
        // Nor do they move once all later messages are loaded.
        assert_eq!(show(20..160, Opening::End, "line 50"), place);
    }

    #[test]
    fn a_list_does_not_move_when_a_notice_shows_over_it() {
        let mut frames = crate::testing::Frames::new((400.0, 300.0));
        let mut show = |over: u8, scroll| {
            let list = list(
                "list",
                lines(60),
                Opening::End,
                LATEST,
                |_| None,
                Some,
                None,
            );
            let bar = match over {
                1 => Some(failed("Lost", None)),
                2 => Some(unread("New", None, None)),
                _ => None,
            };
            frames
                .show(overlay(list, bar), scroll, "line 48")
                .map(f32::round)
        };
        show(0, 5.0);
        let before = show(0, 0.0);
        assert!(before.is_some_and(|it| it > 0.0), "{before:?}");
        assert_eq!([1, 0, 2, 0].map(|over| show(over, 0.0)), [before; 4]);
    }

    /// Lines of 30 pixels.
    fn lines<'a>(count: u64) -> impl Iterator<Item = Item<'a, Option<bool>>> {
        (0..count).map(|key| {
            let line = container(text::body(format!("line {key}"))).height(30);
            item(key, Element::from(line))
        })
    }

    #[test]
    fn older_messages_have_a_button_to_the_latest() {
        for width in [240.0, 700.0] {
            let end = End {
                is_followed: false,
                has_button: true,
                has_composer: false,
            };
            let list = list("list", lines(60), Opening::End, end, |_| None, Some, None);
            let mut ui = crate::testing::view(list, (width, 300.0));
            crate::testing::wait(&mut ui);
            let button = ui.find("Jump to Present").unwrap().bounds();
            let words = ui.find("You're Viewing Older Messages").unwrap().bounds();
            assert!(words.x >= 0.0 && words.x + words.width <= button.x);
            assert!(button.x + button.width <= width, "it fits in {width}");
            ui.click("Jump to Present").unwrap();
            assert!(ui.into_messages().any(|message| message.is_none()));
        }
    }

    #[test]
    fn messages_behind_the_bar_do_not_react_to_the_pointer() {
        let size = (700.0, 300.0);
        let view = || {
            let end = End {
                is_followed: false,
                has_button: true,
                has_composer: false,
            };
            let rows = (0..60).map(|key| {
                let row = button::row(text::body(format!("line {key}")))
                    .interaction(Interaction::Text)
                    .on_press(Some(true));
                item(key, Element::from(View::from(row)))
            });
            list("list", rows, Opening::End, end, |_| None, Some, None)
        };
        let mut ui = crate::testing::view(view(), size);
        crate::testing::wait(&mut ui);
        let center = |bounds: iced::Rectangle| (bounds.center_x(), bounds.center_y());
        let button = center(ui.find("Jump to Present").unwrap().bounds());
        let words = center(ui.find("You're Viewing Older Messages").unwrap().bounds());

        let pointer = |point| crate::testing::interaction(view(), size, point);
        assert_eq!(pointer(button), Interaction::Pointer);
        assert_eq!(pointer(words), Interaction::Idle);
        assert_eq!(pointer((20.0, words.1)), Interaction::Text);
    }

    #[test]
    fn the_end_is_far_when_it_is_more_than_a_view_away() {
        // The view is ten lines high, and the wheel scrolls by four lines.
        for (scrolled, expected) in [
            (0.0, vec![false]),
            (2.0, vec![false]),
            (3.0, vec![false, true]),
        ] {
            let on_scroll = |_| None;
            let list = list(
                "list",
                lines(60),
                Opening::End,
                LATEST,
                on_scroll,
                Some,
                None,
            );
            let mut ui = crate::testing::view(list, (400.0, 300.0));
            crate::testing::redraw(&mut ui);
            crate::testing::hover(&mut ui, 200.0, 150.0);
            crate::testing::scroll(&mut ui, scrolled);
            crate::testing::wait(&mut ui);
            let far: Vec<bool> = ui.into_messages().flatten().collect();
            assert_eq!(far, expected, "{scrolled} turns");
        }
    }

    #[test]
    fn new_messages_can_be_gone_to_and_marked_as_read() {
        let messages = || Element::from(container(text::body("Now")).width(Fill).height(Fill));
        let bar = || overlay(messages(), Some(unread("3 new messages", "jump", "read")));
        let mut ui = simulator(bar());
        ui.click("3 new messages").unwrap();
        ui.click("Mark as Read").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["jump", "read"]);

        // The whole bar can be pressed, also where it has no text.
        let mut ui = crate::testing::view(bar(), (600.0, 300.0));
        crate::testing::click(&mut ui, 380.0, 3.0);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["jump"]);
        for x in [40.0, 380.0, 540.0] {
            let pointer = crate::testing::interaction(bar(), (600.0, 300.0), (x, 16.0));
            assert_eq!(pointer, iced::mouse::Interaction::Pointer);
        }
    }

    #[test]
    fn only_the_button_that_marks_as_read_is_highlighted_under_the_pointer() {
        let size = (600.0, 60.0);
        let picture = |pointer: Option<(f32, f32)>| {
            let messages = layout::space().width(Fill).height(Fill).boxed();
            let bar = overlay(messages, Some(unread("3 new messages", (), ())));
            crate::testing::picture(bar, size, pointer, &crate::testing::theme(), 1.0).pixels
        };
        let plain = picture(None);
        assert!(picture(Some((300.0, 16.0))) == plain);
        let hovered = picture(Some((540.0, 16.0)));
        let changed = |x: usize, y: usize| {
            let at = (y * 600 + x) * 4;
            hovered[at..at + 4] != plain[at..at + 4]
        };
        assert!(changed(540, 6) && !changed(540, 1) && !changed(300, 16));
    }

    #[test]
    fn a_list_tells_which_rows_are_in_view() {
        let viewports = |count: u64| {
            let items = (0..count).map(|key| {
                let line = container(text::body(format!("line {key}"))).height(30);
                item(key, Element::from(line))
            });
            let list = list("list", items, Opening::End, LATEST, Some, |_| None, None);
            let mut ui = crate::testing::view(list, (400.0, 300.0));
            crate::testing::redraw(&mut ui);
            ui.into_messages().flatten().last().unwrap()
        };
        let long = viewports(100);
        assert!(long.is_at_end && long.rows.contains(&99) && !long.rows.contains(&50));
        // If everything fits, the first rows count too.
        let rows = vec![0, 1, 2];
        let is_at_end = true;
        assert_eq!(viewports(3), Viewport { is_at_end, rows });
    }

    #[test]
    fn a_long_list_opens_at_its_end() {
        let items = (0..100).map(|key| {
            item(
                key,
                Element::from(container(text::body(format!("line {key}")))),
            )
        });
        let mut ui = simulator(list(
            "list",
            items,
            Opening::End,
            LATEST,
            |_| (),
            |_| (),
            (),
        ));
        ui.draw(&crate::testing::theme());
        let last = ui.find("line 99").unwrap();
        assert!(last.visible_bounds().is_some());
        let first = ui.find("line 0").unwrap();
        assert!(first.visible_bounds().is_none());
    }

    /// The position of line 50 after each change to the height of line 10, with
    /// the list scrolled up by `lines` from its end.
    fn places(lines: f32, heights: &[f32]) -> Vec<f32> {
        let mut frames = crate::testing::Frames::new((400.0, 300.0));
        let mut places = Vec::new();
        for (step, &height) in heights.iter().enumerate() {
            let items = (0..60_u64).map(|key| {
                let height = if key == 10 { height } else { 30.0 };
                let line = container(text::body(format!("line {key}"))).height(height);
                item(key, Element::from(line))
            });
            let list = list("list", items, Opening::End, LATEST, |_| (), |_| (), ());
            let lines = if step == 0 { lines } else { 0.0 };
            places.push(frames.show(list, lines, "line 50").unwrap());
        }
        places
    }

    #[test]
    fn a_picture_that_gets_its_size_moves_nothing_that_is_being_read() {
        for lines in [0.0, 6.0] {
            // The list reaches the position it was scrolled to by the second
            // frame.
            let places = places(lines, &[30.0, 30.0, 330.0, 60.0]);
            assert_eq!(places[1], lines * 30.0);
            assert_eq!(places[2], places[1], "{lines} lines from the end");
            assert_eq!(places[3], places[1], "{lines} lines from the end");
        }
    }
}
