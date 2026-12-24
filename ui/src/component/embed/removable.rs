//! Link previews with a button to remove them. The Shift key decides whether to
//! ask first. Mouse events don't include the modifier keys, so this widget
//! keeps track of them.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, renderer, shell};
use iced::keyboard::{self, Modifiers};
use iced::{Event, Length, Rectangle, Size, mouse};

use crate::{Element, Renderer, Theme};

/// The messages of the content: the remove button, or anything else.
#[derive(Debug, Clone)]
pub(super) enum Press<Message> {
    Remove,
    Other(Message),
}

/// Content that has a remove button.
pub(super) struct Removable<'a, Message> {
    content: Element<'a, Press<Message>>,
    on_remove: Box<dyn Fn(bool) -> Message + 'a>,
}

/// Publish the message of `on_remove` when the remove button is pressed. It
/// gets whether the Shift key is held.
pub(super) fn removable<'a, Message>(
    content: Element<'a, Press<Message>>,
    on_remove: impl Fn(bool) -> Message + 'a,
) -> Removable<'a, Message> {
    Removable {
        content,
        on_remove: Box::new(on_remove),
    }
}

impl<Message> Meta for Removable<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Removable<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Modifiers>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Modifiers::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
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
        let held = tree.state.downcast_mut::<Modifiers>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            *held = *modifiers;
        }
        let is_sure = held.shift();
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            let mut bus = shell::Bus::new();
            let mut local = shell.local(&mut bus);
            self.content
                .update(tree, event, layout, cursor, renderer, &mut local, viewport);
            shell.merge(local, |press| match press {
                Press::Remove => (self.on_remove)(is_sure),
                Press::Other(message) => message,
            });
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
        let mut parts = layout.iter(&tree.children).map(|(layout, tree)| {
            self.content
                .mouse_interaction(tree, layout, cursor, viewport, renderer)
        });
        parts.next().unwrap_or_default()
    }
}
