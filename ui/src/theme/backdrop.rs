//! What the whole window is painted on: one color, or a gradient that runs
//! once behind every pane.
//!
//! A design has no place for a gradient, and Canard has no use for its `info`
//! role, so the colors travel there. That way a widget finds them in the theme
//! it is drawn with, like any other color.

use std::f32::consts::PI;

use iced::Radians;
use iced::gradient::Linear;
use icedcn::core::Background;
use icedcn::{Color, Design};

use crate::Theme;

/// Which way a gradient runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// From the top left to the bottom right.
    Aslant,
    /// From the top to the bottom.
    Down,
}

impl Direction {
    /// The angle that a gradient in this direction is drawn at, in radians.
    pub(crate) fn angle(self) -> f32 {
        match self {
            Self::Aslant => 2.4,
            Self::Down => PI,
        }
    }
}

/// What lies between the window and the panes on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Veils {
    pub(super) sidebar: Color,
    /// What a conversation puts over the window.
    pub(super) page: Color,
}

/// Keep the colors of the window, and what the panes put over them.
pub(super) fn set(design: &mut Design, window: &[Color], direction: Direction, veils: Veils) {
    let first = window.first().copied().unwrap_or(veils.page);
    let last = window.last().copied().unwrap_or(first);
    design.info.base = first;
    design.info.foreground = middle(window);
    design.info.border = last;
    design.info.ring = veils.page;
    design.info.tint_text = veils.sidebar;
    // The role has no colors of a dark or a light theme that it could tell.
    design.info.is_dark = direction == Direction::Aslant;
}

/// The color halfway through a window.
pub(super) fn middle(window: &[Color]) -> Color {
    match window {
        [first, last] => mix(*first, *last, 0.5),
        _ => window[window.len() / 2],
    }
}

/// Paint the window.
pub(crate) fn window(theme: &Theme) -> Background {
    under(theme, Color::TRANSPARENT)
}

/// Paint the ground of a conversation.
pub(crate) fn page(theme: &Theme) -> Background {
    under(theme, theme.info.ring)
}

/// The colors that the ground of a conversation starts and ends with.
pub(super) fn page_ends(theme: &Theme) -> [Color; 2] {
    [theme.info.base, theme.info.border].map(|end| theme.info.ring.over(end))
}

/// Paint the ground of the channels.
pub(crate) fn sidebar(theme: &Theme) -> Background {
    under(theme, theme.info.tint_text)
}

/// The colors of the window under a veil, as one opaque layer that spans the
/// window.
fn under(theme: &Theme, veil: Color) -> Background {
    let role = &theme.info;
    let colors = [role.base, role.foreground, role.border].map(|color| veil.over(color));
    if colors.iter().all(|color| *color == colors[0]) {
        return colors[0].into();
    }
    let direction = if role.is_dark {
        Direction::Aslant
    } else {
        Direction::Down
    };
    paint(&colors, direction.angle())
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

/// Paint a square in the colors `from` and `to`, and its lower right corner in
/// another beyond a thin `line`. Part of the fill, they end where a round
/// corner does.
pub(crate) fn corner([from, to]: [Color; 2], line: Color, accent: Color) -> Background {
    /// How far the line is from the upper left corner, and how wide it is.
    const START: f32 = 0.6;
    const WIDTH: f32 = 0.04;
    /// Half of how far two colors blend, for a smooth edge.
    const BLEND: f32 = 0.011;

    let end = START + WIDTH;
    [
        (0.0, from),
        (START - BLEND, to),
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

/// The colors that a gradient of `window` passes through.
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

/// The color `part` of the way from `a` to `b`, as a gradient is drawn.
pub(super) fn mix(a: Color, b: Color, part: f32) -> Color {
    b.alpha(part).over(a)
}
