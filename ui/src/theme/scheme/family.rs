//! The built-in themes, in the order they are offered.

use std::borrow::Cow;
use std::sync::LazyLock;
use std::{iter, slice};

use super::colors::Colors;
use super::{CANARD, COLORFUL, DEFAULTS, Mode, Scheme, blood, classic, neutral, paper};

/// A group of themes by origin. Each family has its own tab in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Themes made for Canard.
    Canard,
    /// Well-known themes of editors and terminals.
    Classic,
}

/// The id and the name of a theme, available without computing its colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Identifies the theme in the saved settings.
    pub id: Cow<'static, str>,
    pub name: &'static str,
}

/// The themes of a family for one mode.
#[derive(Debug)]
pub struct Group {
    pub mode: Mode,
    pub schemes: Vec<Scheme>,
}

/// A theme with colors from elsewhere, which are only computed when it is used.
struct Borrowed {
    id: &'static str,
    name: &'static str,
    mode: Mode,
    colors: fn() -> Colors,
}

static BORROWED: [Borrowed; 6] = [
    Borrowed {
        id: "paper-light",
        name: "Paper Light",
        mode: Mode::Light,
        colors: paper::light,
    },
    Borrowed {
        id: "icedcn-light",
        name: "icedcn Light",
        mode: Mode::Light,
        colors: neutral::light,
    },
    Borrowed {
        id: "paper-dark",
        name: "Paper Dark",
        mode: Mode::Dark,
        colors: paper::dark,
    },
    Borrowed {
        id: "icedcn-dark",
        name: "icedcn Dark",
        mode: Mode::Dark,
        colors: neutral::dark,
    },
    Borrowed {
        id: "icedcn-darker",
        name: "icedcn Darker",
        mode: Mode::Dark,
        colors: neutral::darker,
    },
    Borrowed {
        id: "blood",
        name: "Blood",
        mode: Mode::Dark,
        colors: blood::dark,
    },
];

impl Borrowed {
    fn entry(&self) -> Entry {
        Entry {
            id: self.id.into(),
            name: self.name,
        }
    }
}

impl Family {
    pub const ALL: [Self; 2] = [Self::Canard, Self::Classic];

    /// The name of the family's tab.
    pub fn name(self) -> &'static str {
        match self {
            Self::Canard => "Canard",
            Self::Classic => "Classic",
        }
    }

    /// The family of the theme with this id.
    pub fn of(id: &str) -> Self {
        if classic::is_id(id) {
            Self::Classic
        } else {
            Self::Canard
        }
    }

    /// The entries of the themes, dark ones first. In each mode, themes with a
    /// colorful gradient come last, except for Canard's own.
    pub fn entries(self) -> [(Mode, Vec<Entry>); 2] {
        Mode::ALL.map(|mode| {
            let entries = match self {
                Self::Canard => {
                    let of = |schemes: &'static [Scheme]| {
                        let schemes = schemes.iter().filter(move |it| it.mode == mode);
                        schemes.map(Scheme::entry)
                    };
                    let borrowed = BORROWED.iter().filter(|it| it.mode == mode);
                    of(slice::from_ref(&CANARD))
                        .chain(of(&DEFAULTS))
                        .chain(borrowed.map(Borrowed::entry))
                        .chain(of(&COLORFUL))
                        .collect()
                }
                Self::Classic => classic::entries(mode),
            };
            (mode, entries)
        })
    }

    /// The themes, by mode. Their colors are computed when they are first
    /// shown.
    pub fn groups(self) -> &'static [Group; 2] {
        static CANARD: LazyLock<[Group; 2]> = LazyLock::new(|| groups(Family::Canard));
        static CLASSIC: LazyLock<[Group; 2]> = LazyLock::new(|| groups(Family::Classic));

        match self {
            Self::Canard => &CANARD,
            Self::Classic => &CLASSIC,
        }
    }

    /// The themes of both modes.
    pub fn schemes(self) -> impl Iterator<Item = &'static Scheme> {
        self.groups().iter().flat_map(|group| &group.schemes)
    }
}

impl Group {
    /// The heading of the group in the settings.
    pub fn name(&self) -> &'static str {
        match self.mode {
            Mode::Dark => "Dark Themes",
            Mode::Light => "Light Themes",
        }
    }
}

fn groups(family: Family) -> [Group; 2] {
    family.entries().map(|(mode, entries)| Group {
        mode,
        schemes: entries.iter().filter_map(|it| find(&it.id)).collect(),
    })
}

/// The current id for a saved one. A renamed theme has a new id, and a removed
/// one is replaced by the most similar theme.
pub fn latest(id: &str) -> &str {
    match id {
        "deep-water" => "canard",
        "kelp" => "juniper",
        _ => id,
    }
}

/// The built-in theme with this id.
pub fn find(id: &str) -> Option<Scheme> {
    let own = iter::once(&CANARD).chain(&DEFAULTS).chain(&COLORFUL);
    let own = own.into_iter().find(|it| it.id == id);
    let borrowed = || BORROWED.iter().find(|it| it.id == id);
    own.cloned()
        .or_else(|| borrowed().map(|it| it.entry().scheme((it.colors)())))
        .or_else(|| classic::find(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_an_id_of_its_own() {
        for family in Family::ALL {
            let names = family.entries().map(|(_, entries)| entries).concat();
            let schemes: Vec<&Scheme> = family.schemes().collect();
            assert_eq!(names.len(), schemes.len());
            for (entry, scheme) in names.iter().zip(schemes) {
                assert_eq!(*entry, scheme.entry());
                assert_eq!(find(&entry.id).as_ref(), Some(scheme));
                assert_eq!(Family::of(&entry.id), family);
            }
        }
    }

    #[test]
    fn a_theme_that_was_saved_under_an_old_id_is_still_there() {
        for id in ["deep-water", "kelp"] {
            assert_eq!(find(id), None);
            assert!(find(latest(id)).is_some_and(|it| it.mode == Mode::Dark));
        }
        for scheme in Family::ALL.into_iter().flat_map(Family::schemes) {
            assert_eq!(latest(&scheme.id), scheme.id);
        }
    }

    #[test]
    fn dark_themes_come_first_and_the_one_of_the_app_before_them() {
        for family in Family::ALL {
            let [dark, light] = family.groups();
            assert_eq!([dark.name(), light.name()], ["Dark Themes", "Light Themes"]);
            for group in [dark, light] {
                assert!(group.schemes.iter().all(|it| it.mode == group.mode));
            }
        }
        for theme in &BORROWED {
            assert_eq!((theme.colors)().mode(), theme.mode, "{}", theme.id);
        }
        let [dark, light] = Family::Canard.groups();
        assert_eq!(dark.schemes[0].id, "canard");
        // Themes that are defined with a gradient come after the others.
        for schemes in [&dark.schemes[1..], &light.schemes] {
            assert!(schemes.is_sorted_by_key(Scheme::is_gradient));
        }
    }
}
