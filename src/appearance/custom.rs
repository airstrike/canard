//! The two custom themes, a dark and a light one.

use ui::theme::scheme::{Custom, Mode};

/// The custom theme of each mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Themes {
    light: Custom,
    dark: Custom,
}

impl Default for Themes {
    fn default() -> Self {
        Self {
            light: Custom::new(Mode::Light),
            dark: Custom::new(Mode::Dark),
        }
    }
}

impl Themes {
    pub fn get(&self, mode: Mode) -> Custom {
        match mode {
            Mode::Light => self.light,
            Mode::Dark => self.dark,
        }
    }

    /// Replace the custom theme that has the mode of this one.
    pub fn put(&mut self, custom: Custom) {
        match custom.mode {
            Mode::Light => self.light = custom,
            Mode::Dark => self.dark = custom,
        }
    }
}
