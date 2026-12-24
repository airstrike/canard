//! Moves between buttons in a row with the arrow keys.

use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use crate::{Element, Renderer, Theme, Widget as _};

/// A row of buttons, and the message of each.
struct Arrows<'a, Message> {
    content: Element<'a, Message>,
    messages: Vec<Message>,
}

/// While a button in `content` has the focus, the arrow keys move the focus to
/// the next or the previous one and publish its message from `messages`. Home
/// and End go to the first and the last button.
pub(super) fn arrows<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
    messages: Vec<Message>,
) -> Element<'a, Message> {
    Arrows { content, messages }.boxed()
}

/// Finds the index of the focused button, or focuses the one at `wanted`.
#[derive(Default)]
struct Focus {
    wanted: Option<usize>,
    found: Option<usize>,
    count: usize,
}

impl Operation for Focus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        match self.wanted {
            Some(wanted) if wanted == self.count => state.focus(),
            Some(_) => state.unfocus(),
            None if state.is_focused() => self.found = Some(self.count),
            None => {}
        }
        self.count += 1;
    }
}

/// The index of the button that a key moves to, from `index` out of `count`.
fn target(event: &Event, index: usize, count: usize) -> Option<usize> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    if !modifiers.is_empty() {
        return None;
    }
    match key {
        Named::ArrowRight => Some((index + 1) % count),
        Named::ArrowLeft => Some((index + count - 1) % count),
        Named::Home => Some(0),
        Named::End => Some(count - 1),
        _ => None,
    }
}

impl<Message> Meta for Arrows<'_, Message> {}

/// Wraps its content without a node of its own in the widget tree.
impl<Message: Clone> Widget<Message, Theme, Renderer> for Arrows<'_, Message> {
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
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
        if shell.is_event_captured() || !matches!(event, Event::Keyboard(_)) {
            return;
        }
        let mut focus = Focus::default();
        self.operate(tree, layout, viewport, renderer, &mut focus);
        let next = focus.found;
        let Some(next) = next.and_then(|index| target(event, index, self.messages.len())) else {
            return;
        };
        let mut focus = Focus {
            wanted: Some(next),
            ..Focus::default()
        };
        self.operate(tree, layout, viewport, renderer, &mut focus);
        shell.publish(self.messages[next].clone());
        shell.capture_event();
        shell.request_redraw();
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
