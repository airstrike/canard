//! The two themes for a device in light mode and in dark mode.

use ui::theme::scheme::{self, Custom, Family, Mode, Scheme};

/// A theme that can be selected.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// The built-in theme with this id.
    BuiltIn(String),
    /// The custom theme.
    Custom,
}

impl From<&Scheme> for Pick {
    /// Select a built-in theme.
    fn from(scheme: &Scheme) -> Self {
        Self::BuiltIn(scheme.id.to_string())
    }
}

impl Pick {
    /// The group that the theme is listed under in the settings.
    pub fn family(&self) -> Family {
        match self {
            Self::BuiltIn(id) => Family::of(id),
            Self::Custom => Family::Canard,
        }
    }

    /// The colors of the theme, where `own` is the custom theme. `None` if this
    /// version has no built-in theme with this id.
    pub fn scheme(&self, own: Custom) -> Option<Scheme> {
        match self {
            Self::BuiltIn(id) => scheme::find(id),
            Self::Custom => Some(Scheme::from(own)),
        }
    }
}

/// The theme for light mode and the one for dark mode. The fields are private,
/// and can only be set in a way that checks that each theme has the right mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    light: Pick,
    dark: Pick,
}

impl Default for Pair {
    fn default() -> Self {
        Self {
            light: Pick::from(&scheme::device(Mode::Light)),
            dark: Pick::from(&scheme::device(Mode::Dark)),
        }
    }
}

impl Pair {
    /// Restore a saved pair. A theme that is not known or has the wrong mode is
    /// replaced with the default.
    pub fn restore(light: Pick, dark: Pick, own: Custom) -> Self {
        let mut pair = Self::default();
        for (mode, pick) in [(Mode::Light, light), (Mode::Dark, dark)] {
            if pick.scheme(own).is_some_and(|scheme| scheme.mode == mode) {
                pair.put(pick, own);
            }
        }
        pair
    }

    /// The theme for this mode of the device.
    pub fn get(&self, mode: Mode) -> &Pick {
        match mode {
            Mode::Light => &self.light,
            Mode::Dark => &self.dark,
        }
    }

    /// Set a theme for its own mode. Does nothing if the theme is not known.
    pub fn put(&mut self, pick: Pick, own: Custom) {
        if let Some(scheme) = pick.scheme(own) {
            *self.slot(scheme.mode) = pick;
        }
    }

    /// Replace the custom theme with the default in the mode that it no longer
    /// has.
    pub fn follow(&mut self, own: Custom) {
        let other = match own.mode {
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Light,
        };
        if *self.get(other) == Pick::Custom {
            *self.slot(other) = Pick::from(&scheme::device(other));
        }
    }

    fn slot(&mut self, mode: Mode) -> &mut Pick {
        match mode {
            Mode::Light => &mut self.light,
            Mode::Dark => &mut self.dark,
        }
    }
}
