//! The background of a large part of the window.

use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Element, Fill, Length, Rectangle, Size, border, mouse};
use icedcn::core::Background;

use crate::layout::stack;
use crate::theme::backdrop;
use crate::{Renderer, Theme, Widget as _};

/// Which part of the window the background is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The sidebar with the channels.
    Sidebar,
    /// A conversation, or another page.
    Page,
}

/// Put `content` on the background of a pane.
pub fn pane<'a, Message: 'a>(
    pane: Pane,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer> {
    cornered(pane, 0.0, content)
}

/// [`pane`] with a rounded corner at the top left.
pub fn cornered<'a, Message: 'a>(
    pane: Pane,
    radius: f32,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer> {
    stack![ground(pane, radius), content.into()]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Only the background, with a corner of this `radius` at the top left.
pub fn ground<'a, Message: 'a>(pane: Pane, radius: f32) -> Element<'a, Message, Theme, Renderer> {
    Ground { pane, radius }.boxed()
}

struct Ground {
    pane: Pane,
    radius: f32,
}

impl Meta for Ground {}

/// The panes don't let the gradient of the window show through. That would
/// round its colors twice, which shows as bands. Instead each pane draws the
/// gradient again in its own colors, at the same position as in the window.
impl<Message> Widget<Message, Theme, Renderer> for Ground {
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
        let overlay = match self.pane {
            Pane::Sidebar => backdrop::sidebar_overlay(theme),
            Pane::Page => backdrop::page_overlay(theme),
        };
        let background = backdrop::under(theme, overlay);
        let radius = self.radius;
        if let Background::Color(_) = background {
            let quad = renderer::Quad {
                bounds,
                border: border::rounded(border::top_left(radius)),
                ..renderer::Quad::default()
            };
            renderer.fill_quad(quad, background);
            return;
        }
        // A pane is never inside anything that scrolls or clips it, so the
        // viewport is the whole window.
        let window = renderer::Quad {
            bounds: *viewport,
            ..renderer::Quad::default()
        };
        if radius <= 0.0 {
            renderer.with_layer(visible, |renderer| renderer.fill_quad(window, background));
            return;
        }
        // The software renderer clips to rectangles. In the corner alone,
        // paint the pane's tint directly over the window with a rounded quad.
        // Keep the opaque gradient everywhere else to avoid color banding.
        let corner = Rectangle::new(bounds.position(), Size::new(radius * 2.0, radius * 2.0));
        if let Some(corner) = corner.intersection(&visible) {
            let quad = renderer::Quad {
                bounds: corner,
                border: border::rounded(border::top_left(radius)),
                ..renderer::Quad::default()
            };
            renderer.fill_quad(quad, Background::Color(overlay));
        }
        let right = Rectangle {
            x: bounds.x + radius,
            width: (bounds.width - radius).max(0.0),
            ..bounds
        };
        let below = Rectangle {
            y: bounds.y + radius,
            height: (bounds.height - radius).max(0.0),
            ..bounds
        };
        for part in [right, below] {
            if let Some(part) = part.intersection(viewport) {
                renderer.with_layer(part, |renderer| {
                    renderer.fill_quad(window, background.clone());
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::container;
    use crate::theme::scheme;
    use crate::{layout, padding, testing, theme};
    use icedcn::theme::container::Style;

    #[test]
    fn nothing_is_painted_beyond_the_round_corner() {
        const WIDTH: usize = 300;

        for name in ["canard", "dark", "light"] {
            let theme = Theme::from(&scheme::find(name).unwrap());
            let empty = || layout::space().width(Fill).height(Fill);
            let draw = |content: Element<'static, (), Theme, Renderer>, scale| {
                let inset = padding::left(64).top(31);
                let window = container(container(content).padding(inset).width(Fill).height(Fill))
                    .width(Fill)
                    .height(Fill)
                    .style(theme::container::window);
                let size = (WIDTH as f32, 200.0);
                testing::picture(window.into(), size, None, &theme, scale).pixels
            };
            for scale in [1, 2] {
                let bare = draw(empty().boxed(), scale as f32);
                let square = draw(pane(Pane::Page, empty().boxed()), scale as f32);
                let round = draw(cornered(Pane::Page, 12.0, empty().boxed()), scale as f32);
                let at = |x: usize, y: usize| (y * WIDTH * scale + x) * 4;
                let (left, top) = (64 * scale, 31 * scale);
                // Clipping the corner can round a color to the next value.
                let is_same = |drawn: &[u8], other: &[u8]| {
                    let mut channels = drawn.iter().zip(other);
                    channels.all(|(drawn, other)| drawn.abs_diff(*other) <= 1)
                };
                for outside in 0..=scale {
                    let pixel = at(left + outside, top + outside);
                    let pixel = pixel..pixel + 4;
                    let is_bare = is_same(&round[pixel.clone()], &bare[pixel]);
                    assert!(is_bare, "{name} at {scale}x");
                }
                // Away from the corner the picture is the same as without it,
                // with no visible seam.
                let radius = 12 * scale;
                for y in 0..200 * scale {
                    for x in 0..WIDTH * scale {
                        let is_corner =
                            (left..left + radius).contains(&x) && (top..top + radius).contains(&y);
                        let pixel = at(x, y)..at(x, y) + 4;
                        let is_same = is_same(&round[pixel.clone()], &square[pixel]);
                        assert!(is_corner || is_same, "{name} {x},{y}");
                    }
                }
            }
        }
    }

    fn veil_alone(theme: &Theme) -> Style {
        Style {
            background: Some(backdrop::page_overlay(theme).into()),
            ..Style::default()
        }
    }

    /// A window with a pane in it, whose background is drawn by `ground`.
    fn window(ground: Element<'static, (), Theme, Renderer>, size: (f32, f32)) -> Vec<u8> {
        let inset = padding::left(64).top(31);
        let window = container(container(ground).padding(inset).width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(theme::container::window);
        let theme = Theme::from(&scheme::find("canard").unwrap());
        testing::picture(window.into(), size, None, &theme, 1.0).pixels
    }

    #[test]
    fn a_pane_has_the_colors_of_its_overlay_on_the_window_at_every_size() {
        let empty = || layout::space().width(Fill).height(Fill);
        for size in [(300.0, 200.0), (420.0, 640.0)] {
            let drawn = window(pane(Pane::Page, empty().boxed()), size);
            let overlay = container(empty())
                .width(Fill)
                .height(Fill)
                .style(veil_alone);
            let covered = window(overlay.into(), size);
            let far = drawn
                .iter()
                .zip(&covered)
                .filter(|(drawn, covered)| drawn.abs_diff(**covered) > 1);
            assert_eq!(far.count(), 0);
        }
    }
}
