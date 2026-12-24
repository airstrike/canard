//! The themes that come with iced.
//!
//! Each is made from the six colors that iced has for it. Its ground is the
//! page, and everything around the page is a shade of that. Code has the colors
//! that the makers of each give to it, which iced doesn't know.
//!
//! `licenses/Themes.txt` names who made them.

use iced::Theme;
use iced::theme::Base as _;
use iced::theme::palette::Seed;
use icedcn::Color;

use super::look::{self, Look};
use super::{Entry, Mode, Scheme};
use crate::theme::code::{self, Swatches};

/// Keeps "Light" and "Dark" apart from Canard's own.
const PREFIX: &str = "classic-";

/// The names of all of them.
pub(super) fn entries(mode: Mode) -> Vec<Entry> {
    Theme::ALL
        .iter()
        .filter(|theme| look::mode(theme.seed().background) == mode)
        .map(entry)
        .collect()
}

/// Whether a theme with this id comes from here.
pub(super) fn is_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// The theme with this id.
pub(super) fn find(id: &str) -> Option<Scheme> {
    let theme = is_id(id).then(|| Theme::ALL.iter().find(|theme| entry(theme).id == id))??;
    let entry = entry(theme);
    let look = look(theme.seed(), swatches(&entry.id, theme.seed()));
    Some(entry.wearing(look))
}

/// The colors that its makers give to code. "Light" and "Dark" have none, and
/// take those of Canard's own.
fn swatches(id: &str, seed: Seed) -> Swatches {
    let published = id.strip_prefix(PREFIX).and_then(code::known);
    published.map_or_else(
        || {
            let mode = look::mode(seed.background);
            super::swatches(mode, super::muted(mode))
        },
        Swatches::Published,
    )
}

fn entry(theme: &'static Theme) -> Entry {
    let name = theme.name();
    let slug = name.to_lowercase().replace(' ', "-").replace('é', "e");
    Entry {
        id: format!("{PREFIX}{slug}").into(),
        name,
    }
}

fn look(seed: Seed, swatches: Swatches) -> Look {
    let [page, text, accent, success, warning, danger] = [
        seed.background,
        seed.text,
        seed.primary,
        seed.success,
        seed.warning,
        seed.danger,
    ]
    .map(Color::from_srgb);
    let mode = look::mode(seed.background);
    let shade = |step: f32| Color {
        l: (page.l + step).clamp(0.0, 1.0),
        ..page
    };
    let (sidebar, card, popover) = match mode {
        Mode::Light => (
            shade(-0.03),
            Color::WHITE.alpha(0.45).over(page),
            Color::WHITE.alpha(0.65).over(page),
        ),
        Mode::Dark => (shade(-0.03), shade(0.03), shade(0.05)),
    };
    // A ground can be darker than the accent of a dark theme by very little.
    let link = Color {
        l: match mode {
            Mode::Light => accent.l,
            Mode::Dark => accent.l.max(0.68),
        },
        ..accent
    };
    let muted = look::muted(text, page);
    Look {
        sidebar,
        page,
        card,
        popover,
        text,
        muted,
        accent,
        link,
        focus: link,
        success,
        warning,
        danger,
        // Sunk into the page.
        code: sidebar.alpha(0.6),
        swatches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_of_iced_is_here_under_its_name() {
        let names = [Mode::Light, Mode::Dark].map(|mode| {
            let entries = entries(mode).into_iter();
            entries.map(|entry| entry.name).collect::<Vec<_>>()
        });
        // One that is new in iced has to be looked at, and added here.
        assert_eq!(
            names[0],
            [
                "Light",
                "Solarized Light",
                "Gruvbox Light",
                "Catppuccin Latte",
                "Tokyo Night Light",
                "Kanagawa Lotus",
            ]
        );
        assert_eq!(
            names[1],
            [
                "Dark",
                "Dracula",
                "Nord",
                "Solarized Dark",
                "Gruvbox Dark",
                "Catppuccin Frappé",
                "Catppuccin Macchiato",
                "Catppuccin Mocha",
                "Tokyo Night",
                "Tokyo Night Storm",
                "Kanagawa Wave",
                "Kanagawa Dragon",
                "Moonfly",
                "Nightfly",
                "Oxocarbon",
                "Ferra",
            ]
        );
        assert_eq!(names.concat().len(), Theme::ALL.len());
    }

    #[test]
    fn code_has_the_colors_of_the_makers_of_each_theme() {
        for theme in Theme::ALL {
            let entry = entry(theme);
            let is_ours = matches!(entry.name, "Light" | "Dark");
            match find(&entry.id).unwrap().look.unwrap().swatches {
                Swatches::Plain { .. } => assert!(is_ours, "{}", entry.name),
                Swatches::Published(published) => assert_eq!(published.name, entry.name),
            }
        }
    }

    #[test]
    fn a_theme_has_the_ground_and_the_accent_of_iced() {
        for theme in Theme::ALL {
            let look = find(&entry(theme).id).unwrap().look.unwrap();
            assert_eq!(look.page, Color::from_srgb(theme.seed().background));
            assert_eq!(look.accent, Color::from_srgb(theme.seed().primary));
        }
    }

    #[test]
    fn ids_are_plain_words() {
        for mode in [Mode::Light, Mode::Dark] {
            for entry in entries(mode) {
                let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte == b'-';
                assert!(entry.id.bytes().all(is_plain), "{}", entry.id);
            }
        }
    }
}
