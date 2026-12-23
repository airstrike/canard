//! Sliders.

use iced::{Background, Color};
use icedcn::widget::slider::{Catalog, HandleShape, Status, Style};

use crate::Theme;

/// How thick the strip of colors under a slider is.
pub(crate) const RAIL: f32 = 8.0;

/// A handle alone, over a strip of the colors it chooses from.
pub fn over_colors(theme: &Theme, status: Status) -> Style {
    let mut style = Catalog::style(theme, &<Theme as Catalog>::default(), status);
    let clear = Background::Color(Color::TRANSPARENT);
    style.rail.backgrounds = (clear.clone(), clear);
    style.handle.shape = HandleShape::Circle { radius: 8.0 };
    style.handle.background = Background::Color(Color::WHITE);
    style.handle.border_width = 1.0;
    style.handle.border_color = Color::BLACK.scale_alpha(0.4);
    style
}
