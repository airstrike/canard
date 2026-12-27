//! The emoji picker: a search field above a grid of emoji.

use std::rc::Rc;

use iced::widget::Id;
use iced::widget::operation::{self, Animation};
use iced::widget::scrollable::RelativeOffset;
use icedcn::Weight;

use super::grid::{self, Grid};
use super::{Size, Symbol};
use crate::component::{Tone, View, column, container, entry, row, scroll_area, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

/// The width of the panel that holds the picker.
pub(in crate::component) const WIDTH: f32 = grid::WIDTH + 2.0 * PADDING + 2.0;
/// The padding of that panel.
const PADDING: f32 = 10.0;
/// The height of the picker. It is lower in a window without room for it.
const HEIGHT: f32 = 408.0;

/// The id of the search field.
const FIELD: &str = "emoji";
/// The id of the list of emoji.
const LIST: &str = "emoji found";

/// An emoji in the picker, with its name.
#[derive(Debug, Clone)]
pub struct Choice<'a> {
    /// Identifies the emoji to the code that uses the picker.
    pub id: usize,
    pub name: &'a str,
    pub symbol: Symbol<'a>,
}

/// Emoji below a heading. The heading isn't shown if its title is empty.
#[derive(Debug, Clone)]
pub struct Section<'a> {
    pub title: &'a str,
    pub choices: Vec<Choice<'a>>,
}

/// A field to search in above a grid of emoji.
pub struct Picker<'a, Message> {
    sections: Rc<[Section<'a>]>,
    query: &'a str,
    hovered: Option<usize>,
    on_query: Rc<dyn Fn(String) -> Message + 'a>,
    on_hover: Rc<dyn Fn(Option<usize>) -> Message + 'a>,
    on_select: Rc<dyn Fn(usize) -> Message + 'a>,
}

/// A picker with the emoji of these `sections`, which are the results for the
/// `query`. `on_select` is published with the id of the emoji that is pressed.
/// Enter in the search field selects the first one. `on_hover` is published
/// with the index of the hovered emoji.
pub fn picker<'a, Message>(
    sections: Vec<Section<'a>>,
    query: &'a str,
    on_query: impl Fn(String) -> Message + 'a,
    on_select: impl Fn(usize) -> Message + 'a,
    on_hover: impl Fn(Option<usize>) -> Message + 'a,
) -> Picker<'a, Message> {
    Picker {
        sections: sections.into(),
        query,
        hovered: None,
        on_query: Rc::new(on_query),
        on_hover: Rc::new(on_hover),
        on_select: Rc::new(on_select),
    }
}

/// Focus the search field.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    operation::focus(Id::new(FIELD))
}

/// Scroll the list of emoji to its start.
pub fn scroll_to_start<Message: Send + 'static>() -> Task<Message> {
    operation::scrollable::snap_to(Id::new(LIST), RelativeOffset::START, Animation::Instant)
}

// Not derived, since that would require `Message: Clone`.
impl<Message> Clone for Picker<'_, Message> {
    fn clone(&self) -> Self {
        Self {
            sections: Rc::clone(&self.sections),
            query: self.query,
            hovered: self.hovered,
            on_query: Rc::clone(&self.on_query),
            on_hover: Rc::clone(&self.on_hover),
            on_select: Rc::clone(&self.on_select),
        }
    }
}

impl<'a, Message> Picker<'a, Message> {
    /// Set the index of the hovered emoji. Its name shows at the bottom.
    pub fn hovered(mut self, hovered: Option<usize>) -> Self {
        self.hovered = hovered;
        self
    }

    fn choice(&self, index: usize) -> Option<&Choice<'a>> {
        self.sections
            .iter()
            .flat_map(|section| &section.choices)
            .nth(index)
    }
}

impl<'a, Message: Clone + 'static> Picker<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let first = self.choice(0).map(|first| (self.on_select)(first.id));
        let on_query = Rc::clone(&self.on_query);
        let field = entry::field("Search emoji")
            .id(FIELD)
            .value(self.query)
            .on_input(move |query| on_query(query));
        let field = match first.clone() {
            Some(first) => field.on_submit(first),
            None => field,
        };
        let field = field
            .width(Fill)
            .text_size(theme::interface(theme::TEXT_BASE))
            .padding([7, 10]);
        let list: View<'a, Message> = if first.is_none() {
            layout::center(text::small("No emoji found")).into()
        } else {
            let grid = Grid {
                title_size: theme::interface(theme::TEXT_SMALL),
                title_weight: text::weight(Weight::Semibold).into(),
                sections: Rc::clone(&self.sections),
                hovered: self.hovered,
                on_hover: Rc::clone(&self.on_hover),
                on_select: Rc::clone(&self.on_select),
            };
            scroll_area(container(grid.boxed()))
                .id(LIST)
                .width(Fill)
                .height(Fill)
                .into()
        };
        let named = self.hovered.and_then(|index| self.choice(index)).cloned();
        let named = named.map(|choice| {
            let name = text::role(
                choice.name.to_owned(),
                theme::TEXT_LABEL,
                Weight::Medium,
                Tone::Body,
            );
            let symbol = choice.symbol.view(Size::Quick);
            let named = row![symbol, text::line(name)].spacing(theme::MARGIN);
            View::<'a, Message>::from(named.align_y(Center).width(Fill))
        });
        let foot = container(row(named).width(Fill))
            .padding(padding::horizontal(4))
            .center_y(24)
            .width(Fill);
        container(
            column![field, container(list).height(Fill).width(Fill), foot]
                .spacing(theme::MARGIN)
                .width(Fill)
                .height(Fill),
        )
        .width(Fill)
        .height(HEIGHT)
        .into()
    }
}

crate::component::element!(Picker);
