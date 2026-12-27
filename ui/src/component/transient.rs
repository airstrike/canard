//! Closes menus and popovers when the user switches to another window.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use super::listener::is_focus_change;
use crate::{Element, Renderer, Theme, font};

/// Content that keeps its open state in the widget tree, such as a menu.
pub(super) struct Transient<'a, Message> {
    content: Element<'a, Message>,
    build: Box<dyn Fn() -> Element<'a, Message> + 'a>,
}

/// Close the content that `build` returns when the window gains or loses focus.
pub(super) fn transient<'a, Message>(
    build: impl Fn() -> Element<'a, Message> + 'a,
) -> Transient<'a, Message> {
    let typography = font::typography::current();
    Transient {
        content: build(),
        build: Box::new(move || typography.with(&build)),
    }
}

impl<Message> Meta for Transient<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// Wraps its content without a node of its own in the widget tree.
impl<Message> Widget<Message, Theme, Renderer> for Transient<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(tree, renderer, limits);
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
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .operate(tree, layout, viewport, renderer, operation);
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
        if is_focus_change(event) {
            // Only the content knows whether it is open, and it starts out
            // closed. So build it again with a new state.
            self.content = (self.build)();
            *tree = Tree::new(&self.content);
            self.content.diff(tree);
            shell.invalidate_overlay();
            shell.invalidate_layout();
            return;
        }
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}
