//! The themes that come with iced, and a few more well-known editor themes.
//!
//! Each is made from six colors. The background and the text are those of the
//! theme's authors, and the other four are those that iced uses. The surfaces
//! around the page are shades of the background. Code has the colors that the
//! authors published.
//!
//! `licenses/Themes.txt` lists the authors.

use iced::Theme;
use iced::theme::Base as _;
use icedcn::Color;

use super::colors::{self, Colors, rgb};
use super::{Entry, Mode, Scheme};
use crate::theme::code::{self, Swatches};

/// Prefix of the ids, so that "Light" and "Dark" don't clash with Canard's own.
const PREFIX: &str = "classic-";

/// The colors that a theme of this family is made from.
#[derive(Debug, Clone, Copy)]
struct Palette {
    name: &'static str,
    page: Color,
    text: Color,
    accent: Color,
    success: Color,
    warning: Color,
    danger: Color,
    swatches: Swatches,
}

/// A theme that iced doesn't have. Its authors use these colors for the same
/// purposes. Background and text come from its code colors.
struct Extra {
    /// The id of its code colors.
    id: &'static str,
    accent: u32,
    success: u32,
    warning: u32,
    danger: u32,
}

/// Listed after the Tokyo Night themes of iced.
const EXTRA: [Extra; 2] = [
    // The colors of its badges and progress bars, the green and the yellow of
    // its terminal, and its errors.
    Extra {
        id: "tokyo-night-ultra",
        accent: 0x3D59A1,
        success: 0x41A6B5,
        warning: 0xE0AF68,
        danger: 0xDB4B4B,
    },
    // The same, but the accent is the color of its main buttons.
    Extra {
        id: "tokyo-city",
        accent: 0x008B94,
        success: 0x8BD49C,
        warning: 0xEBBF83,
        danger: 0xE27E8D,
    },
];

/// All themes of this family, in the order that the settings list them in.
fn palettes() -> impl Iterator<Item = Palette> {
    Theme::ALL.iter().flat_map(|theme| {
        let extra: &[Extra] = match theme {
            Theme::TokyoNightLight => &EXTRA,
            _ => &[],
        };
        let extra = extra.iter().filter_map(Palette::of_makers);
        std::iter::once(Palette::of_iced(theme)).chain(extra)
    })
}

/// The ids and names of the themes for one mode.
pub(super) fn entries(mode: Mode) -> Vec<Entry> {
    palettes()
        .filter(|palette| palette.mode() == mode)
        .map(|palette| palette.entry())
        .collect()
}

/// Whether this is the id of a theme of this family.
pub(super) fn is_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// The theme with this id.
pub(super) fn find(id: &str) -> Option<Scheme> {
    let palette = is_id(id).then(|| palettes().find(|palette| palette.entry().id == id))??;
    Some(palette.entry().scheme(colors(palette)))
}

/// The name of a theme as it is used in its id.
fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-").replace('é', "e")
}

impl Palette {
    /// Background and text are those of the theme's authors, since iced changes
    /// them for some themes. "Light" and "Dark" are iced's own, and their code
    /// has Canard's default colors.
    fn of_iced(theme: &'static Theme) -> Self {
        let name = theme.name();
        let seed = theme.seed();
        let [page, text, accent, success, warning, danger] = [
            seed.background,
            seed.text,
            seed.primary,
            seed.success,
            seed.warning,
            seed.danger,
        ]
        .map(Color::from_srgb);
        let (page, text, swatches) = match code::known(&slug(name)) {
            Some(theme) => (theme.background(), theme.text(), Swatches::Published(theme)),
            None => {
                let mode = colors::mode(seed.background);
                (page, text, super::swatches(mode, super::muted(mode)))
            }
        };
        Self {
            name,
            page,
            text,
            accent,
            success,
            warning,
            danger,
            swatches,
        }
    }

    fn of_makers(extra: &Extra) -> Option<Self> {
        let theme = code::known(extra.id)?;
        Some(Self {
            name: theme.name,
            page: theme.background(),
            text: theme.text(),
            accent: rgb(extra.accent),
            success: rgb(extra.success),
            warning: rgb(extra.warning),
            danger: rgb(extra.danger),
            swatches: Swatches::Published(theme),
        })
    }

    fn mode(&self) -> Mode {
        colors::mode(self.page.into())
    }

    fn entry(&self) -> Entry {
        Entry {
            id: format!("{PREFIX}{}", slug(self.name)).into(),
            name: self.name,
        }
    }
}

fn colors(palette: Palette) -> Colors {
    let mode = palette.mode();
    let Palette {
        page,
        text,
        accent,
        success,
        warning,
        danger,
        swatches,
        ..
    } = palette;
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
    // In a dark theme the accent can be almost as dark as the background, so
    // links get lighter.
    let link = Color {
        l: match mode {
            Mode::Light => accent.l,
            Mode::Dark => accent.l.max(0.68),
        },
        ..accent
    };
    let muted = colors::muted(text, page);
    Colors {
        sidebar,
        page,
        card,
        popover,
        text,
        muted,
        accent,
        selection: None,
        link,
        focus: link,
        success,
        warning,
        danger,
        // Darker than the page.
        code: sidebar.alpha(0.6),
        swatches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_of_iced_and_two_more_are_here_by_name() {
        let names = [Mode::Light, Mode::Dark].map(|mode| {
            let entries = entries(mode).into_iter();
            entries.map(|entry| entry.name).collect::<Vec<_>>()
        });
        // If iced adds a theme, check how it looks and add it here.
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
                "Tokyo Night Ultra",
                "Tokyo City",
                "Kanagawa Wave",
                "Kanagawa Dragon",
                "Moonfly",
                "Nightfly",
                "Oxocarbon",
                "Ferra",
            ]
        );
        assert_eq!(names.concat().len(), Theme::ALL.len() + EXTRA.len());
    }

    #[test]
    fn code_has_the_colors_of_the_makers_of_each_theme() {
        for palette in palettes() {
            let is_ours = matches!(palette.name, "Light" | "Dark");
            match find(&palette.entry().id).unwrap().colors.unwrap().swatches {
                Swatches::Plain { .. } => assert!(is_ours, "{}", palette.name),
                Swatches::Published(published) => assert_eq!(published.name, palette.name),
            }
        }
    }

    #[test]
    fn a_theme_has_the_page_and_the_text_of_its_makers() {
        for palette in palettes() {
            let colors = find(&palette.entry().id).unwrap().colors.unwrap();
            let ground = match colors.swatches {
                Swatches::Published(theme) => (theme.background(), theme.text()),
                Swatches::Plain { .. } => (palette.page, palette.text),
            };
            assert_eq!((colors.page, colors.text), ground, "{}", palette.name);
        }
        let nord = find("classic-nord").unwrap().colors.unwrap();
        assert_eq!((nord.page, nord.text), (rgb(0x2E3440), rgb(0xD8DEE9)));
        for theme in [&Theme::Light, &Theme::Dark] {
            let palette = Palette::of_iced(theme);
            assert_eq!(palette.page, Color::from_srgb(theme.seed().background));
            assert_eq!(palette.text, Color::from_srgb(theme.seed().text));
        }
    }

    #[test]
    fn a_theme_of_iced_has_the_accent_it_has_there() {
        for theme in Theme::ALL {
            let id = Palette::of_iced(theme).entry().id;
            let colors = find(&id).unwrap().colors.unwrap();
            assert_eq!(colors.accent, Color::from_srgb(theme.seed().primary));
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
