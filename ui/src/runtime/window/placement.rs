//! The saved position and size of a window, and how they are adjusted to the
//! connected screens.

mod screens;

use iced::{Point, Rectangle, Size, Vector};

/// How much of the top of a window must be on a screen, so that the user can
/// grab the title bar and move the window.
const GRIP: Size = Size::new(120.0, 32.0);

/// Larger than any screen, and than several side by side.
const LARGEST: f32 = 30_000.0;

/// The position and size of a window, and whether it fills the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The top left corner, as the system reports it across all screens: in
    /// points on macOS, in pixels elsewhere. `None` on Wayland, which doesn't
    /// report it.
    pub position: Option<(f32, f32)>,
    /// The width and the height in points.
    pub size: (f32, f32),
    /// The number of pixels per point in the window.
    pub scale: f32,
    pub mode: Mode,
}

/// Whether a window fills the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Neither maximized nor full screen.
    #[default]
    Normal,
    Maximized,
    FullScreen,
}

impl Placement {
    /// Whether these values are possible for a window. Windows reports a
    /// minimized window at a position far off the screens, and the file can
    /// contain anything.
    pub fn is_sound(&self) -> bool {
        let (width, height) = self.size;
        let is_near = |(x, y): (f32, f32)| x.abs() < LARGEST && y.abs() < LARGEST;
        self.position.is_none_or(is_near)
            && (1.0..LARGEST).contains(&width)
            && (1.0..LARGEST).contains(&height)
            && (0.25..=16.0).contains(&self.scale)
    }

    /// The closest placement that the user can reach on the connected screens,
    /// with a size of at least `least`.
    pub(super) fn fitted(self, least: Size) -> Self {
        // Without a position, the screens aren't needed.
        let screens = self.position.map(|_| screens::all()).unwrap_or_default();
        self.within(&screens, least)
    }

    fn within(self, screens: &[Rectangle], least: Size) -> Self {
        let unit = unit(self.scale);
        let (width, height) = self.size;
        let size = Size::new(width.max(least.width), height.max(least.height));
        let Some((x, y)) = self.position else {
            return Self {
                size: (size.width, size.height),
                ..self
            };
        };
        let window = Rectangle::new(Point::new(x, y), size * unit);
        let Some(screen) = nearest(window, screens) else {
            // The screens are unknown, so the position could be off all of
            // them.
            return Self {
                position: None,
                size: (size.width, size.height),
                ..self
            };
        };
        let placed = fit(window, screens, screen, least * unit);
        Self {
            position: Some((placed.x, placed.y)),
            size: (placed.width / unit, placed.height / unit),
            ..self
        }
    }

    /// The position in points, for a window with `scale` pixels per point.
    pub(super) fn point(&self, scale: f32) -> Option<Point> {
        let unit = unit(scale);
        self.position.map(|(x, y)| Point::new(x / unit, y / unit))
    }
}

/// The length of a point in the unit that the system uses for positions.
pub(super) fn unit(scale: f32) -> f32 {
    if cfg!(target_os = "macos") {
        1.0
    } else {
        scale
    }
}

/// The screen that shows the largest part of a window, or the one closest to
/// it.
fn nearest(window: Rectangle, screens: &[Rectangle]) -> Option<Rectangle> {
    let distance = |screen: &Rectangle| {
        let (from, to) = (window.center(), screen.center());
        from.distance(to)
    };
    screens.iter().copied().max_by(|a, b| {
        let (shown, other) = (shown(window, *a), shown(window, *b));
        shown
            .total_cmp(&other)
            .then(distance(b).total_cmp(&distance(a)))
    })
}

/// The area of a window that is on a screen.
fn shown(window: Rectangle, screen: Rectangle) -> f32 {
    window.intersection(&screen).map_or(0.0, |it| it.area())
}

/// Keep the position of a window if the user can reach its top, even when a
/// part of it is off the screens. Otherwise move it onto `screen`.
fn fit(window: Rectangle, screens: &[Rectangle], screen: Rectangle, least: Size) -> Rectangle {
    let in_view: f32 = screens.iter().map(|it| shown(window, *it)).sum();
    let size = if in_view + 1.0 < window.area() {
        // The user couldn't reach the edges of a larger window to make it
        // smaller.
        Size::new(
            window.width.min(screen.width).max(least.width),
            window.height.min(screen.height).max(least.height),
        )
    } else {
        window.size()
    };
    let window = Rectangle::new(window.position(), size);
    let top = Rectangle::new(window.position(), Size::new(size.width, GRIP.height));
    let is_reachable = screens.iter().any(|screen| {
        top.intersection(screen)
            .is_some_and(|it| it.width >= GRIP.width && it.height >= GRIP.height)
    });
    if is_reachable {
        return window;
    }
    let room = Vector::new(
        (screen.width - size.width).max(0.0),
        (screen.height - size.height).max(0.0),
    );
    let position = Point::new(
        window.x.clamp(screen.x, screen.x + room.x),
        window.y.clamp(screen.y, screen.y + room.y),
    );
    Rectangle::new(position, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAST: Size = Size::new(720.0, 480.0);
    const MAIN: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 1728.0,
        height: 1117.0,
    };
    /// A second screen, to the left of the main one and higher.
    const SECOND: Rectangle = Rectangle {
        x: -2560.0,
        y: -300.0,
        width: 2560.0,
        height: 1440.0,
    };

    fn at(position: (f32, f32), size: (f32, f32)) -> Placement {
        Placement {
            position: Some(position),
            size,
            scale: 1.0,
            mode: Mode::Normal,
        }
    }

    #[test]
    fn a_window_in_reach_stays_where_it_was() {
        for window in [
            at((100.0, 80.0), (1280.0, 860.0)),
            // On the second screen, and across both.
            at((-2400.0, -250.0), (1280.0, 860.0)),
            at((-900.0, 40.0), (1800.0, 860.0)),
            // Moved past the right and the bottom edge.
            at((1500.0, 1000.0), (1280.0, 860.0)),
        ] {
            assert_eq!(window.within(&[MAIN, SECOND], LEAST), window);
        }
    }

    #[test]
    fn a_window_of_a_screen_that_is_gone_moves_to_one_that_is_there() {
        let window = at((-2400.0, -250.0), (1280.0, 860.0));
        let placed = window.within(&[MAIN], LEAST);
        assert_eq!(placed, at((0.0, 0.0), (1280.0, 860.0)));
        let below = at((300.0, 1110.0), (1280.0, 860.0));
        let placed = below.within(&[MAIN], LEAST);
        assert_eq!(placed, at((300.0, 257.0), (1280.0, 860.0)));
    }

    #[test]
    fn a_window_with_its_top_above_the_screen_comes_down() {
        let window = at((300.0, -200.0), (1280.0, 860.0));
        let placed = window.within(&[MAIN], LEAST);
        assert_eq!(placed, at((300.0, 0.0), (1280.0, 860.0)));
    }

    #[test]
    fn a_window_is_no_larger_than_a_screen_that_got_smaller() {
        let window = at((0.0, 0.0), (2500.0, 1400.0));
        let placed = window.within(&[MAIN], LEAST);
        assert_eq!(placed, at((0.0, 0.0), (1728.0, 1117.0)));
        let tiny = Rectangle::with_size(Size::new(640.0, 400.0));
        let placed = window.within(&[tiny], LEAST);
        assert_eq!(placed, at((0.0, 0.0), (720.0, 480.0)));
    }

    #[test]
    fn a_window_is_never_smaller_than_it_may_be() {
        let placed = at((50.0, 50.0), (10.0, 900.0)).within(&[MAIN], LEAST);
        assert_eq!(placed, at((50.0, 50.0), (720.0, 900.0)));
        let anywhere = Placement {
            position: None,
            ..at((0.0, 0.0), (10.0, 10.0))
        };
        assert_eq!(anywhere.within(&[], LEAST).size, (720.0, 480.0));
    }

    #[test]
    fn without_known_screens_the_system_places_the_window() {
        let placed = at((50.0, 50.0), (900.0, 700.0)).within(&[], LEAST);
        assert_eq!((placed.position, placed.size), (None, (900.0, 700.0)));
    }

    #[test]
    fn positions_count_in_pixels_except_on_macos() {
        let window = Placement {
            scale: 2.0,
            ..at((400.0, 200.0), (900.0, 700.0))
        };
        let expected = if cfg!(target_os = "macos") {
            Point::new(400.0, 200.0)
        } else {
            Point::new(200.0, 100.0)
        };
        assert_eq!(window.point(2.0), Some(expected));
        // The window is 900 points wide, which only fits at one pixel per
        // point.
        let screen = Rectangle::with_size(Size::new(1500.0, 1117.0));
        let placed = window.within(&[screen], LEAST);
        let width = if cfg!(target_os = "macos") {
            900.0
        } else {
            750.0
        };
        assert_eq!(placed.size.0, width);
    }

    #[test]
    fn a_minimized_window_and_nonsense_are_not_sound() {
        let window = at((100.0, 80.0), (1280.0, 860.0));
        assert!(window.is_sound());
        let away = Some((-32_000.0, -32_000.0));
        for wrong in [
            Placement {
                position: away,
                ..window
            },
            Placement {
                size: (0.0, 0.0),
                ..window
            },
            Placement {
                size: (f32::NAN, 800.0),
                ..window
            },
            Placement {
                size: (1e9, 800.0),
                ..window
            },
            Placement {
                scale: 0.0,
                ..window
            },
        ] {
            assert!(!wrong.is_sound(), "{wrong:?}");
        }
    }
}
