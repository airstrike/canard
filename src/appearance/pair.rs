//! The two themes for a device in light mode and in dark mode.

use ui::theme::scheme::{self, Family, Mode, Scheme};

use super::custom;

/// A theme that can be selected.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// The built-in theme with this id.
    BuiltIn(String),
    /// The custom theme of this mode.
    Custom(Mode),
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
            Self::Custom(_) => Family::Canard,
        }
    }

    /// The colors of the theme. `None` if this version has no built-in theme with
    /// this id.
    pub fn scheme(&self, custom: &custom::Themes) -> Option<Scheme> {
        match self {
            Self::BuiltIn(id) => scheme::find(id),
            Self::Custom(mode) => Some(Scheme::from(custom.get(*mode))),
        }
    }

    /// The mode of the theme. `None` if this version has no built-in theme with
    /// this id.
    pub fn mode(&self) -> Option<Mode> {
        match self {
            Self::BuiltIn(id) => scheme::find(id).map(|scheme| scheme.mode),
            Self::Custom(mode) => Some(*mode),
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
    pub fn restore(light: Pick, dark: Pick) -> Self {
        let mut pair = Self::default();
        for (mode, pick) in [(Mode::Light, light), (Mode::Dark, dark)] {
            if pick.mode() == Some(mode) {
                pair.put(pick);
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
    pub fn put(&mut self, pick: Pick) {
        match pick.mode() {
            Some(Mode::Light) => self.light = pick,
            Some(Mode::Dark) => self.dark = pick,
            None => {}
        }
    }
}
