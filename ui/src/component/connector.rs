//! Thin lines that join something to what it belongs to.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Background, Border, Color, Length, Rectangle, Size, mouse};

use crate::{Renderer, Theme};

const THICKNESS: f32 = 2.0;
const RADIUS: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// Up from the bottom, then right.
    Above,
    /// Down from the top, then right.
    Below {
        /// Whether the line goes on to the bottom.
        continues: bool,
    },
}

/// A line that starts `x` from the left edge and turns right in the middle.
#[derive(Debug, Clone, Copy)]
pub struct Connector {
    shape: Shape,
    x: f32,
    size: Size,
}

/// Join a line of text to something below its left end.
pub fn above(x: f32, size: impl Into<Size>) -> Connector {
    Connector {
        shape: Shape::Above,
        x,
        size: size.into(),
    }
}

/// Join a row to something above it. The line `continues` to the bottom when
/// another row follows.
pub fn below(x: f32, size: impl Into<Size>, continues: bool) -> Connector {
    Connector {
        shape: Shape::Below { continues },
        x,
        size: size.into(),
    }
}

impl Meta for Connector {}

impl<Message> Widget<Message, Theme, Renderer> for Connector {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.width.into(), self.size.height.into())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, self.size.width, self.size.height);
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let middle = bounds.y + (bounds.height - THICKNESS) / 2.0;
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let color: Color = theme.muted.foreground.alpha(0.45).into();
        let mut line = |bounds: Rectangle, border: Border, fill: Color| {
            let quad = renderer::Quad {
                bounds,
                border,
                ..renderer::Quad::default()
            };
            renderer.with_layer(visible, |renderer| {
                renderer.fill_quad(quad, Background::Color(fill));
            });
        };
        let x = bounds.x + self.x;
        // The color is translucent, so no line may lie on another.
        if let Shape::Below { continues: true } = self.shape {
            let trunk = Rectangle {
                x,
                width: THICKNESS,
                ..bounds
            };
            let branch = Rectangle {
                x: x + THICKNESS,
                y: middle,
                width: bounds.width - self.x - THICKNESS,
                height: THICKNESS,
            };
            line(trunk, Border::default(), color);
            line(branch, Border::default(), color);
            return;
        }
        // The corner of a larger box, cut off at the bounds, bends the line.
        let hidden = 2.0 * RADIUS;
        let corner = Rectangle {
            x,
            y: match self.shape {
                Shape::Above => middle,
                Shape::Below { .. } => bounds.y - hidden,
            },
            width: bounds.width - self.x + hidden,
            height: match self.shape {
                Shape::Above => bounds.y + bounds.height + hidden - middle,
                Shape::Below { .. } => middle + THICKNESS - bounds.y + hidden,
            },
        };
        let bend = Border {
            color,
            width: THICKNESS,
            radius: RADIUS.into(),
        };
        line(corner, bend, Color::TRANSPARENT);
    }
}
