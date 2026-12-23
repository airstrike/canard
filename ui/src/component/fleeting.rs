//! What closes by itself when the person turns to another window.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use super::listener::is_focus_change;
use crate::{Element, Renderer, Theme};

/// Content that keeps for itself whether it is open, such as a menu.
pub(super) struct Fleeting<'a, Message> {
    content: Element<'a, Message>,
    build: Box<dyn Fn() -> Element<'a, Message> + 'a>,
}

/// Close what `build` returns when the window loses the focus or gets it.
pub(super) fn fleeting<'a, Message>(
    build: impl Fn() -> Element<'a, Message> + 'a,
) -> Fleeting<'a, Message> {
    Fleeting {
        content: build(),
        build: Box::new(build),
    }
}

impl<Message> Meta for Fleeting<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// It takes the place of its content in the tree, with nothing of its own.
impl<Message> Widget<Message, Theme, Renderer> for Fleeting<'_, Message> {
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
            // Only the content knows what is open, and at first nothing is.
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
