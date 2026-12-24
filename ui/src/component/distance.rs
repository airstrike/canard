//! Reports whether a list is scrolled far from its end.

use std::slice;

use iced::advanced::widget::{Id, Meta, Operation, Tree, operation, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Event, Length, Rectangle, Size, Vector, mouse, window};

use crate::{Element, Renderer, Theme};

/// Scrolling content that reports when its end gets far away or near.
pub(super) struct Distance<'a, Message> {
    content: Element<'a, Message>,
    opening: Option<u64>,
    on_change: Box<dyn Fn(bool) -> Message + 'a>,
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
    }
}

#[derive(Default)]
struct State {
    /// The value that was published last.
    is_far: Option<bool>,
    opening: Option<u64>,
}

/// Measures whether the end of the outermost list is far away.
#[derive(Default)]
struct Measure {
    is_far: Option<bool>,
}

impl Operation for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.is_far.is_none() {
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
        let below = content.height - bounds.height - translation.y;
        self.is_far.get_or_insert(below > bounds.height);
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
        }
        tree.diff_children(slice::from_mut(&mut self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let content = &mut tree.children[0];
        self.content.layout(content, renderer, limits);
        tree.size = content.size;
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
            if let Some(is_far) = measure.is_far
                && state.is_far != measure.is_far
            {
                state.is_far = measure.is_far;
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
