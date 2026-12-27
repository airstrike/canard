//! The colors of a theme that is copied from elsewhere.

use iced::theme::palette;
use icedcn::Color;

use super::Mode;
use crate::theme::code::Swatches;

/// The colors of a theme that defines more than its window and its accent. Text
/// and code colors that aren't readable get lighter or darker. The backgrounds
/// stay as they are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::theme) struct Colors {
    pub(super) sidebar: Color,
    pub(super) page: Color,
    /// The background of cards on the page.
    pub(super) card: Color,
    /// Menus and dialogs.
    pub(super) popover: Color,
    pub(super) text: Color,
    pub(super) muted: Color,
    /// The background of the main button, and the color of selected things.
    pub(super) accent: Color,
    /// The overlay on a selected row or search match, if the theme specifies one.
    pub(super) selection: Option<Color>,
    pub(super) link: Color,
    /// The border of a focused control.
    pub(super) focus: Color,
    pub(super) success: Color,
    pub(super) warning: Color,
    pub(super) danger: Color,
    /// The background of code.
    pub(super) code: Color,
    /// The colors of the words in code.
    pub(super) swatches: Swatches,
}

impl Colors {
    /// Whether the theme is light or dark, by the same rule as in iced.
    pub(super) fn mode(&self) -> Mode {
        mode(self.page.into())
    }

    /// The color that overlays and borders are mixed from. It is the text
    /// color, but in a theme with dim text it is as strong as in any other.
    pub(super) fn overlay(&self) -> Color {
        Color {
            l: match self.mode() {
                Mode::Light => self.text.l.min(0.25),
                Mode::Dark => self.text.l.max(0.95),
            },
            c: self.text.c.min(0.05),
            ..self.text
        }
    }

    /// The color of headings: the text color with more contrast.
    pub(super) fn title(&self) -> Color {
        title(self.text, self.mode())
    }
}

/// The color of headings that goes with `text`, with more contrast.
pub(super) fn title(text: Color, mode: Mode) -> Color {
    let end = match mode {
        Mode::Light => Color::BLACK,
        Mode::Dark => Color::WHITE,
    };
    Color {
        l: text.l.midpoint(end.l),
        c: text.c / 2.0,
        ..text
    }
}

/// The color of muted text that goes with `text` on `page`.
pub(super) fn muted(text: Color, page: Color) -> Color {
    page.alpha(0.38).over(text)
}

/// Whether a background belongs to a light or a dark theme.
pub(super) fn mode(ground: iced::Color) -> Mode {
    if palette::is_dark(ground) {
        Mode::Dark
    } else {
        Mode::Light
    }
}

/// Parse a color as theme files write it: `0xRRGGBB`.
pub(super) fn rgb(number: u32) -> Color {
    Color::from_srgb(iced::Color::from_packed_rgb8(number))
}
