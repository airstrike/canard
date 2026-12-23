//! The themes that the app switches between along with the device.

use ui::theme::scheme::{self, Custom, Family, Mode, Scheme};

/// One theme.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// The built-in theme with this id.
    BuiltIn(String),
    /// The theme of one's own.
    Custom,
}

impl From<&Scheme> for Pick {
    /// Pick a theme that is built in.
    fn from(scheme: &Scheme) -> Self {
        Self::BuiltIn(scheme.id.to_string())
    }
}

impl Pick {
    /// Where it is offered.
    pub fn family(&self) -> Family {
        match self {
            Self::BuiltIn(id) => Family::of(id),
            Self::Custom => Family::Canard,
        }
    }

    /// What it looks like, given one's `own` theme. `None` if this version
    /// has no theme with its id.
    pub fn scheme(&self, own: Custom) -> Option<Scheme> {
        match self {
            Self::BuiltIn(id) => scheme::find(id),
            Self::Custom => Some(Scheme::from(own)),
        }
    }
}

/// A light and a dark theme. Each is of its own mode, which holds because
/// they can only be set along with what tells their mode.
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
    /// Bring back a pair that was saved. A theme that is not known or of the
    /// wrong mode gives way to the default.
    pub fn restore(light: Pick, dark: Pick, own: Custom) -> Self {
        let mut pair = Self::default();
        for (mode, pick) in [(Mode::Light, light), (Mode::Dark, dark)] {
            if pick.scheme(own).is_some_and(|scheme| scheme.mode == mode) {
                pair.put(pick, own);
            }
        }
        pair
    }

    /// The theme for a device that is set to `mode`.
    pub fn get(&self, mode: Mode) -> &Pick {
        match mode {
            Mode::Light => &self.light,
            Mode::Dark => &self.dark,
        }
    }

    /// Make a theme the one of its mode. One that is not known changes
    /// nothing.
    pub fn put(&mut self, pick: Pick, own: Custom) {
        if let Some(scheme) = pick.scheme(own) {
            *self.slot(scheme.mode) = pick;
        }
    }

    /// Take one's own theme out where it is not of the mode it has now.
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
