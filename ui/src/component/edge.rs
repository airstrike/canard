//! The border of the panel that holds the sidebar and the conversation.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Background, Border, Color, Fill, Length, Rectangle, Size, border, mouse};

use crate::{Renderer, Theme, theme};

/// A border along the top and the left of the panel, with a rounded corner
/// between them. The panel reaches the right and the bottom edge of the window,
/// so it has no border there.
///
/// Draw this on top of the panel. The panel's own backgrounds end at the
/// rounded corner, so that the window shows through there.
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
        // Move the right and bottom borders out of the visible area.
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
