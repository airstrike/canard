//! Hearing of events along with the content they are for.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::{self, key};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use crate::{Element, Renderer, Theme};

type Skip<'a> = Box<dyn Fn(&Event) -> bool + 'a>;
type Hear<'a, Message> = Box<dyn Fn(&Event, Reception) -> Option<Message> + 'a>;

/// What the content did with an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reception {
    /// It was for the content, such as a key for the field with the focus.
    Taken,
    Ignored,
    /// It was not for the content, and the pointer is elsewhere.
    Outside,
}

/// Content whose events are heard once it has had them.
pub(super) struct Listener<'a, Message> {
    content: Element<'a, Message>,
    hear: Hear<'a, Message>,
    skips: Option<Skip<'a>>,
    leaves: Option<Skip<'a>>,
}

impl<'a, Message> Listener<'a, Message> {
    /// Keep the events that `skips` says yes to from the content.
    pub(super) fn skip(mut self, skips: impl Fn(&Event) -> bool + 'a) -> Self {
        self.skips = Some(Box::new(skips));
        self
    }

    /// Leave the events that `leaves` says yes to for others too, even if they
    /// were heard.
    pub(super) fn leave(mut self, leaves: impl Fn(&Event) -> bool + 'a) -> Self {
        self.leaves = Some(Box::new(leaves));
        self
    }
}

/// Publish what `hear` returns for an event, which counts as taken then.
/// Events that something else took before are not heard.
pub(super) fn listener<'a, Message>(
    content: Element<'a, Message>,
    hear: impl Fn(&Event, Reception) -> Option<Message> + 'a,
) -> Listener<'a, Message> {
    Listener {
        content,
        hear: Box::new(hear),
        skips: None,
        leaves: None,
    }
}

/// Whether the Escape key was pressed.
pub(super) fn is_escape(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Escape),
            ..
        })
    )
}

/// Whether the Enter key is held, and not on its own for a new line.
pub(super) fn is_held_enter(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Enter),
            modifiers,
            repeat: true,
            ..
        }) if !modifiers.shift()
    )
}

/// Whether the window lost the focus, or has it again.
pub(super) fn is_focus_change(event: &Event) -> bool {
    use iced::window::Event::{Focused, Unfocused};
    matches!(event, Event::Window(Focused | Unfocused))
}

impl<Message> Meta for Listener<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// It takes the place of its content in the tree, with nothing of its own.
impl<Message> Widget<Message, Theme, Renderer> for Listener<'_, Message> {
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
        if self.skips.as_ref().is_some_and(|skips| skips(event)) {
            return;
        }
        let is_over = shell.is_event_captured();
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
        if is_over {
            return;
        }
        let reception = if shell.is_event_captured() {
            Reception::Taken
        } else if cursor.is_over(layout.bounds()) {
            Reception::Ignored
        } else {
            Reception::Outside
        };
        if let Some(message) = (self.hear)(event, reception) {
            shell.publish(message);
            if !self.leaves.as_ref().is_some_and(|leaves| leaves(event)) {
                shell.capture_event();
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
