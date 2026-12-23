//! The marks of what is unread.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Background, Length, Rectangle, Size, border, mouse};
use icedcn::Weight;

use super::{Tone, View, container, text};
use crate::{Element, Renderer, Theme, padding, theme};

/// How high the bar beside something unread is.
pub(super) const DOT: f32 = 8.0;
/// The width and height of the count of a single digit.
const BADGE: f32 = 16.0;

/// How much of the bar is to be seen.
const BAR: f32 = 4.0;

/// The bar at the left edge of a pane, beside a row or a tile. It is flat at
/// the edge and round at the other side.
pub(super) fn edge<'a, Message: 'a>(height: f32) -> Element<'a, Message> {
    crate::layout::center_y(crate::Widget::boxed(Edge { height })).into()
}

/// The right half of a bar with round ends, as if the other was beyond the
/// edge. Corners as round as a whole bar is wide don't exist in iced.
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

/// How many messages mention the signed-in person, unless none does.
pub(super) fn badge<'a, Message: 'a>(count: usize) -> Option<View<'a, Message>> {
    const MOST: usize = 99;

    let words = match count {
        0 => return None,
        1..=MOST => count.to_string(),
        _ => format!("{MOST}+"),
    };
    // A single digit gets a disc, and more of them a pill.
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
            // How dark it is there.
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
