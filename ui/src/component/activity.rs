//! Organization-wide conversations and messages.

use iced::widget::Text;
use icedcn::Weight;

use super::{
    Tone, View, button, column, container, divider, glyph, row, scroll_area, text, unread,
};
use crate::{Center, Element, Fill, Shrink, Theme, icon, layout, padding, theme};

/// Where to read and reply to an entry in Recent or Feed.
pub enum Source<'a> {
    Topic { channel: &'a str, topic: &'a str },
    Direct(String),
}

/// The title and search field above an organization's activity.
pub fn header<'a, Message: 'a>(
    mark: Text<'a, Theme>,
    title: &'static str,
    field: Element<'a, Message>,
) -> Element<'a, Message> {
    let title = row![
        glyph(mark).tone(Tone::Muted),
        text::line(text::heading(title)),
    ]
    .spacing(theme::MARGIN)
    .align_y(Center)
    .width(Fill);
    let title = container(title)
        .padding(padding::left(theme::MARGIN))
        .width(Fill);
    super::header::page(
        row![title, field]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill),
    )
}

/// The number of conversations that match, and the filters that narrow the list.
pub fn filters<'a, Message: Clone + 'a>(
    count: usize,
    unread: (bool, Message),
    direct: (bool, Message),
) -> Element<'a, Message> {
    let toggle = |label: &'static str, (active, change)| {
        let tone = if active { Tone::Title } else { Tone::Muted };
        let label = text::label(label).style(tone);
        let check = active.then(|| glyph(icon::check()).size(14.0).tone(tone).into());
        let content = row(check.into_iter().chain([View::from(label)]))
            .spacing(4)
            .align_y(Center);
        button::chip(content)
            .style(theme::button::section(active))
            .on_press(change)
    };
    let noun = if count == 1 {
        "conversation"
    } else {
        "conversations"
    };
    let count = text::line(text::label(format!("{count} {noun}")));
    let bar = row![
        count,
        toggle("Unread", unread),
        toggle("Include DMs", direct)
    ]
    .spacing(theme::MARGIN)
    .align_y(Center)
    .width(Fill);
    container(bar)
        .padding(padding::horizontal(theme::GUTTER_INSET).vertical(theme::MARGIN))
        .width(Fill)
        .into()
}

/// The scrolling part of Recent, below its fixed filters.
pub fn list<'a, Message: 'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = column(rows)
        .width(Fill)
        .padding(padding::horizontal(theme::MARGIN).bottom(theme::GUTTER_INSET));
    scroll_area(rows).width(Fill).height(Fill).into()
}

/// Give each part of a feed entry the full width of the conversation.
pub fn stack<'a, Message: 'a>(
    parts: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    column(parts).width(Fill).into()
}

/// Ask for another page of the shared history.
pub fn more<'a, Message: Clone + 'a>(open: Message) -> Element<'a, Message> {
    layout::center_x(button::small("Load older messages").on_press(open))
        .padding(12)
        .into()
}

/// Show the empty state without hiding the filters above it.
pub fn empty<'a, Message: 'a>(title: &'static str) -> Element<'a, Message> {
    layout::center_x(text::small(title))
        .padding(padding::top(36).horizontal(theme::GUTTER_INSET))
        .into()
}

/// A conversation and its latest message. The whole row opens it.
pub fn recent<'a, Message: Clone + 'a>(
    source: Source<'a>,
    summary: String,
    time: String,
    unread: usize,
    people: Vec<Element<'a, Message>>,
    open: Message,
) -> Element<'a, Message> {
    let tone = if unread == 0 { Tone::Body } else { Tone::Title };
    let title = container(source.title(theme::TEXT_BODY, tone)).width(Fill);
    let time = (!time.is_empty()).then(|| View::from(text::caption(time)));
    let head = [View::from(title)]
        .into_iter()
        .chain(unread::badge(unread))
        .chain(time);
    let head = row(head).spacing(10).align_y(Center).width(Fill);
    let summary = text::mixed(
        summary.into(),
        theme::TEXT_BASE,
        Weight::Normal,
        Tone::Muted,
    );
    let avatars = people.into_iter().map(View::from);
    let details = row([summary].into_iter().chain(avatars))
        .spacing(4)
        .align_y(Center)
        .width(Fill);
    let details = container(details).width(Fill).padding(padding::left(24));
    let content = column![head, details].spacing(4).width(Fill);
    let entry = button::block(content, Shrink)
        .padding(padding::horizontal(theme::MARGIN).vertical(10))
        .style(theme::button::quiet)
        .on_press(open);
    let line = container(divider::page())
        .padding(padding::horizontal(theme::MARGIN))
        .width(Fill);
    column![entry, line].width(Fill).into()
}

impl<'a> Source<'a> {
    /// Give a long channel and topic room to truncate independently.
    fn title<Message: 'a>(self, size: f32, tone: Tone) -> View<'a, Message> {
        let (mark, name, topic) = match self {
            Self::Topic { channel, topic } => (
                icon::hash(),
                channel.into(),
                (!topic.is_empty()).then_some(topic),
            ),
            Self::Direct(name) => (icon::message_circle(), name.into(), None),
        };
        let mark = glyph(mark).size(16.0).tone(Tone::Muted);
        let label = match topic {
            Some(topic) => {
                let channel = text::phrase(name, theme::TEXT_BASE, Weight::Medium, Tone::Muted);
                let arrow = glyph(icon::chevron_right()).size(14.0).tone(Tone::Faint);
                let topic = text::phrase(topic.into(), size, Weight::Semibold, tone);
                row![channel, arrow, topic]
                    .spacing(5)
                    .align_y(Center)
                    .width(text::own())
                    .into()
            }
            None => text::phrase(name, size, Weight::Semibold, tone),
        };
        row![mark, label]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(text::own())
            .into()
    }
}

/// Open the conversation above a run of messages in Feed.
pub fn origin<'a, Message: Clone + 'a>(source: Source<'a>, open: Message) -> Element<'a, Message> {
    let path = source.title(theme::TEXT_BASE, Tone::Title);
    // Measure the source first so a long title can use more than half the row.
    let link = button::chip(path).width(Shrink).on_press(open);
    let line = row![link, container(divider::page()).width(Fill)]
        .align_y(Center)
        .spacing(theme::MARGIN)
        .width(Fill);
    container(line)
        .padding(
            padding::left(theme::MARGIN)
                .right(theme::GUTTER_INSET)
                .top(12)
                .bottom(4),
        )
        .width(Fill)
        .into()
}

/// Jump to the original message. Leave the inset below the last post
/// outside the click target and inside the scroller.
pub fn jump<'a, Message: Clone + 'a>(
    post: Element<'a, Message>,
    open: Message,
    is_last: bool,
) -> Element<'a, Message> {
    let button = button::bare(post)
        .width(Fill)
        .style(theme::button::quiet)
        .on_press(open);
    let inset = if is_last { theme::GUTTER_INSET } else { 0.0 };
    container(button)
        .width(Fill)
        .padding(padding::bottom(inset))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{avatar, message, search, window};
    use crate::font::typography::{Field, Settings};
    use crate::testing;

    #[test]
    fn a_narrow_list_keeps_both_filters_and_the_latest_message_clickable() {
        let mut settings = Settings::default();
        settings.set(Field::InterfaceSize, 18.0);
        let panel = settings.with(|| {
            let field = search::field("Filter conversations", "", |_| "filter", "filter");
            let title = header(icon::history(), "Recent", field.into());
            let controls = filters(1, (true, "unread"), (true, "direct"));
            let people = (1..=3).map(|id| avatar(id, "Mina").size(22.0).into());
            let topic = Source::Topic {
                channel: "travel",
                topic: "By the river",
            };
            let entry = recent(
                topic,
                "Mina: Shall we get the canoe?".into(),
                "10:15".into(),
                4,
                people.collect(),
                "open",
            );
            let rows = window::with_header(controls, list(vec![entry, more("more")]));
            window::with_header(title, rows)
        });
        let mut ui = testing::view(panel, (383.0, 330.0));
        let title = ui.find("Recent").unwrap().visible_bounds().unwrap();
        let filter = ui.find("Unread").unwrap().visible_bounds().unwrap();
        assert!(title.y + title.height < filter.y);
        let source = ui.find("travel").unwrap().bounds();
        let topic = ui.find("By the river").unwrap().bounds();
        let count = ui.find("4").unwrap().bounds();
        let time = ui.find("10:15").unwrap().bounds();
        assert!(source.x + source.width <= topic.x);
        assert!(topic.x + topic.width <= count.x);
        assert!(count.x + count.width <= time.x);
        assert!(time.x + time.width <= 383.0);
        for label in [
            "Unread",
            "Include DMs",
            "By the river",
            "Mina: Shall we get the canoe?",
            "Load older messages",
        ] {
            ui.click(label).unwrap();
        }
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["unread", "direct", "open", "open", "more"]
        );
    }

    #[test]
    fn feed_opens_both_the_source_and_the_individual_message() {
        let source = origin(Source::Direct("Jules".into()), "conversation");
        let content = message::post(message::body("Found the paddle!").into())
            .author(message::compact("Mina"))
            .time("11:42", true);
        let entry = jump(content.into(), "message", true);
        let mut ui = testing::view(stack([source, entry]), (500.0, 200.0));
        ui.click("Jules").unwrap();
        ui.click("Found the paddle!").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["conversation", "message"]
        );
    }

    #[test]
    fn a_feed_source_uses_the_space_before_the_rule() {
        let name = "Planning the expedition along the northern shore";
        let source = origin(Source::Direct(name.into()), ());
        let mut ui = testing::view(source, (440.0, 80.0));
        let bounds = ui.find(name).unwrap().visible_bounds().unwrap();
        assert!(bounds.width > 220.0, "{bounds:?}");
    }
}
