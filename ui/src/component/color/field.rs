//! The area in the color picker that shows all colors of one hue. Strength
//! increases to the right, lightness to the top.

use iced::advanced::widget::{Meta, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::gradient::Linear;
use iced::mouse::{self, Button, Interaction};
use iced::{Border, Event, Fill, Length, Point, Rectangle, Shadow, Size, Vector};

use super::Event as Change;
use crate::theme::scheme::Tint;
use crate::{Renderer, Theme, theme};

const HEIGHT: f32 = 144.0;
/// How many horizontal strips the area is drawn with. Each has one lightness
/// and is a gradient of strengths.
const STRIPS: u8 = 144;
/// The number of color stops in the gradient of a strip, without the first.
const STOPS: u8 = 4;
/// The radius of the ring around the current color.
const RING: f32 = 9.0;

/// The area of colors, with a ring around the current one.
pub(super) struct Field {
    tint: Tint,
    strips: Vec<Linear>,
}

/// Choose the strength and the lightness of `tint`.
pub(super) fn field(tint: Tint) -> Field {
    let strip = |index: u8| {
        let lightness = 1.0 - f32::from(index) / f32::from(STRIPS - 1);
        // Finding the strongest color is expensive, so it is done once per
        // strip and the stops are scaled from it.
        let strongest = tint.with_strength(1.0).with_lightness(lightness).color();
        (0..=STOPS).fold(Linear::new(std::f32::consts::FRAC_PI_2), |strip, stop| {
            let part = f32::from(stop) / f32::from(STOPS);
            let color = icedcn::Color {
                c: strongest.c * part,
                ..strongest
            };
            strip.add_stop(part, iced::Color::from(color))
        })
    };
    Field {
        tint,
        strips: (0..STRIPS).map(strip).collect(),
    }
}

impl Field {
    /// The color at a point. Outside the area it is the closest one.
    fn at(&self, bounds: Rectangle, point: Point) -> Tint {
        self.tint
            .with_strength((point.x - bounds.x) / bounds.width)
            .with_lightness(1.0 - (point.y - bounds.y) / bounds.height)
    }
}

#[derive(Default)]
struct State {
    is_dragging: bool,
}

impl Meta for Field {}

impl Widget<Change, Theme, Renderer> for Field {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, HEIGHT.into())
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Fill, HEIGHT);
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
        /// The width of the frame that covers the square corners of the area.
        const FRAME: f32 = 4.0;

        let bounds = layout.bounds();
        let height = bounds.height / f32::from(STRIPS);
        for (index, strip) in (0..STRIPS).zip(&self.strips) {
            let top = height * f32::from(index);
            // Each strip extends under the next one, so that no gaps show
            // between them.
            let bounds = Rectangle {
                y: bounds.y + top,
                height: (2.0 * height).min(bounds.height - top),
                ..bounds
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    ..renderer::Quad::default()
                },
                strip.clone(),
            );
        }
        // The strips have square corners, so a frame in the color of the panel
        // is drawn over them.
        let frames = [
            (FRAME, FRAME, theme.popover.base),
            (0.0, 1.0, theme.neutral.foreground.alpha(0.16)),
        ];
        for (around, width, color) in frames {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: bounds.expand(around),
                    border: Border {
                        color: color.into(),
                        width,
                        radius: (theme::RADIUS + around).into(),
                    },
                    ..renderer::Quad::default()
                },
                iced::Color::TRANSPARENT,
            );
        }

        let center = Point::new(
            bounds.x + bounds.width * self.tint.strength(),
            bounds.y + bounds.height * (1.0 - self.tint.lightness()),
        );
        let ring = Rectangle::new(
            center - Vector::new(RING, RING),
            Size::new(2.0 * RING, 2.0 * RING),
        );
        // The ring goes above the colors, and may extend past the edge of the
        // area.
        let Some(visible) = bounds.expand(RING + 2.0).intersection(viewport) else {
            return;
        };
        renderer.with_layer(visible, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: ring,
                    border: Border {
                        color: iced::Color::WHITE,
                        width: 3.0,
                        radius: RING.into(),
                    },
                    shadow: Shadow {
                        color: iced::Color::BLACK.scale_alpha(0.6),
                        offset: Vector::ZERO,
                        blur_radius: 3.0,
                    },
                    ..renderer::Quad::default()
                },
                iced::Color::from(self.tint.color()),
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Change>,
        _viewport: &Rectangle,
    ) {
        let state: &mut State = tree.state.downcast_mut();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) => {
                let is_free = !shell.is_event_captured();
                if let Some(point) = cursor.position_over(bounds).filter(|_| is_free) {
                    state.is_dragging = true;
                    shell.publish(Change::To(self.at(bounds, point)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.is_dragging => {
                shell.publish(Change::To(self.at(bounds, *position)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) if state.is_dragging => {
                state.is_dragging = false;
                shell.publish(Change::Done);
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
        if state.is_dragging || cursor.is_over(layout.bounds()) {
            Interaction::Crosshair
        } else {
            Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    const TINT: Tint = Tint::new(250.0, 0.5, 0.5);

    #[test]
    fn a_drag_goes_through_the_colors_and_stops_at_their_edge() {
        let mut ui = testing::view(crate::Widget::boxed(field(TINT)), (200.0, 300.0));
        testing::drag(&mut ui, [(50.0, 36.0), (150.0, 108.0), (900.0, 280.0)]);
        // A drag that starts outside the area does nothing.
        testing::drag(&mut ui, [(50.0, 200.0), (60.0, 60.0)]);
        let to = |strength, lightness| Change::To(Tint::new(250.0, strength, lightness));
        let changes: Vec<_> = ui.into_messages().collect();
        assert_eq!(
            changes,
            [to(0.25, 0.75), to(0.75, 0.25), to(1.0, 0.0), Change::Done]
        );
    }

    #[test]
    fn a_point_has_the_color_that_it_stands_for() {
        let size = (200.0, HEIGHT);
        let theme = testing::theme();
        let shown = testing::picture(crate::Widget::boxed(field(TINT)), size, None, &theme, 1.0);
        for (x, y) in [(50, 36), (150, 36), (100, 120), (160, 72)] {
            let start = (y * shown.width as usize + x) * 4;
            let tint = TINT
                .with_strength(x as f32 / size.0)
                .with_lightness(1.0 - y as f32 / size.1);
            let wanted = iced::Color::from(tint.color()).into_rgba8();
            let found = &shown.pixels[start..start + 3];
            let is_near = found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 6);
            assert!(is_near, "{found:?} is not {wanted:?} at {x}, {y}");
        }
    }
}
