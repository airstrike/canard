//! The line between two panes, which can be dragged to resize them.

use std::ops::RangeInclusive;

use iced::advanced::widget::{Meta, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, renderer};
use iced::mouse::{self, Button, Interaction};
use iced::{Event, Length, Rectangle, Size};

use super::divider;
use crate::{Element, Fill, Renderer, Theme};

/// How far to the right of the line a drag can start, in pixels.
const REACH: f32 = 4.0;

/// The user is resizing the pane to the right of the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    /// The line moved. This is the new width of the pane.
    To(f32),
    /// The drag ended.
    Done,
}

/// The line at the left of a pane that can be resized.
pub(super) struct Grip<'a, Message> {
    line: Element<'a, Message>,
    width: f32,
    range: RangeInclusive<f32>,
    on_drag: Box<dyn Fn(Drag) -> Message + 'a>,
}

/// The line beside a pane that is `width` wide, and can be resized within the
/// `range`.
pub(super) fn grip<'a, Message: 'a>(
    width: f32,
    range: RangeInclusive<f32>,
    on_drag: impl Fn(Drag) -> Message + 'a,
) -> Grip<'a, Message> {
    Grip {
        line: divider::panes(),
        width,
        range,
        on_drag: Box::new(on_drag),
    }
}

/// The x position of the right edge of the pane during a drag.
#[derive(Default)]
struct State {
    edge: Option<f32>,
}

impl<Message> Meta for Grip<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Grip<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(1.into(), Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.line));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.line.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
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
        let line = &tree.children[0];
        self.line
            .draw(line, renderer, theme, style, layout, cursor, viewport);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state: &mut State = tree.state.downcast_mut();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) => {
                let bounds = layout.bounds();
                let is_free = !shell.is_event_captured();
                if let Some(at) = cursor.position_over(reach(bounds)).filter(|_| is_free) {
                    state.edge = Some(at.x + self.width);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(edge) = state.edge {
                    let width = edge - position.x;
                    let width = width.clamp(*self.range.start(), *self.range.end());
                    shell.publish((self.on_drag)(Drag::To(width)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left))
                if state.edge.take().is_some() =>
            {
                shell.publish((self.on_drag)(Drag::Done));
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> Interaction {
        let state: &State = tree.state.downcast_ref();
        if state.edge.is_some() || cursor.is_over(reach(layout.bounds())) {
            Interaction::ResizingHorizontally
        } else {
            Interaction::None
        }
    }
}

/// The area where a drag can start. The scrollbar of the left pane ends at the
/// line, so most of the area is on the right.
fn reach(line: Rectangle) -> Rectangle {
    Rectangle {
        x: line.x - 1.0,
        width: line.width + 1.0 + REACH,
        ..line
    }
}
