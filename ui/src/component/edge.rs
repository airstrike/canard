//! The line around the panel that holds the sidebar and the conversation.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Background, Border, Color, Fill, Length, Rectangle, Size, border, mouse};

use crate::{Renderer, Theme, theme};

/// A line along the top and the left, round where they meet. The panel goes
/// on to the other edges of the window, where it has none.
///
/// It goes on top of the panel, whose own surfaces let the window through at
/// that corner.
#[derive(Debug, Clone, Copy)]
pub struct Edge;

impl Meta for Edge {}

impl<Message> Widget<Message, Theme, Renderer> for Edge {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Fill, Fill);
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
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        // The sides without a line lie outside of what is drawn.
        let whole = Rectangle {
            width: bounds.width + theme::RADIUS_PANEL,
            height: bounds.height + theme::RADIUS_PANEL,
            ..bounds
        };
        renderer.with_layer(visible, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: whole,
                    border: Border {
                        color: theme.card.border.into(),
                        width: 1.0,
                        radius: border::top_left(theme::RADIUS_PANEL),
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(Color::TRANSPARENT),
            );
        });
    }
}
