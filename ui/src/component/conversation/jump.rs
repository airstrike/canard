//! Finds where a list has to scroll to show one of its rows.

use std::any::Any;

use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Rectangle, Size, Task, Vector};
use icedcn::widget::scroller::Target;

use crate::component::{distance, typing};

/// How many pixels of the earlier messages stay visible above a row that the
/// list scrolls to.
pub(super) const MARGIN: f32 = 96.0;

/// The id of the row with this key.
pub(super) fn row(key: u64) -> Id {
    Id::from(format!("row {key}"))
}

/// Find where the list with this id has to scroll to show the row with this
/// key. Yields nothing if the row is already visible. The top `covered` pixels
/// of the list are behind a bar.
pub(super) fn target(list: Id, key: u64, covered: f32) -> Task<Target> {
    operate(Finder::new(list, key, covered))
}

/// The visible part of a list.
#[derive(Debug, Clone, Copy)]
struct View {
    /// The top of the list in the window.
    start: f32,
    top: f32,
    height: f32,
    /// The height of all rows together.
    whole: f32,
}

struct Finder {
    list: Id,
    key: u64,
    row: Id,
    covered: f32,
    bottom: f32,
    is_inside: bool,
    view: Option<View>,
    target: Option<Target>,
}

impl Finder {
    fn new(list: Id, key: u64, covered: f32) -> Self {
        Self {
            list,
            key,
            row: row(key),
            covered,
            bottom: 0.0,
            is_inside: false,
            view: None,
            target: None,
        }
    }
}

impl Operation<Target> for Finder {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Target>)) {
        operate(self);
    }

    fn custom(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Any) {
        if id == Some(&self.list) {
            self.is_inside = true;
            if state.is::<distance::Strip>() {
                self.bottom = typing::HEIGHT;
            }
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        // Only the first scrollable is the list. Later ones are inside its
        // rows.
        if self.is_inside && self.view.is_none() {
            self.view = Some(View {
                start: bounds.y,
                top: translation.y,
                height: bounds.height - self.bottom,
                whole: content.height - self.bottom,
            });
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        let Some(view) = self.view.filter(|_| id == Some(&self.row)) else {
            return;
        };
        let top = bounds.y - view.start;
        // At the top of the list there is less above a row that the bar can
        // cover.
        let covered = self.covered.min(top);
        let is_seen = top >= view.top + covered && top + bounds.height <= view.top + view.height;
        self.target = (!is_seen).then_some(if view.whole - top <= view.height {
            // Less than a full view is left from the row on, so the list can
            // only scroll to its end.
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
        for (has_composer, height) in [(false, 300.0), (true, 300.0 + typing::HEIGHT)] {
            let rows = (0..100).map(|key| -> Item<'_, ()> {
                let line = container(text::body(format!("line {key}"))).height(30);
                item(key, Element::from(line))
            });
            let end = End {
                is_followed: true,
                has_button: false,
                has_composer,
            };
            let list = list("list", rows, Opening::Row(50), end, |_| (), |_| (), ());
            // The visible part is from 1404 to 1704.
            let mut ui = testing::view(list.boxed(), (400.0, height));
            testing::redraw(&mut ui);
            let mut target = |key, covered| {
                let mut finder = Finder::new("list".into(), key, covered);
                ui.operate(&mut operation::black_box(&mut finder));
                finder.target
            };
            assert_eq!(target(50, 0.0), None);
            assert_eq!(target(47, 0.0), None);
            assert_eq!(target(47, 32.0), Some(Target::Item(47)), "behind the bar");
            assert_eq!(target(46, 0.0), Some(Target::Item(46)), "cut off");
            assert_eq!(target(55, 0.0), None);
            assert_eq!(target(56, 0.0), Some(Target::Item(56)));
            assert_eq!(target(0, 32.0), Some(Target::Item(0)));
            assert_eq!(target(95, 0.0), Some(Target::End));
            assert_eq!(target(200, 0.0), None);
        }
    }
}
