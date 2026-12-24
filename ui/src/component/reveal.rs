//! Scrolls a list just far enough to show one of its rows.

use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::widget::operation::Animation;
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Size, Vector};

use crate::runtime::Task;

/// Scroll the list with this id to show the area that starts at `top` and is
/// `height` high.
pub(super) fn span<Message: Send + 'static>(list: Id, top: f32, height: f32) -> Task<Message> {
    operate(Span { list, top, height })
}

/// Scroll the list with this id to show the container with the id `row`.
pub(super) fn row<Message: Send + 'static>(list: Id, row: Id) -> Task<Message> {
    operate(Row {
        list,
        row,
        start: None,
        found: None,
    })
}

struct Span {
    list: Id,
    top: f32,
    height: f32,
}

impl<T> Operation<T> for Span {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&self.list) {
            return;
        }
        let last = self.top + self.height - bounds.height;
        let y = translation.y.min(self.top).max(last);
        if y != translation.y {
            let offset = AbsoluteOffset {
                x: None,
                y: Some(y),
            };
            state.scroll_to(offset, Animation::Instant, bounds, content);
        }
    }
}

/// Finds the position of a row in its list. The list is scrolled in a second
/// step, which needs that position.
struct Row {
    list: Id,
    row: Id,
    start: Option<f32>,
    found: Option<(f32, f32)>,
}

impl<T: 'static> Operation<T> for Row {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Size,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.list) {
            self.start = Some(bounds.y);
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        if id == Some(&self.row)
            && let Some(start) = self.start
        {
            self.found = Some((bounds.y - start, bounds.height));
        }
    }

    fn finish(&self) -> Outcome<T> {
        match self.found {
            Some((top, height)) => Outcome::Chain(Box::new(Span {
                list: self.list.clone(),
                top,
                height,
            })),
            None => Outcome::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{container, lines, text};
    use crate::testing;

    /// Reads how far the list with this id is scrolled.
    struct Offset(f32);

    impl Operation for Offset {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            _id: Option<&Id>,
            _bounds: Rectangle,
            _content: Size,
            translation: Vector,
            _state: &mut dyn Scrollable,
        ) {
            self.0 = translation.y;
        }
    }

    #[test]
    fn a_row_scrolls_into_view_by_the_shortest_distance() {
        let row = |index: usize| {
            let words = text::body(format!("row {index}"));
            container(words).height(50).into()
        };
        let list = lines(100, 50.0, row, 0.0, |_| ()).id("rows");
        let mut ui = testing::view(list.into(), (300.0, 500.0));
        let mut show = |row: usize| {
            let mut reveal = Span {
                list: Id::new("rows"),
                top: row as f32 * 50.0,
                height: 50.0,
            };
            ui.operate(&mut reveal);
            testing::redraw(&mut ui);
            let mut offset = Offset(0.0);
            ui.operate(&mut offset);
            offset.0
        };
        for (row, offset) in [(9, 0.0), (10, 50.0), (5, 50.0), (0, 0.0), (99, 4500.0)] {
            assert_eq!(show(row), offset, "{row}");
        }
    }
}
