//! The markers for unread messages.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Background, Length, Rectangle, Size, border, mouse};
use icedcn::Weight;

use super::{Tone, View, container, text};
use crate::{Element, Renderer, Theme, padding, theme};

/// The height of the bar beside an unread row or tile.
pub(super) const DOT: f32 = 8.0;
/// The height of a badge, and the width of one with a single digit.
const BADGE: f32 = 16.0;

/// The width of the bar.
const BAR: f32 = 4.0;

/// The bar at the left edge of a pane, beside a row or a tile. Its left side is
/// flat and its right side is rounded.
pub(super) fn edge<'a, Message: 'a>(height: f32) -> Element<'a, Message> {
    crate::layout::center_y(crate::Widget::boxed(Edge { height })).into()
}

/// The right half of a bar with rounded ends. The left half is clipped at the
/// edge. It is drawn this way since iced doesn't support corners whose radius
/// is the whole width of a bar.
#[derive(Debug, Clone, Copy)]
struct Edge {
    height: f32,
}

impl Meta for Edge {}

impl<Message> Widget<Message, Theme, Renderer> for Edge {
    fn size(&self) -> Size<Length> {
        Size::new(BAR.into(), self.height.into())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, BAR, self.height);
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
        let whole = Rectangle {
            x: bounds.x - BAR,
            width: 2.0 * BAR,
            ..bounds
        };
        let quad = renderer::Quad {
            bounds: whole,
            border: border::rounded(BAR),
            ..renderer::Quad::default()
        };
        let fill = Background::Color(theme.sidebar.foreground.into());
        renderer.with_layer(visible, |renderer| renderer.fill_quad(quad, fill));
    }
}

/// A badge with a number, or `None` for 0. It counts the messages that mention
/// the signed-in user, or the unread ones of a direct conversation.
pub(super) fn badge<'a, Message: 'a>(count: usize) -> Option<View<'a, Message>> {
    const MOST: usize = 99;

    let words = match count {
        0 => return None,
        1..=MOST => count.to_string(),
        _ => format!("{MOST}+"),
    };
    // A single digit gets a round badge, a longer number a pill.
    let side = if count < 10 { 0.0 } else { 5.0 };
    let words = text::role(words, theme::TEXT_TINY, Weight::Bold, Tone::Inherit);
    let badge = container(words)
        .padding(padding::horizontal(side))
        .center_y(BADGE)
        .style(theme::container::alert);
    Some(if count < 10 {
        badge.center_x(BADGE).into()
    } else {
        badge.into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn the_bar_is_flat_at_the_edge_and_round_beside_it() {
        let theme = Theme::from(&theme::scheme::LIGHT);
        for height in [DOT, theme::TILE / 2.0, theme::TILE] {
            let bar = edge::<()>(height);
            let picture = testing::picture(bar, (8.0, height), None, &theme, 1.0);
            // How dark the pixel at this position is.
            let at =
                |x: usize, y: usize| 255 - picture.pixels[(y * picture.width as usize + x) * 4];
            let bottom = picture.height as usize - 1;
            let fill = at(0, bottom / 2);
            assert!(fill > 200 && at(6, bottom / 2) < 20);
            assert!(at(3, bottom / 2) > 200, "it is as wide as it is to be");
            for y in [0, bottom] {
                assert!(at(0, y) > fill / 2, "it reaches its ends at the edge");
                assert!(at(3, y) < fill / 3, "the far corner is cut");
            }
        }
    }
}
