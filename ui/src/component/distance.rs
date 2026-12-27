//! Reports whether a list is scrolled far from its end.

use std::ops::Range;
use std::slice;

use iced::advanced::widget::{Id, Meta, Operation, Tree, operation, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Event, Length, Rectangle, Size, Vector, mouse, window};

use super::{conversation::Viewport, typing};
use crate::{Element, Renderer, Theme};

/// Scrolling content that reports when its end gets far away or near.
pub(super) struct Distance<'a, Message> {
    content: Element<'a, Message>,
    opening: Option<u64>,
    on_change: Box<dyn Fn(bool) -> Message + 'a>,
    reader: Option<Reader<'a, Message>>,
}

/// Publish `on_change` with whether the end of the list in `content` is further
/// below the visible part than the list is high. It is published once at first,
/// and then each time that changes.
///
/// `opening` is the row that the list opens at. When it changes to another row,
/// the list is a new one. The state of the old one is dropped, since it says
/// nothing about where the new one starts.
pub(super) fn distance<'a, Message>(
    content: Element<'a, Message>,
    opening: Option<u64>,
    on_change: impl Fn(bool) -> Message + 'a,
) -> Distance<'a, Message> {
    Distance {
        content,
        opening,
        on_change: Box::new(on_change),
        reader: None,
    }
}

/// The scroller's reader counts rows right up to its edge. Over a composer
/// that would mark messages read while still hidden by the typing strip.
struct Reader<'a, Message> {
    list: Id,
    keys: Vec<u64>,
    margin: f32,
    on_scroll: Box<dyn Fn(Viewport) -> Message + 'a>,
}

impl<'a, Message> Distance<'a, Message> {
    pub fn above_composer(
        mut self,
        list: Id,
        keys: Vec<u64>,
        margin: f32,
        on_scroll: impl Fn(Viewport) -> Message + 'a,
    ) -> Self {
        self.reader = Some(Reader {
            list,
            keys,
            margin,
            on_scroll: Box::new(on_scroll),
        });
        self
    }
}

/// Identifies a list covered by a typing strip to scroll operations.
pub(super) struct Strip;

pub(super) const ROW: Id = Id::new("transcript row");

/// Measure the outer rows once during layout, skipping their contents.
/// While scrolling, two binary searches give the range of readable keys.
#[derive(Default)]
struct Rows {
    bounds: Vec<Range<f32>>,
    skip: bool,
}

impl Operation for Rows {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if !std::mem::take(&mut self.skip) {
            operate(self);
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        if id == Some(&ROW) {
            self.bounds.push(bounds.y..bounds.y + bounds.height);
            self.skip = true;
        }
    }
}

impl<Message> Reader<'_, Message> {
    fn report(&self, state: &mut State, scroll: &Scroll, shell: &mut Shell<'_, Message>) {
        // Same tolerance at either end as the scroller's native reader.
        const EDGE: f32 = 8.0;
        let rows = &state.rows.bounds;
        let bottom = scroll.top + scroll.height - typing::HEIGHT;
        let is_at_end = rows.last().is_none_or(|row| bottom >= row.end - EDGE);
        let first = if scroll.top <= EDGE {
            0
        } else {
            rows.partition_point(|row| row.end <= scroll.top + self.margin)
        };
        let end = rows.partition_point(|row| row.start < bottom);
        let keys = &self.keys[first.min(end)..end];
        if state
            .viewport
            .as_ref()
            .is_some_and(|it| it.is_at_end == is_at_end && it.rows == keys)
        {
            return;
        }
        let viewport = Viewport {
            is_at_end,
            rows: keys.to_vec(),
        };
        state.viewport = Some(viewport.clone());
        shell.publish((self.on_scroll)(viewport));
    }
}

#[derive(Default)]
struct State {
    /// The value that was published last.
    is_far: Option<bool>,
    opening: Option<u64>,
    rows: Rows,
    viewport: Option<Viewport>,
}

/// Measures whether the end of the outermost list is far away.
#[derive(Default)]
struct Measure(Option<Scroll>);

struct Scroll {
    top: f32,
    height: f32,
    below: f32,
}

impl Operation for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.0.is_none() {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.0.get_or_insert(Scroll {
            top: translation.y,
            height: bounds.height,
            below: content.height - bounds.height - translation.y,
        });
    }
}

impl<Message> Meta for Distance<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Distance<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        let old = std::mem::replace(&mut state.opening, self.opening);
        if self.opening.is_some() && self.opening != old {
            tree.children.clear();
            state.viewport = None;
        }
        tree.diff_children(slice::from_mut(&mut self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let content = &mut tree.children[0];
        self.content.layout(content, renderer, limits);
        tree.size = content.size;
        if let Some(reader) = &self.reader {
            let layout = Layout::new(content.size);
            let rows = &mut tree.state.downcast_mut::<State>().rows;
            rows.bounds.clear();
            self.content
                .operate(content, layout, &layout.bounds(), renderer, rows);
            debug_assert_eq!(rows.bounds.len(), reader.keys.len());
            if let Some(last) = rows.bounds.last_mut() {
                last.end -= typing::HEIGHT;
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for (layout, tree) in layout.iter(&tree.children) {
            self.content
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(reader) = &self.reader {
            operation.custom(Some(&reader.list), layout.bounds(), &mut Strip);
        }
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            self.content
                .operate(tree, layout, viewport, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            self.content
                .update(tree, event, layout, cursor, renderer, shell, viewport);
            if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
                continue;
            }
            let mut measure = Measure::default();
            self.content
                .operate(tree, layout, viewport, renderer, &mut measure);
            let Some(scroll) = measure.0 else {
                continue;
            };
            let mut height = scroll.height;
            if let Some(reader) = &self.reader {
                reader.report(state, &scroll, shell);
                height -= typing::HEIGHT;
            }
            let is_far = scroll.below > height;
            if state.is_far != Some(is_far) {
                state.is_far = Some(is_far);
                shell.publish((self.on_change)(is_far));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let mut children = layout.iter(&tree.children);
        children
            .next()
            .map_or_else(Default::default, |(layout, tree)| {
                self.content
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let mut children = layout.iter_mut(&mut tree.children);
        children.next().map_or_else(Vec::new, |(layout, tree)| {
            self.content
                .overlay(tree, layout, renderer, viewport, translation, window)
        })
    }
}
