//! The colors that a theme brings along from somewhere else.

use iced::theme::palette;
use icedcn::Color;

use super::Mode;

/// The colors of a theme that has more of its own than a window and an accent.
/// Text and code are only starting points: where they can't be read they get
/// lighter or darker, while the grounds stay as they are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::theme) struct Look {
    pub(super) sidebar: Color,
    pub(super) page: Color,
    /// Boxes on the page.
    pub(super) card: Color,
    /// Menus and dialogs.
    pub(super) popover: Color,
    pub(super) text: Color,
    pub(super) muted: Color,
    /// The main action, and what is chosen.
    pub(super) accent: Color,
    pub(super) link: Color,
    /// Around what has the focus.
    pub(super) focus: Color,
    pub(super) success: Color,
    pub(super) warning: Color,
    pub(super) danger: Color,
    /// Behind code.
    pub(super) code: Color,
    pub(super) comment: Color,
    /// Keywords, functions, types, strings and values.
    pub(super) syntax: [Color; 5],
    /// Macros and what else comes with a language, if not as functions.
    pub(super) support: Option<Color>,
    /// `self`, if not as other text.
    pub(super) receiver: Option<Color>,
}

impl Look {
    /// Whether it is light or dark, as iced tells it.
    pub(super) fn mode(&self) -> Mode {
        mode(self.page.into())
    }

    /// What washes and lines are made of: the text color, as strong in a theme
    /// with dim text as in any other.
    pub(super) fn ink(&self) -> Color {
        Color {
            l: match self.mode() {
                Mode::Light => self.text.l.min(0.25),
                Mode::Dark => self.text.l.max(0.95),
            },
            c: self.text.c.min(0.05),
            ..self.text
        }
    }

    /// The color of headings, a step beyond the text.
    pub(super) fn title(&self) -> Color {
        title(self.text, self.mode())
    }
}

/// The color of headings beside `text`, a step beyond it.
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

/// The color beside `text` for what stays in the background.
pub(super) fn muted(text: Color, page: Color) -> Color {
    page.alpha(0.38).over(text)
}

/// Whether a ground is that of a light or of a dark theme.
pub(super) fn mode(ground: iced::Color) -> Mode {
    if palette::is_dark(ground) {
        Mode::Dark
    } else {
        Mode::Light
    }
}

/// A color as it is written in the files of a theme: `0xRRGGBB`.
pub(super) fn rgb(number: u32) -> Color {
    Color::from_srgb(iced::Color::from_packed_rgb8(number))
}
