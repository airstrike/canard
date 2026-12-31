//! The background of the whole window: one color, or a single gradient that
//! spans the window behind all panes.
//!
//! An icedcn design can't hold a gradient, and Canard doesn't use its `info`
//! role. So the colors of the gradient are stored in that role, where widgets
//! can read them from the theme they are drawn with.

use std::f32::consts::PI;

use iced::Radians;
use iced::gradient::Linear;
use icedcn::core::Background;
use icedcn::{Color, Design};

use crate::Theme;

/// The direction of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// From the top left to the bottom right.
    Diagonal,
    /// From the top to the bottom.
    Down,
}

impl Direction {
    fn of(theme: &Theme) -> Self {
        if theme.info.is_dark {
            Self::Diagonal
        } else {
            Self::Down
        }
    }

    /// The angle to draw a gradient in this direction, in radians.
    pub(crate) fn angle(self) -> f32 {
        match self {
            Self::Diagonal => 2.4,
            Self::Down => PI,
        }
    }
}

/// The semi-transparent colors that the panes put over the window's background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Overlays {
    pub(super) sidebar: Color,
    /// The color over the window's background in a conversation.
    pub(super) page: Color,
}

/// Store the colors of the window's background and the `overlays` in the `info`
/// role.
pub(super) fn set(design: &mut Design, window: &[Color], direction: Direction, overlays: Overlays) {
    let first = window.first().copied().unwrap_or(overlays.page);
    let last = window.last().copied().unwrap_or(first);
    design.info.base = first;
    design.info.foreground = middle(window);
    design.info.border = last;
    design.info.ring = overlays.page;
    design.info.tint_text = overlays.sidebar;
    // Nothing else reads `is_dark` of this role, so it stores the direction.
    design.info.is_dark = direction == Direction::Diagonal;
}

/// The color in the middle of the window's gradient.
pub(crate) fn middle(window: &[Color]) -> Color {
    match window {
        [first, last] => mix(*first, *last, 0.5),
        _ => window[window.len() / 2],
    }
}

/// The background of the window.
pub(crate) fn window(theme: &Theme) -> Background {
    under(theme, Color::TRANSPARENT)
}

/// The tint over the window in a conversation.
pub(crate) fn page_overlay(theme: &Theme) -> Color {
    theme.info.ring
}

/// The first and the last color of the background of a conversation.
pub(super) fn page_ends(theme: &Theme) -> [Color; 2] {
    ends(theme, page_overlay(theme))
}

/// The first and the last color of the background of the sidebar.
pub(super) fn sidebar_ends(theme: &Theme) -> [Color; 2] {
    ends(theme, sidebar_overlay(theme))
}

fn ends(theme: &Theme, overlay: Color) -> [Color; 2] {
    [theme.info.base, theme.info.border].map(|end| overlay.over(end))
}

/// The surface just behind the composer. A vertical gradient ends here.
/// For a diagonal gradient, use the page's representative color.
pub(crate) fn page_bottom(theme: &Theme) -> Color {
    match Direction::of(theme) {
        Direction::Down => page_overlay(theme).over(theme.info.border),
        Direction::Diagonal => theme.neutral.base,
    }
}

/// The tint over the window behind the sidebar.
pub(crate) fn sidebar_overlay(theme: &Theme) -> Color {
    theme.info.tint_text
}

/// The window's background with `overlay` over it, as one opaque background that
/// spans the window.
pub(crate) fn under(theme: &Theme, overlay: Color) -> Background {
    let role = &theme.info;
    let colors = [role.base, role.foreground, role.border].map(|color| overlay.over(color));
    if colors.iter().all(|color| *color == colors[0]) {
        return colors[0].into();
    }
    paint(&colors, Direction::of(theme).angle())
}

/// A gradient of evenly spaced `colors`.
pub(crate) fn paint(colors: &[Color], angle: f32) -> Background {
    if let [color] = colors {
        return (*color).into();
    }
    let last = colors.len().saturating_sub(1).max(1) as f32;
    let gradient =
        colors
            .iter()
            .enumerate()
            .fold(Linear::new(Radians(angle)), |gradient, (index, color)| {
                gradient.add_stop(index as f32 / last, iced::Color::from(*color))
            });
    gradient.into()
}

/// A square whose lower right half is in the `accent` color, beyond a thin
/// `line`. The other half is transparent.
pub(crate) fn corner(line: Color, accent: Color) -> Background {
    /// Where the line starts along the gradient, and how wide it is.
    const START: f32 = 0.5;
    const WIDTH: f32 = 0.08;
    /// Half the width over which two colors blend, for a smooth edge.
    const BLEND: f32 = 0.025;

    let end = START + WIDTH;
    [
        (0.0, line.alpha(0.0)),
        (START - BLEND, line.alpha(0.0)),
        (START + BLEND, line),
        (end - BLEND, line),
        (end + BLEND, accent),
        (1.0, accent),
    ]
    .into_iter()
    .fold(Linear::new(Radians(0.75 * PI)), |paint, (at, color)| {
        paint.add_stop(at, iced::Color::from(color))
    })
    .into()
}

/// Sample colors along a gradient of `window`.
pub(super) fn points(window: &[Color]) -> Vec<Color> {
    const PARTS: u8 = 8;

    let mut points: Vec<Color> = window
        .windows(2)
        .flat_map(|pair| {
            (0..PARTS).map(|part| mix(pair[0], pair[1], f32::from(part) / f32::from(PARTS)))
        })
        .collect();
    points.extend(window.last());
    points
}

/// The color `part` of the way from `a` to `b`, blended like in a gradient.
pub(super) fn mix(a: Color, b: Color, part: f32) -> Color {
    b.alpha(part).over(a)
}
