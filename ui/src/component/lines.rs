//! Long lists of rows with the same height. Only the visible rows are built.

use std::rc::Rc;

use iced::widget::Id;
use iced::widget::operation::{self, Animation};
use iced::widget::scrollable::RelativeOffset;

use super::{View, column, scroll_area};
use crate::runtime::Task;
use crate::{Element, Fill, Widget, layout};

/// How many extra rows are built above and below the visible ones, so that
/// there is something to show when the list scrolls.
const MORE: usize = 4;

/// A list that scrolls and fills the available space.
pub struct Lines<'a, Message> {
    count: usize,
    height: f32,
    row: Box<dyn Fn(usize) -> Element<'a, Message> + 'a>,
    scrolled: f32,
    on_scroll: Rc<dyn Fn(f32) -> Message + 'a>,
    top: f32,
    above: Option<Box<dyn Fn() -> Element<'a, Message> + 'a>>,
    id: Option<&'static str>,
}

/// Scroll the list with this id to its start.
pub fn to_top<Message: Send + 'static>(id: &'static str) -> Task<Message> {
    operation::scrollable::snap_to(Id::new(id), RelativeOffset::START, Animation::Instant)
}

/// A list of `count` rows that are `height` high. `row` builds the row at an
/// index. `on_scroll` is published with the scroll position in pixels, which
/// has to be passed back as `scrolled`.
pub fn lines<'a, Message>(
    count: usize,
    height: f32,
    row: impl Fn(usize) -> Element<'a, Message> + 'a,
    scrolled: f32,
    on_scroll: impl Fn(f32) -> Message + 'a,
) -> Lines<'a, Message> {
    Lines {
        count,
        height,
        row: Box::new(row),
        scrolled,
        on_scroll: Rc::new(on_scroll),
        top: 0.0,
        above: None,
        id: None,
    }
}

impl<'a, Message: Clone + 'static> Lines<'a, Message> {
    /// Set the id of the list, for [`to_top`].
    pub fn id(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }

    /// Put content with this height above the rows. It scrolls with them.
    pub fn above(mut self, height: f32, content: impl Fn() -> Element<'a, Message> + 'a) -> Self {
        self.top = height;
        self.above = Some(Box::new(content));
        self
    }

    fn element(self) -> Element<'a, Message> {
        layout::responsive(move |size| -> Element<'a, Message> {
            // The list can have become shorter since it was scrolled, so limit
            // the position.
            let whole = self.top + self.height * self.count as f32;
            let scrolled = self.scrolled.min(whole - size.height).max(0.0);
            let at = |y: f32| ((y - self.top) / self.height).max(0.0);
            let first = (at(scrolled).floor() as usize).saturating_sub(MORE);
            let last = at(scrolled + size.height).ceil() as usize + MORE;
            let last = last.min(self.count);
            let first = first.min(last);
            let space = |count: usize| {
                let space = layout::space().height(self.height * count as f32);
                View::from(space.boxed())
            };
            let above = self.above.as_ref().map(|above| {
                let above = super::container(above()).height(self.top).width(Fill);
                View::from(above)
            });
            let rows = (first..last).map(|index| View::from((self.row)(index)));
            let rows = above
                .into_iter()
                .chain([space(first)])
                .chain(rows)
                .chain([space(self.count - last)]);
            let on_scroll = Rc::clone(&self.on_scroll);
            let list = scroll_area(column(rows).width(Fill))
                .width(Fill)
                .height(Fill)
                .on_scroll(move |scroll| on_scroll(scroll.absolute_offset().y));
            let list = match self.id {
                Some(id) => list.id(id),
                None => list,
            };
            super::container(list).width(Fill).height(Fill).into()
        })
        .boxed()
    }
}

super::element!(Lines);

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::component::text;
    use crate::testing;

    #[test]
    fn only_rows_in_view_are_built() {
        let built = Cell::new(0);
        let list = |scrolled| {
            built.set(0);
            let row = |index: usize| {
                built.set(built.get() + 1);
                super::super::container(text::body(format!("row {index}")))
                    .height(50)
                    .into()
            };
            let list = lines(10_000, 50.0, row, scrolled, |_| ());
            let mut ui = testing::view(list.into(), (300.0, 500.0));
            let words = testing::words(&mut ui);
            (built.get(), words)
        };
        let (count, words) = list(0.0);
        assert!(words.contains(&"row 0".into()) && words.contains(&"row 9".into()));
        assert!(count < 100, "{count}");
        let (_, words) = list(5_000.0);
        assert!(words.contains(&"row 100".into()) && !words.contains(&"row 0".into()));
        // A position past the end, from when the list was longer, shows the
        // end.
        let (_, words) = list(9_000_000.0);
        assert!(words.contains(&"row 9999".into()));
    }
}
