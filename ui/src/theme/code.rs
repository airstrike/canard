//! The colors of code, which can come from another theme than the rest.

use icedcn::{Color, Design};

use super::contrast;
use super::scheme::{Mode, Tint};
use crate::Theme;

/// What code is made of, as far as it has colors of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Keywords,
    Functions,
    Types,
    Strings,
    Values,
    Comments,
    Background,
}

impl Part {
    pub const ALL: [Self; 7] = [
        Self::Keywords,
        Self::Functions,
        Self::Types,
        Self::Strings,
        Self::Values,
        Self::Comments,
        Self::Background,
    ];

    /// What it is called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Keywords => "Keywords",
            Self::Functions => "Functions",
            Self::Types => "Types",
            Self::Strings => "Strings",
            Self::Values => "Values",
            Self::Comments => "Comments",
            Self::Background => "Background",
        }
    }
}

/// A theme for code that is known from editors, with the colors that its
/// makers published.
#[derive(Debug)]
pub struct Published {
    /// Names it in saved settings.
    pub id: &'static str,
    pub name: &'static str,
    pub mode: Mode,
    background: u32,
    text: u32,
    /// In the order of [`Part`], up to the comments.
    inks: [u32; 6],
}

/// Read in the repositories of these themes in December 2026:
///
/// - Catppuccin: `catppuccin/palette`, as the style guide of
///   `catppuccin/catppuccin` assigns the colors
/// - Dracula: `dracula/visual-studio-code`, `src/dracula.yml`
/// - Gruvbox: `morhetz/gruvbox`, `colors/gruvbox.vim`
/// - Kanagawa: `rebelot/kanagawa.nvim`, `lua/kanagawa/{colors,themes}.lua`,
///   with its color of numbers for values
/// - Monokai: `microsoft/vscode`, `extensions/theme-monokai`
/// - Nord: `nordtheme/visual-studio-code`, with its color of numbers for values
/// - One: `atom/atom`, `packages/one-{dark,light}-syntax`, converted from HSL
/// - Solarized: `microsoft/vscode`, `extensions/theme-solarized-{dark,light}`,
///   with its color of numbers for values
/// - Tokyo Night: `folke/tokyonight.nvim`, the style `night`
pub static PUBLISHED: [Published; 14] = [
    Published {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        mode: Mode::Dark,
        background: 0x1E1E2E,
        text: 0xCDD6F4,
        inks: [0xCBA6F7, 0x89B4FA, 0xF9E2AF, 0xA6E3A1, 0xFAB387, 0x9399B2],
    },
    Published {
        id: "dracula",
        name: "Dracula",
        mode: Mode::Dark,
        background: 0x282A36,
        text: 0xF8F8F2,
        inks: [0xFF79C6, 0x50FA7B, 0x8BE9FD, 0xF1FA8C, 0xBD93F9, 0x6272A4],
    },
    Published {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        mode: Mode::Dark,
        background: 0x282828,
        text: 0xEBDBB2,
        inks: [0xFB4934, 0xB8BB26, 0xFABD2F, 0xB8BB26, 0xD3869B, 0x928374],
    },
    Published {
        id: "kanagawa-wave",
        name: "Kanagawa Wave",
        mode: Mode::Dark,
        background: 0x1F1F28,
        text: 0xDCD7BA,
        inks: [0x957FB8, 0x7E9CD8, 0x7AA89F, 0x98BB6C, 0xD27E99, 0x727169],
    },
    Published {
        id: "monokai",
        name: "Monokai",
        mode: Mode::Dark,
        background: 0x272822,
        text: 0xF8F8F2,
        inks: [0xF92672, 0xA6E22E, 0x66D9EF, 0xE6DB74, 0xAE81FF, 0x88846F],
    },
    Published {
        id: "nord",
        name: "Nord",
        mode: Mode::Dark,
        background: 0x2E3440,
        text: 0xD8DEE9,
        inks: [0x81A1C1, 0x88C0D0, 0x8FBCBB, 0xA3BE8C, 0xB48EAD, 0x616E88],
    },
    Published {
        id: "one-dark",
        name: "One Dark",
        mode: Mode::Dark,
        background: 0x282C34,
        text: 0xABB2BF,
        inks: [0xC678DD, 0x61AFEF, 0xE5C07B, 0x98C379, 0xD19A66, 0x5C6370],
    },
    Published {
        id: "solarized-dark",
        name: "Solarized Dark",
        mode: Mode::Dark,
        background: 0x002B36,
        text: 0x839496,
        inks: [0x859900, 0x268BD2, 0xCB4B16, 0x2AA198, 0xD33682, 0x586E75],
    },
    Published {
        id: "tokyo-night",
        name: "Tokyo Night",
        mode: Mode::Dark,
        background: 0x1A1B26,
        text: 0xC0CAF5,
        inks: [0x9D7CD8, 0x7AA2F7, 0x2AC3DE, 0x9ECE6A, 0xFF9E64, 0x565F89],
    },
    Published {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        mode: Mode::Light,
        background: 0xEFF1F5,
        text: 0x4C4F69,
        inks: [0x8839EF, 0x1E66F5, 0xDF8E1D, 0x40A02B, 0xFE640B, 0x7C7F93],
    },
    Published {
        id: "gruvbox-light",
        name: "Gruvbox Light",
        mode: Mode::Light,
        background: 0xFBF1C7,
        text: 0x3C3836,
        inks: [0x9D0006, 0x79740E, 0xB57614, 0x79740E, 0x8F3F71, 0x928374],
    },
    Published {
        id: "kanagawa-lotus",
        name: "Kanagawa Lotus",
        mode: Mode::Light,
        background: 0xF2ECBC,
        text: 0x545464,
        inks: [0x624C83, 0x4D699B, 0x597B75, 0x6F894E, 0xB35B79, 0x8A8980],
    },
    Published {
        id: "one-light",
        name: "One Light",
        mode: Mode::Light,
        background: 0xFAFAFA,
        text: 0x383A42,
        inks: [0xA626A4, 0x4078F2, 0xCB7701, 0x50A14F, 0xB76B01, 0xA0A1A7],
    },
    Published {
        id: "solarized-light",
        name: "Solarized Light",
        mode: Mode::Light,
        background: 0xFDF6E3,
        text: 0x657B83,
        inks: [0x859900, 0x268BD2, 0xCB4B16, 0x2AA198, 0xD33682, 0x93A1A1],
    },
];

/// The published theme with this id.
pub fn find(id: &str) -> Option<&'static Published> {
    PUBLISHED.iter().find(|it| it.id == id)
}

/// Colors of one's own for code. What is not chosen goes with the theme of the
/// app.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Custom {
    /// In the order of [`Part`].
    parts: [Option<Tint>; 7],
}

impl Custom {
    /// The color that was chosen for a part.
    pub fn get(&self, part: Part) -> Option<Tint> {
        self.parts[part as usize]
    }

    /// Choose the color of a part, or have it go with the theme again.
    pub fn set(&mut self, part: Part, tint: Option<Tint>) {
        self.parts[part as usize] = tint;
    }
}

impl From<&Published> for Custom {
    /// Go on from the colors of a published theme.
    fn from(theme: &Published) -> Self {
        let [keywords, functions, types, strings, values, comments] = theme.inks;
        let numbers = [
            keywords,
            functions,
            types,
            strings,
            values,
            comments,
            theme.background,
        ];
        Self {
            parts: numbers.map(|number| Some(Tint::of(rgb(number)))),
        }
    }
}

/// The colors of code that go with a theme.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inks {
    /// In the order of [`Part`].
    pub(super) parts: [Color; 6],
    /// Macros, which otherwise have the color of functions.
    pub(super) support: Option<Color>,
    /// `self`, which otherwise has the color of text.
    pub(super) receiver: Option<Color>,
}

/// The colors that code has apart from the theme around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    background: Option<Color>,
    text: Option<Color>,
    inks: [Option<Color>; 6],
    /// What an ink needs against the background.
    needed: f32,
}

impl Colors {
    /// None of its own.
    pub const NONE: Self = Self {
        background: None,
        text: None,
        inks: [None; 6],
        needed: contrast::TEXT,
    };

    /// Put them into a design that is ready but for the colors of code: its
    /// `code` role has those that go with the theme. `usual` are its inks, and
    /// `page` is what code lies on.
    ///
    /// The role has more places than it needs, so comments go into its
    /// `tint_text`, and what is wrong into its `ring`. Then it is full, and
    /// two more go where nothing draws them: macros into the `ring` of the
    /// sidebar, and `self` into the one of `popover`, clear if it is like text.
    pub(super) fn apply(&self, design: &mut Design, usual: Inks, page: &[Color], mode: Mode) {
        let mut mode = mode;
        let grounds: Vec<Color> = match self.background {
            Some(background) => {
                mode = if contrast::ratio(Color::WHITE, background)
                    >= contrast::ratio(Color::BLACK, background)
                {
                    Mode::Dark
                } else {
                    Mode::Light
                };
                let text = self.text.unwrap_or(design.code.foreground);
                let read =
                    |grounds: &[Color]| contrast::readable(text, grounds, mode, contrast::TEXT);
                // Code within a line lies on the color of the edge.
                let edge = read(&[background]).alpha(0.1).over(background);
                design.code.base = background;
                design.code.foreground = read(&[background, edge]);
                design.code.border = edge;
                vec![background]
            }
            None => {
                let wash = design.code.base;
                page.iter().map(|under| wash.over(*under)).collect()
            }
        };
        let Inks {
            parts: mut inks,
            support,
            receiver,
        } = usual;
        for (ink, own) in inks.iter_mut().zip(self.inks) {
            let needed = own.map_or(contrast::TEXT, |_| self.needed);
            *ink = contrast::readable(own.unwrap_or(*ink), &grounds, mode, needed);
        }
        let [keywords, functions, types, strings, values, comments] = inks;
        design.chart = [keywords, functions, types, strings, values];
        design.code.tint_text = comments;
        // Whoever chooses a color for functions means these too.
        let support = support.filter(|_| self.inks[Part::Functions as usize].is_none());
        design.sidebar.ring = support.map_or(functions, |ink| {
            contrast::readable(ink, &grounds, mode, contrast::TEXT)
        });
        // It would stand out from the colors of another theme.
        let is_own = self.background.is_some() || self.inks.iter().any(Option::is_some);
        design.popover.ring = receiver
            .filter(|_| !is_own)
            .map_or(Color::TRANSPARENT, |ink| {
                contrast::readable(ink, &grounds, mode, contrast::TEXT)
            });
        design.code.ring =
            contrast::readable(design.destructive.tint_text, &grounds, mode, contrast::TEXT);
    }
}

impl From<&Published> for Colors {
    /// They stay as they are, but for the few that can hardly be seen.
    fn from(theme: &Published) -> Self {
        Self {
            background: Some(rgb(theme.background)),
            text: Some(rgb(theme.text)),
            inks: theme.inks.map(|number| Some(rgb(number))),
            needed: SEEN,
        }
    }
}

impl From<Custom> for Colors {
    fn from(custom: Custom) -> Self {
        let [inks @ .., background] = custom.parts.map(|tint| tint.map(Tint::color));
        Self {
            background,
            text: None,
            inks,
            needed: contrast::TEXT,
        }
    }
}

/// What the inks of a published theme need. Some of them ask for less than
/// other text, above all for comments.
pub(super) const SEEN: f32 = 3.0;

/// The color that a part has in this theme.
pub fn tint(theme: &Theme, part: Part) -> Tint {
    let [keywords, functions, types, strings, values] = theme.chart;
    Tint::of(match part {
        Part::Keywords => keywords,
        Part::Functions => functions,
        Part::Types => types,
        Part::Strings => strings,
        Part::Values => values,
        Part::Comments => theme.code.tint_text,
        Part::Background => theme.code.base.over(theme.neutral.base),
    })
}

fn rgb(number: u32) -> Color {
    Color::from_srgb(iced::Color::from_packed_rgb8(number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;
    use crate::theme::palette::syntax;
    use crate::theme::scheme::{self, Family};
    use iced::Code;

    fn dressed(scheme: &Scheme, colors: impl Into<Colors>) -> Theme {
        Theme::from(&scheme.clone().with_code(colors.into()))
    }

    /// Every ink with what is behind it, and what it needs.
    fn check(theme: &Theme, page: &[Color], needed: f32) {
        let code = &theme.code;
        let on = |fill: Color| -> Vec<Color> { page.iter().map(|page| fill.over(*page)).collect() };
        let inks = [code.tint_text, theme.sidebar.ring];
        for ink in theme.chart.into_iter().chain(inks) {
            assert!(contrast::worst(ink, &on(code.base)) >= needed);
        }
        for ground in [code.base, code.border] {
            assert!(contrast::worst(code.foreground, &on(ground)) >= contrast::TEXT);
        }
        assert!(contrast::worst(code.ring, &on(code.base)) >= contrast::TEXT);
    }

    #[test]
    fn code_can_be_read_in_every_mix_of_themes() {
        for scheme in Family::ALL.into_iter().flat_map(Family::schemes) {
            for scheme in [
                scheme.clone().with_gradient(false),
                scheme.clone().with_gradient(true),
            ] {
                let page = scheme.grounds().page;
                for published in &PUBLISHED {
                    check(&dressed(&scheme, published), &page, SEEN);
                    check(
                        &dressed(&scheme, Custom::from(published)),
                        &page,
                        contrast::TEXT,
                    );
                }
                for part in Part::ALL {
                    for lightness in [0.0, 0.5, 1.0] {
                        let mut custom = Custom::default();
                        custom.set(part, Some(Tint::new(30.0, 0.7, lightness)));
                        check(&dressed(&scheme, custom), &page, contrast::TEXT);
                    }
                }
            }
        }
    }

    #[test]
    fn code_on_paper_has_the_colors_of_paper() {
        let paper = scheme::find("paper-light").unwrap();
        for has_gradient in [false, true] {
            let theme = Theme::from(&paper.clone().with_gradient(has_gradient));
            for (code, wanted) in [
                (Code::Keyword, 0x5a5751),
                (Code::Function, 0x1e5fa8),
                (Code::Type, 0x2b2620),
                (Code::String, 0x216609),
                (Code::Constant, 0xa55000),
                (Code::Support, 0x5c21a5),
                (Code::Comment, 0x6a6760),
            ] {
                assert_eq!(syntax(&theme, code), Some(rgb(wanted)), "{code:?}");
            }
        }
    }

    #[test]
    fn only_a_few_themes_have_a_color_for_self() {
        use crate::theme::receiver;

        let having = [
            "paper-light",
            "paper-dark",
            "icedcn-light",
            "icedcn-dark",
            "icedcn-darker",
        ];
        for scheme in Family::ALL.into_iter().flat_map(Family::schemes) {
            for has_gradient in [false, true] {
                let scheme = scheme.clone().with_gradient(has_gradient);
                let theme = Theme::from(&scheme);
                let ink = receiver(&theme);
                assert_eq!(
                    ink.is_some(),
                    having.contains(&&*scheme.id),
                    "{}",
                    scheme.id
                );
                if let Some(ink) = ink {
                    let page = scheme.grounds().page;
                    let code: Vec<Color> =
                        page.iter().map(|it| theme.code.base.over(*it)).collect();
                    assert!(contrast::worst(ink, &code) >= contrast::TEXT);
                }
            }
            let mut custom = Custom::default();
            custom.set(Part::Strings, Some(Tint::new(30.0, 0.7, 0.4)));
            assert!(receiver(&dressed(scheme, custom)).is_none());
            assert!(receiver(&dressed(scheme, &PUBLISHED[0])).is_none());
        }
    }

    #[test]
    fn macros_have_the_color_of_functions_unless_a_theme_says_otherwise() {
        let is_same = |theme: &Theme| {
            let [support, function] = [Code::Support, Code::Function];
            syntax(theme, support) == syntax(theme, function)
        };
        for scheme in Family::ALL.into_iter().flat_map(Family::schemes) {
            assert_eq!(is_same(&Theme::from(scheme)), scheme.id != "paper-light");
            for published in &PUBLISHED {
                assert!(is_same(&dressed(scheme, published)));
                assert!(is_same(&dressed(scheme, Custom::from(published))));
            }
            let mut custom = Custom::default();
            custom.set(Part::Functions, Some(Tint::new(30.0, 0.7, 0.4)));
            assert!(is_same(&dressed(scheme, custom)));
        }
    }

    #[test]
    fn a_published_theme_keeps_its_colors_in_any_other() {
        let dracula = find("dracula").unwrap();
        for id in ["canard", "light", "classic-nord"] {
            let theme = dressed(&scheme::find(id).unwrap(), dracula);
            assert_eq!(theme.code.base, rgb(0x282A36));
            assert_eq!(theme.code.foreground, rgb(0xF8F8F2));
            let inks = [0xFF79C6, 0x50FA7B, 0x8BE9FD, 0xF1FA8C, 0xBD93F9];
            assert_eq!(theme.chart, inks.map(rgb));
        }
    }

    #[test]
    fn only_what_is_chosen_leaves_the_theme() {
        let ash = scheme::ASH;
        let plain = Theme::from(&ash);
        assert!(dressed(&ash, Custom::default()).design() == plain.design());
        let mut custom = Custom::default();
        custom.set(Part::Strings, Some(Tint::new(30.0, 0.7, 0.8)));
        let theme = dressed(&ash, custom);
        assert_ne!(theme.chart[3], plain.chart[3]);
        assert_eq!(theme.chart[0], plain.chart[0]);
        assert_eq!(theme.code.base, plain.code.base);
    }

    #[test]
    fn every_published_theme_is_of_the_mode_of_its_background() {
        for theme in &PUBLISHED {
            let is_dark = rgb(theme.background).l < 0.5;
            assert_eq!(is_dark, theme.mode == Mode::Dark, "{}", theme.name);
            assert!(std::ptr::eq(find(theme.id).unwrap(), theme));
        }
    }
}
