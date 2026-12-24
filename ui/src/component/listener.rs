//! Lets a widget react to events that its content gets too.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::{self, key};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use crate::{Element, Renderer, Theme};

type Skip<'a> = Box<dyn Fn(&Event) -> bool + 'a>;
type Handler<'a, Message> = Box<dyn Fn(&Event, Outcome) -> Option<Message> + 'a>;

/// What happened to an event in the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The content captured it, such as a key press in the focused text field.
    Captured,
    Ignored,
    /// The content didn't capture it, and the pointer is outside the content.
    Outside,
}

/// Content whose events are also passed to a function, after the content got
/// them.
pub(super) struct Listener<'a, Message> {
    content: Element<'a, Message>,
    handle: Handler<'a, Message>,
    skips: Option<Skip<'a>>,
    releases: Option<Skip<'a>>,
}

impl<'a, Message> Listener<'a, Message> {
    /// Don't pass the events that `skips` returns `true` for to the content.
    pub(super) fn skip(mut self, skips: impl Fn(&Event) -> bool + 'a) -> Self {
        self.skips = Some(Box::new(skips));
        self
    }

    /// Don't capture the events that `releases` returns `true` for, even if they
    /// published a message, so that other widgets get them too.
    pub(super) fn release(mut self, releases: impl Fn(&Event) -> bool + 'a) -> Self {
        self.releases = Some(Box::new(releases));
        self
    }
}

/// Publish the message that `handle` returns for an event, and capture the event
/// then. Events that another widget captured before are not passed to `handle`.
pub(super) fn listener<'a, Message>(
    content: Element<'a, Message>,
    handle: impl Fn(&Event, Outcome) -> Option<Message> + 'a,
) -> Listener<'a, Message> {
    Listener {
        content,
        handle: Box::new(handle),
        skips: None,
        releases: None,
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

/// Whether Tab was pressed with the Control key, with or without Shift.
pub(super) fn is_control_tab(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Tab),
            modifiers,
            ..
        }) if modifiers.control()
    )
}

/// Whether this is a repeat of the held Enter key. With Shift it doesn't count,
/// since that inserts new lines.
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

/// Whether the window gained or lost focus.
pub(super) fn is_focus_change(event: &Event) -> bool {
    use iced::window::Event::{Focused, Unfocused};
    matches!(event, Event::Window(Focused | Unfocused))
}

impl<Message> Meta for Listener<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// Wraps its content without a node of its own in the widget tree.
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
        let outcome = if shell.is_event_captured() {
            Outcome::Captured
        } else if cursor.is_over(layout.bounds()) {
            Outcome::Ignored
        } else {
            Outcome::Outside
        };
        if let Some(message) = (self.handle)(event, outcome) {
            shell.publish(message);
            if !self
                .releases
                .as_ref()
                .is_some_and(|releases| releases(event))
            {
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
