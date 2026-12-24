//! How a list has to scroll for a row of it to be seen.

use std::any::Any;

use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Rectangle, Size, Task, Vector};
use icedcn::widget::scroller::Target;

/// How much of what is before a row is in view with it.
pub(super) const MARGIN: f32 = 96.0;

/// The name of the row with this key.
pub(super) fn row(key: u64) -> Id {
    Id::from(format!("row {key}"))
}

/// Find where the list with this name has to go for its row with this key to
/// be seen, if it is not in view. As much as `covered` of the list is behind
/// something at its top.
pub(super) fn way(list: Id, key: u64, covered: f32) -> Task<Target> {
    operate(Way::new(list, key, covered))
}

/// The part of a list that is in view.
#[derive(Debug, Clone, Copy)]
struct View {
    /// Where the list is in the window.
    start: f32,
    top: f32,
    height: f32,
    /// How high all of its rows are.
    whole: f32,
}

struct Way {
    list: Id,
    key: u64,
    row: Id,
    covered: f32,
    is_inside: bool,
    view: Option<View>,
    target: Option<Target>,
}

impl Way {
    fn new(list: Id, key: u64, covered: f32) -> Self {
        Self {
            list,
            key,
            row: row(key),
            covered,
            is_inside: false,
            view: None,
            target: None,
        }
    }
}

impl Operation<Target> for Way {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Target>)) {
        operate(self);
    }

    fn custom(&mut self, id: Option<&Id>, _bounds: Rectangle, _state: &mut dyn Any) {
        self.is_inside |= id == Some(&self.list);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        // What scrolls within a row comes later.
        if self.is_inside && self.view.is_none() {
            self.view = Some(View {
                start: bounds.y,
                top: translation.y,
                height: bounds.height,
                whole: content.height,
            });
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        let Some(view) = self.view.filter(|_| id == Some(&self.row)) else {
            return;
        };
        let top = bounds.y - view.start;
        // Nothing is before the first row that could be in front of it.
        let covered = self.covered.min(top);
        let is_seen = top >= view.top + covered && top + bounds.height <= view.top + view.height;
        self.target = (!is_seen).then_some(if view.whole - top <= view.height {
            // There is nothing to fill the view with below the end.
            Target::End
        } else {
            Target::Item(self.key)
        });
    }

    fn finish(&self) -> Outcome<Target> {
        self.target.map_or(Outcome::None, Outcome::Some)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{End, Item, Opening, item, list};
    use super::*;
    use crate::component::{container, text};
    use crate::testing;
    use crate::{Element, Widget};
    use iced::advanced::widget::operation;

    #[test]
    fn a_list_only_scrolls_to_a_row_that_is_not_in_view() {
        let rows = (0..100).map(|key| -> Item<'_, ()> {
            let line = container(text::body(format!("line {key}"))).height(30);
            item(key, Element::from(line))
        });
        let end = End {
            is_followed: true,
            has_button: false,
        };
        let list = list("list", rows, Opening::Row(50), end, |_| (), |_| (), ());
        // It shows from 1404 to 1704.
        let mut ui = testing::view(list.boxed(), (400.0, 300.0));
        testing::redraw(&mut ui);
        let mut way = |key, covered| {
            let mut way = Way::new("list".into(), key, covered);
            ui.operate(&mut operation::black_box(&mut way));
            way.target
        };
        assert_eq!(way(50, 0.0), None);
        assert_eq!(way(47, 0.0), None);
        assert_eq!(way(47, 32.0), Some(Target::Item(47)), "behind the bar");
        assert_eq!(way(46, 0.0), Some(Target::Item(46)), "cut off");
        assert_eq!(way(55, 0.0), None);
        assert_eq!(way(56, 0.0), Some(Target::Item(56)));
        assert_eq!(way(0, 32.0), Some(Target::Item(0)));
        assert_eq!(way(95, 0.0), Some(Target::End));
        assert_eq!(way(200, 0.0), None);
    }
}
