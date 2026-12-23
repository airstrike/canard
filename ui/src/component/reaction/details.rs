//! What the dialog with all reactions to a message holds.

use icedcn::Weight;

use crate::component::emoji::{Size, Symbol};
use crate::component::{Tone, View, button, column, container, divider, row, scroll_area, text};
use crate::{Center, Element, Fill, Shrink, icon, padding, theme};

/// The height of the lists, where the window has room for it.
const HEIGHT: f32 = 420.0;
/// The width of the list of emoji.
const EMOJI: f32 = 76.0;

/// An emoji that people reacted with, to see who they are.
pub struct Tab<'a, Message> {
    pub symbol: Symbol<'a>,
    pub count: usize,
    pub is_open: bool,
    pub on_press: Message,
}

/// Lay out the emoji beside the `people` who chose the open one.
pub fn details<'a, Message: Clone + 'static>(
    tabs: Vec<Tab<'a, Message>>,
    people: Vec<Element<'a, Message>>,
    on_close: Message,
) -> Element<'a, Message> {
    let tabs = tabs.into_iter().map(|tab| {
        let tone = if tab.is_open {
            Tone::Title
        } else {
            Tone::Muted
        };
        let symbol = container(tab.symbol.view(Size::Choice)).width(Shrink.max(EMOJI / 2.0));
        let count = text::role(
            tab.count.to_string(),
            theme::TEXT_BASE,
            Weight::Semibold,
            tone,
        );
        let content = row![symbol.clip(true), count].spacing(8).align_y(Center);
        let tab = button::row(content)
            .height(32)
            .padding(padding::horizontal(8))
            .style(theme::button::section(tab.is_open))
            .on_press(tab.on_press);
        View::from(tab)
    });
    let tabs = column(tabs).spacing(4).width(Fill);
    let tabs = scroll_area(tabs).width(EMOJI).height(Fill);
    let people = column(people).width(Fill);
    let people = scroll_area(people).width(Fill).height(Fill);
    let lists = row![tabs, divider::panel_side(), people]
        .spacing(theme::MARGIN)
        .width(Fill)
        .height(Fill);
    let close = button::icon(icon::x()).on_press(on_close);
    let header = row![container(text::title("Reactions")).width(Fill), close]
        .align_y(Center)
        .width(Fill);
    column![
        container(header)
            .padding(padding::left(24).right(16))
            .width(Fill)
            .center_y(64),
        divider::panel(),
        container(lists)
            .padding(padding::all(16).left(24))
            .width(Fill)
            .height(HEIGHT),
    ]
    .width(Fill)
    .into()
}

/// Someone who reacted.
pub fn person<'a, Message: 'a>(
    portrait: Element<'a, Message>,
    name: &'a str,
) -> Element<'a, Message> {
    let name = text::line(text::role(
        name,
        theme::TEXT_BASE,
        Weight::Medium,
        Tone::Title,
    ));
    container(row![portrait, name].spacing(12).align_y(Center).width(Fill))
        .padding(padding::horizontal(2.0 * theme::MARGIN))
        .width(Fill)
        .center_y(46)
        .into()
}
