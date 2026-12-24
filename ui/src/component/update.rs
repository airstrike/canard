//! The button for a new version of the app, and the progress of its download.

use std::borrow::Cow;
use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};

use iced::widget::canvas::{self, Cache, Geometry, Path, Program, Stroke};
use iced::{Color, Radians, Rectangle, mouse};

use super::tooltip::{Side, tooltip};
use super::{Tone, button, container, glyph};
use crate::{Element, Fill, Renderer, Theme, Widget, icon, layout, padding, theme};

/// The width and height of the button and of the ring.
const SIZE: f32 = 28.0;
const ICON: f32 = 16.0;
/// The thickness of the ring.
const THICKNESS: f32 = 2.0;

/// The button that shows that a new version is available or ready. `words` is
/// its tooltip.
pub fn button<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_press: Message,
) -> Element<'a, Message> {
    let icon = glyph(icon::download()).size(ICON).tone(Tone::Success);
    let button = button::square(icon, SIZE)
        .style(theme::button::update)
        .on_press(on_press);
    tooltip(button, Side::Top, words)
}

/// The download icon in a ring that shows the progress in `percent`. It can't
/// be pressed.
pub fn progress<'a, Message: 'a>(
    words: impl Into<Cow<'a, str>>,
    percent: u8,
) -> Element<'a, Message> {
    let ring = canvas::Canvas::new(Ring { percent })
        .width(SIZE)
        .height(SIZE);
    let icon = glyph(icon::download()).size(ICON).tone(Tone::Muted);
    let icon = container(icon).center_x(SIZE).center_y(SIZE);
    let mark = layout::stack([Element::from(ring.boxed()), Element::from(icon)]);
    tooltip(Element::from(mark.boxed()), Side::Top, words)
}

/// Show the `mark` in the bottom right corner of a page, for pages without a
/// user bar to put it in.
pub fn corner<'a, Message: 'a>(
    mark: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let mark = mark.map(|mark| -> Element<'a, Message> {
        let mark = layout::bottom(layout::right(mark)).width(Fill);
        mark.padding(padding::all(2.0 * theme::MARGIN)).into()
    });
    layout::stack([content].into_iter().chain(mark))
        .width(Fill)
        .height(Fill)
        .boxed()
}

/// A ring that fills clockwise from the top.
struct Ring {
    percent: u8,
}

/// The cached drawing of the ring, and the percentage and colors it was drawn
/// with.
#[derive(Default)]
struct Drawn {
    cache: Cache,
    of: Cell<Option<(u8, Color, Color)>>,
}

impl<Message> Program<Message, Theme, Renderer> for Ring {
    type State = Drawn;

    fn draw(
        &self,
        drawn: &Drawn,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let (track, fill) = theme::ring(theme);
        let now = Some((self.percent, track, fill));
        if drawn.of.replace(now) != now {
            drawn.cache.clear();
        }
        let ring = drawn.cache.draw(renderer, bounds.size(), |frame| {
            let center = frame.center();
            let radius = (frame.width() - THICKNESS) / 2.0;
            let stroke = |color| Stroke::default().with_width(THICKNESS).with_color(color);
            frame.stroke(&Path::circle(center, radius), stroke(track));
            match self.percent {
                0 => {}
                100.. => frame.stroke(&Path::circle(center, radius), stroke(fill)),
                percent => {
                    let start = -FRAC_PI_2;
                    let part = Path::new(|path| {
                        path.arc(canvas::path::Arc {
                            center,
                            radius,
                            start_angle: Radians(start),
                            end_angle: Radians(start + TAU * f32::from(percent) / 100.0),
                        });
                    });
                    frame.stroke(&part, stroke(fill));
                }
            }
        });
        vec![ring]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn only_an_available_update_can_be_pressed() {
        let size = (SIZE, SIZE);
        let mut ui = testing::view(button("New", ()), size);
        testing::click(&mut ui, SIZE / 2.0, SIZE / 2.0);
        assert_eq!(ui.into_messages().count(), 1);
        let mut ui = testing::view::<()>(progress("Coming", 50), size);
        testing::click(&mut ui, SIZE / 2.0, SIZE / 2.0);
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn the_ring_fills_clockwise_from_the_top() {
        let theme = testing::theme();
        // The points on the ring in the middle of each quarter.
        let along = |percent| {
            let mark = progress::<()>("Coming", percent);
            let shown = testing::picture(mark, (SIZE, SIZE), None, &theme, 2.0);
            let middle = SIZE;
            let reach = (SIZE - THICKNESS) / 2.0 * 2.0 * std::f32::consts::FRAC_1_SQRT_2;
            [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(x, y)| {
                let at = |to: f32| (middle + to * reach) as usize;
                let start = (at(y) * shown.width as usize + at(x)) * 4;
                shown.pixels[start..start + 3].to_vec()
            })
        };
        let empty = along(0);
        for (percent, filled) in [(25, 1), (50, 2), (75, 3), (100, 4)] {
            let now = along(percent);
            for quarter in 0..4 {
                let is_filled = now[quarter] != empty[quarter];
                assert_eq!(is_filled, quarter < filled, "{percent} {quarter}");
            }
        }
    }
}
