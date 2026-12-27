//! The themes, each a short description that [`Scheme::design`] turns into
//! every color the app uses. Adding one with a colorful gradient is a line in
//! [`COLORFUL`], and one with colors from elsewhere is a [`Colors`]. All of them
//! can be shown with a gradient or without.

mod blood;
mod classic;
mod colors;
mod family;
mod neutral;
mod paper;

use std::borrow::Cow;
use std::sync::LazyLock;

use icedcn::core::oklch_alpha;
use icedcn::{Color, Controls, Design, Palette, Radii, oklch};

use super::backdrop::{self, Direction, Overlays};
use super::code::{self, Swatches};
use super::{RADIUS, contrast};
use crate::Theme;

use colors::Colors;

pub use super::tint::Tint;
pub use family::{Entry, Family, Group, find, latest};

/// The opacity of the text color in the background of a hovered menu item.
pub(super) const HOVER: f32 = 0.08;

/// The minimum contrast of message text with its background.
const BODY: f32 = 7.0;
/// The minimum contrast of a dot or a bar with its background.
const MARK: f32 = 2.5;

/// Whether a theme is light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Light,
    #[default]
    Dark,
}

impl Mode {
    /// Both modes, in the order that the settings list them in.
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];
}

/// The short description of a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Scheme {
    /// Identifies the theme in the saved settings.
    pub id: Cow<'static, str>,
    pub name: &'static str,
    pub mode: Mode,
    /// The color of the whole window, or the stops of its gradient.
    window: Cow<'static, [Color]>,
    direction: Direction,
    overlays: Overlays,
    accent: Color,
    marks: Marks,
    code: code::Colors,
    /// More colors, for a theme that is copied from elsewhere.
    colors: Option<Colors>,
}

/// The text and status colors of a custom theme. `None` uses the default.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Marks {
    text: Option<Color>,
    success: Option<Color>,
    warning: Option<Color>,
    danger: Option<Color>,
}

impl Marks {
    const NONE: Self = Self {
        text: None,
        success: None,
        warning: None,
        danger: None,
    };
}

/// The default status colors.
const GREEN: Color = oklch(0.633, 0.137, 149.0);
const YELLOW: Color = oklch(0.755, 0.139, 74.0);
const RED: Color = oklch(0.56, 0.2, 24.5);

fn text(mode: Mode) -> Color {
    match mode {
        Mode::Dark => oklch(0.964, 0.003, 264.5),
        Mode::Light => oklch(0.3, 0.012, 283.0),
    }
}

/// The default color of muted text.
fn muted(mode: Mode) -> Color {
    match mode {
        Mode::Dark => oklch(0.65, 0.013, 283.0),
        Mode::Light => oklch(0.5, 0.015, 283.0),
    }
}

/// The default colors of code: keywords, functions, types, strings, values, and
/// `comments`, which have the color of muted text.
fn swatches(mode: Mode, comments: Color) -> Swatches {
    let [keywords, functions, types, strings, values] = match mode {
        Mode::Dark => [
            oklch(0.727, 0.166, 23.0),
            oklch(0.809, 0.127, 307.0),
            oklch(0.81, 0.13, 66.0),
            oklch(0.862, 0.08, 243.0),
            oklch(0.785, 0.113, 249.0),
        ],
        Mode::Light => [
            oklch(0.52, 0.2, 23.0),
            oklch(0.5, 0.2, 300.0),
            oklch(0.5, 0.13, 50.0),
            oklch(0.47, 0.11, 200.0),
            oklch(0.48, 0.16, 258.0),
        ],
    };
    Swatches::Plain {
        parts: [keywords, functions, types, strings, values, comments],
        macros: None,
        receiver: None,
    }
}

impl Entry {
    /// Build the scheme of this entry from its colors.
    fn scheme(self, colors: Colors) -> Scheme {
        Scheme {
            id: self.id,
            name: self.name,
            mode: colors.mode(),
            window: vec![colors.sidebar].into(),
            direction: Direction::Diagonal,
            overlays: Overlays {
                sidebar: Color::TRANSPARENT,
                page: colors.page,
            },
            accent: colors.accent,
            marks: Marks::NONE,
            code: code::Colors::NONE,
            colors: Some(colors),
        }
    }
}

/// Generate a gradient that gets darker from the top to the bottom, like that
/// of [`CANARD`], and the overlays over it. `ground` is the color of the window
/// without a gradient. In the middle of the gradient the page keeps the color
/// `page`.
fn blend(ground: Color, page: Color, mode: Mode) -> (Vec<Color>, Overlays) {
    /// The size of the gradient's steps in a light window, relative to a dark
    /// one. Steps are easier to see in a light window, and the names on it need
    /// a light background.
    const LIGHT_STEP: f32 = 0.45;
    /// How much lighter the middle of a light window gets, also for the names
    /// on it.
    const LIGHTER: f32 = 0.017;
    /// The maximum lightness at the top of a dark window, for the names on it.
    const TOP: f32 = 0.413;

    let (middle, overlays, step, top) = match mode {
        Mode::Dark => (
            background(DEEP_OVERLAYS.page, page),
            DEEP_OVERLAYS,
            1.0,
            TOP,
        ),
        Mode::Light => {
            let middle = Color {
                l: (ground.l + LIGHTER).min(1.0),
                ..ground
            };
            let overlay = overlay(middle, page);
            let part = DEEP_OVERLAYS.sidebar.a / DEEP_OVERLAYS.page.a;
            let overlays = Overlays {
                sidebar: overlay.alpha(overlay.a * part),
                page: overlay,
            };
            (middle, overlays, LIGHT_STEP, 1.0)
        }
    };
    let model = backdrop::middle(&CANARD.window);
    let shade = |end: &Color| Color {
        l: (middle.l + (end.l - model.l) * step).clamp(0.0, top),
        c: middle.c * (1.0 + (end.c / model.c - 1.0) * step),
        h: middle.h + (end.h - model.h) * step,
        ..middle
    };
    (CANARD.window.iter().map(shade).collect(), overlays)
}

/// The semi-transparent color that turns `ground` into `page`. Its opacity is
/// as low as possible, so it is higher for a page that differs much from the
/// window, such as a white one.
fn overlay(ground: Color, page: Color) -> Color {
    const STRENGTHS: [f32; 6] = [0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
    /// How much the lightness of the page may differ from the intended one.
    const NEAR: f32 = 0.025;

    STRENGTHS
        .into_iter()
        .map(|strength| {
            let [from, to] = [ground, page].map(iced::Color::from);
            let part = |from: f32, to: f32| (from + (to - from) / strength).clamp(0.0, 1.0);
            let [r, g, b] = [part(from.r, to.r), part(from.g, to.g), part(from.b, to.b)];
            Color::from_srgb(iced::Color::from_rgb(r, g, b)).alpha(strength)
        })
        .find(|overlay| (overlay.over(ground).l - page.l).abs() < NEAR)
        .unwrap_or(page.alpha(0.8))
}

/// The color that looks like `page` with `overlay` over it.
fn background(overlay: Color, page: Color) -> Color {
    let part =
        |page: f32, over: f32| ((page - overlay.a * over) / (1.0 - overlay.a)).clamp(0.0, 1.0);
    let [page, over] = [page, overlay.alpha(1.0)].map(iced::Color::from);
    Color::from_srgb(iced::Color::from_rgb(
        part(page.r, over.r),
        part(page.g, over.g),
        part(page.b, over.b),
    ))
}

/// The colors that the user picks for a custom theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Custom {
    /// Never changes. The lightness of the window colors is limited to what
    /// fits it.
    pub mode: Mode,
    pub first: Tint,
    /// If set, the window is a gradient from `first` to `second`.
    pub second: Option<Tint>,
    /// `None` uses an accent that goes with the first color.
    pub accent: Option<Tint>,
    /// For this and the colors below, `None` uses the default.
    pub text: Option<Tint>,
    pub green: Option<Tint>,
    pub yellow: Option<Tint>,
    pub red: Option<Tint>,
}

/// A part of a custom theme that has its own color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    First,
    Second,
    Accent,
    Text,
    /// The online dot.
    Green,
    /// The idle dot, and the highlight of mentions.
    Yellow,
    /// Errors and destructive actions.
    Red,
}

impl Custom {
    /// The default custom theme of a mode. Both have the same hues.
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            first: Tint::fitting(Part::First, mode, 265.0, 0.5),
            second: Some(Tint::fitting(Part::Second, mode, 330.0, 0.5)),
            accent: None,
            text: None,
            green: None,
            yellow: None,
            red: None,
        }
    }

    pub const fn name(&self) -> &'static str {
        match self.mode {
            Mode::Dark => "Custom Dark",
            Mode::Light => "Custom Light",
        }
    }

    /// A copy of a built-in theme, for the user to change. A custom theme has
    /// fewer colors, so it only comes close to the original. The page matches
    /// best.
    pub fn of(scheme: &Scheme) -> Self {
        let own = overlays(scheme.mode).page;
        // The window color that gives the same page as `scheme`, with the overlay
        // of a custom theme over it.
        let under = |window: &Color| Tint::of(background(own, scheme.overlays.page.over(*window)));
        let window = &scheme.window;
        let colors = scheme.colors;
        let accent = Tint::of(scheme.accent);
        Self {
            mode: scheme.mode,
            first: under(&window[0]),
            second: window.last().filter(|_| scheme.is_gradient()).map(under),
            accent: Some(accent),
            text: colors.map(|colors| Tint::of(colors.text)),
            green: colors.map(|colors| Tint::of(colors.success)),
            yellow: colors.map(|colors| Tint::of(colors.warning)),
            red: colors.map(|colors| Tint::of(colors.danger)),
        }
    }

    /// Whether this is the default or an unmodified copy of a built-in theme.
    /// Replacing it then loses no work of the user.
    pub fn is_untouched(&self) -> bool {
        static COPIES: LazyLock<Vec<Custom>> = LazyLock::new(|| {
            let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
            built_in
                .flat_map(|it| [false, true].map(|is_on| it.clone().with_gradient(is_on)))
                .map(|it| Custom::of(&it))
                .collect()
        });

        *self == Self::new(self.mode) || COPIES.contains(self)
    }

    /// The color of a part. If the user hasn't set it, it is the default, or a
    /// color that goes with the first one.
    pub fn tint(&self, part: Part) -> Tint {
        match part {
            Part::First => self.first,
            Part::Second => self.second.unwrap_or_else(|| self.first.neighbor()),
            Part::Accent => self
                .accent
                .unwrap_or_else(|| Tint::accent_of(self.first, self.mode)),
            Part::Text => self.text.unwrap_or_else(|| Tint::of(text(self.mode))),
            Part::Green => self.green.unwrap_or_else(|| Tint::of(GREEN)),
            Part::Yellow => self.yellow.unwrap_or_else(|| Tint::of(YELLOW)),
            Part::Red => self.red.unwrap_or_else(|| Tint::of(RED)),
        }
    }

    /// Whether resetting a part would change its color.
    pub fn is_set(&self, part: Part) -> bool {
        match part {
            Part::First => {
                let mut custom = *self;
                custom.reset(part);
                custom.first != self.first
            }
            Part::Second => self.second.is_some(),
            Part::Accent => self.accent.is_some(),
            Part::Text => self.text.is_some(),
            Part::Green => self.green.is_some(),
            Part::Yellow => self.yellow.is_some(),
            Part::Red => self.red.is_some(),
        }
    }

    /// Set the color of a part. If it makes the window too light or too dark for
    /// the mode, it gets the closest lightness that fits. Its hue and strength
    /// stay as they are.
    pub fn set(&mut self, part: Part, tint: Tint) {
        self.put(part, Some(tint));
    }

    /// Reset a part: the second color to none, and the others to their default.
    pub fn reset(&mut self, part: Part) {
        self.put(part, None);
    }

    fn put(&mut self, part: Part, tint: Option<Tint>) {
        match part {
            Part::First => self.first = tint.unwrap_or(Self::new(self.mode).first),
            Part::Second => self.second = tint,
            Part::Accent => self.accent = tint,
            Part::Text => self.text = tint,
            Part::Green => self.green = tint,
            Part::Yellow => self.yellow = tint,
            Part::Red => self.red = tint,
        }
        match (part, self.second) {
            (Part::First, second) => self.first = self.fit(self.first, second),
            // Without a second color, the first one is the whole window.
            (Part::Second, None) => self.first = self.fit(self.first, None),
            (Part::Second, Some(second)) => {
                self.second = Some(self.fit(second, Some(self.first)));
            }
            _ => {}
        }
    }

    /// The same theme with window colors that fit its mode, for colors that were
    /// not set with [`Custom::set`], such as those from a file.
    pub fn limited(mut self) -> Self {
        self.second = self.second.map(|it| self.fit(it, Some(self.first)));
        self.first = self.fit(self.first, self.second);
        self
    }

    /// Make `tint` darker if the window is too light for a dark theme, or
    /// lighter if it is too dark for a light one. What counts is the average
    /// lightness of `tint` and the `other` window color, if there is one.
    fn fit(&self, tint: Tint, other: Option<Tint>) -> Tint {
        /// The highest average lightness of a dark window.
        const DARK: f32 = 0.68;
        /// The lowest average lightness of a light window.
        const LIGHT: f32 = 0.6;
        /// Rounding may not change a color that is already at the limit.
        const ROUNDING: f32 = 0.0001;

        let limit = |average: f32| other.map_or(average, |it| 2.0 * average - it.lightness());
        let lightness = tint.lightness();
        let nearest = match self.mode {
            Mode::Dark => lightness.min(limit(DARK)),
            Mode::Light => lightness.max(limit(LIGHT)),
        };
        if (nearest - lightness).abs() < ROUNDING {
            tint
        } else {
            tint.with_lightness(nearest)
        }
    }
}

/// The overlays of a dark theme, which make the panes darker than the window.
const DEEP_OVERLAYS: Overlays = Overlays {
    sidebar: oklch_alpha(0.0, 0.0, 0.0, 0.13),
    page: oklch_alpha(0.0, 0.0, 0.0, 0.235),
};

const INDIGO: Color = oklch(0.576, 0.209, 273.9);

/// The overlays over a gradient for a conversation.
const DARK_OVERLAY: Color = oklch_alpha(0.0, 0.0, 0.0, 0.3);
const LIGHT_OVERLAY: Color = oklch_alpha(1.0, 0.0, 0.0, 0.55);

pub const LIGHT: Scheme = solid(
    "light",
    "Light",
    Mode::Light,
    &[oklch(0.957, 0.004, 286.0)],
    oklch(0.992, 0.001, 286.0),
);
pub const ASH: Scheme = solid(
    "ash",
    "Ash",
    Mode::Dark,
    &[oklch(0.268, 0.009, 277.0)],
    oklch(0.316, 0.01, 277.0),
);
pub const DARK: Scheme = solid(
    "dark",
    "Dark",
    Mode::Dark,
    &[oklch(0.182, 0.004, 285.9)],
    oklch(0.219, 0.008, 285.7),
);
pub const MIDNIGHT: Scheme = solid(
    "midnight",
    "Midnight",
    Mode::Dark,
    &[Color::BLACK],
    oklch(0.13, 0.004, 285.0),
);

/// Canard's own theme.
pub static CANARD: Scheme = deep(
    "canard",
    "Canard",
    &[oklch(0.2954, 0.0447, 236.07), oklch(0.2019, 0.0238, 220.34)],
);

/// The themes in neutral colors.
pub static DEFAULTS: [Scheme; 4] = [ASH, DARK, MIDNIGHT, LIGHT];

/// The other themes with a gradient.
pub static COLORFUL: [Scheme; 12] = [
    light(
        "apricot",
        "Apricot",
        &[oklch(0.93, 0.06, 65.0), oklch(0.89, 0.075, 20.0)],
        oklch(0.58, 0.18, 30.0),
    ),
    light(
        "shortbread",
        "Shortbread",
        &[oklch(0.95, 0.04, 95.0), oklch(0.9, 0.06, 70.0)],
        oklch(0.55, 0.12, 60.0),
    ),
    light(
        "meadow",
        "Meadow",
        &[oklch(0.94, 0.07, 120.0), oklch(0.89, 0.075, 160.0)],
        oklch(0.52, 0.12, 150.0),
    ),
    light(
        "lagoon",
        "Lagoon",
        &[oklch(0.94, 0.04, 225.0), oklch(0.85, 0.085, 252.0)],
        oklch(0.54, 0.15, 252.0),
    ),
    light(
        "lilac",
        "Lilac",
        &[oklch(0.91, 0.055, 285.0), oklch(0.9, 0.07, 335.0)],
        oklch(0.55, 0.2, 305.0),
    ),
    light(
        "first-light",
        "First Light",
        &[
            oklch(0.88, 0.065, 265.0),
            oklch(0.91, 0.06, 340.0),
            oklch(0.94, 0.06, 80.0),
        ],
        oklch(0.56, 0.19, 280.0),
    ),
    dark(
        "night-ferry",
        "Night Ferry",
        &[oklch(0.22, 0.075, 272.0), oklch(0.4, 0.115, 258.0)],
        oklch(0.57, 0.17, 258.0),
    ),
    dark(
        "juniper",
        "Juniper",
        &[oklch(0.24, 0.045, 160.0), oklch(0.36, 0.07, 130.0)],
        oklch(0.54, 0.13, 145.0),
    ),
    dark(
        "embers",
        "Embers",
        &[oklch(0.23, 0.06, 15.0), oklch(0.37, 0.1, 40.0)],
        oklch(0.57, 0.17, 35.0),
    ),
    dark(
        "cocoa",
        "Cocoa",
        &[oklch(0.34, 0.05, 70.0), oklch(0.23, 0.035, 35.0)],
        oklch(0.56, 0.12, 60.0),
    ),
    dark(
        "damson",
        "Damson",
        &[oklch(0.36, 0.12, 345.0), oklch(0.24, 0.09, 295.0)],
        oklch(0.57, 0.2, 340.0),
    ),
    dark(
        "comet",
        "Comet",
        &[
            oklch(0.24, 0.09, 270.0),
            oklch(0.34, 0.13, 300.0),
            oklch(0.37, 0.11, 0.0),
        ],
        oklch(0.57, 0.2, 295.0),
    ),
];

const fn solid(
    id: &'static str,
    name: &'static str,
    mode: Mode,
    window: &'static [Color],
    page: Color,
) -> Scheme {
    scheme(id, name, mode, window, page, INDIGO)
}

const fn scheme(
    id: &'static str,
    name: &'static str,
    mode: Mode,
    window: &'static [Color],
    page: Color,
    accent: Color,
) -> Scheme {
    Scheme {
        id: Cow::Borrowed(id),
        name,
        mode,
        window: Cow::Borrowed(window),
        direction: Direction::Diagonal,
        overlays: Overlays {
            sidebar: Color::TRANSPARENT,
            page,
        },
        accent,
        marks: Marks::NONE,
        code: code::Colors::NONE,
        colors: None,
    }
}

const fn light(
    id: &'static str,
    name: &'static str,
    window: &'static [Color],
    accent: Color,
) -> Scheme {
    scheme(id, name, Mode::Light, window, LIGHT_OVERLAY, accent)
}

const fn dark(
    id: &'static str,
    name: &'static str,
    window: &'static [Color],
    accent: Color,
) -> Scheme {
    scheme(id, name, Mode::Dark, window, DARK_OVERLAY, accent)
}

/// A dark theme that gets darker from the top to the bottom.
const fn deep(id: &'static str, name: &'static str, window: &'static [Color]) -> Scheme {
    let mut scheme = dark(id, name, window, INDIGO);
    scheme.direction = Direction::Down;
    scheme.overlays = DEEP_OVERLAYS;
    scheme
}

/// The default theme for when the operating system is set to `mode`.
pub fn device(mode: Mode) -> Scheme {
    match mode {
        Mode::Light => LIGHT,
        Mode::Dark => DARK,
    }
}

/// The overlays of a custom theme.
const fn overlays(mode: Mode) -> Overlays {
    match mode {
        Mode::Light => Overlays {
            sidebar: Color::TRANSPARENT,
            page: LIGHT_OVERLAY,
        },
        Mode::Dark => DEEP_OVERLAYS,
    }
}

impl From<Custom> for Scheme {
    /// The colors stay as the user picked them, unless text would be unreadable
    /// on them. Then a dark theme gets darker, and a light one lighter.
    fn from(custom: Custom) -> Self {
        let mut window = vec![custom.first.color()];
        window.extend(custom.second.map(Tint::color));
        Self {
            // A different id for each set of colors, because caches use it as
            // their key.
            id: format!("custom {custom:?}").into(),
            name: custom.name(),
            mode: custom.mode,
            window: legible(window, custom.mode).into(),
            direction: Direction::Diagonal,
            overlays: overlays(custom.mode),
            accent: custom.tint(Part::Accent).color(),
            marks: Marks {
                text: custom.text.map(Tint::color),
                success: custom.green.map(Tint::color),
                warning: custom.yellow.map(Tint::color),
                danger: custom.red.map(Tint::color),
            },
            code: code::Colors::NONE,
            colors: None,
        }
    }
}

/// `window`, made darker or lighter by just enough for text to be readable on
/// it.
fn legible(window: Vec<Color>, mode: Mode) -> Vec<Color> {
    const STEPS: u8 = 50;

    // More contrast than the text itself needs, since cards and hovered rows
    // lie in between, and names have colors of their own.
    let (text, overlay, needed) = match mode {
        Mode::Light => (Color::BLACK, Color::WHITE, 13.0),
        Mode::Dark => (Color::WHITE, Color::BLACK, 9.0),
    };
    (0..=STEPS)
        .map(|step| -> Vec<Color> {
            let overlay = overlay.alpha(f32::from(step) / f32::from(STEPS));
            window.iter().map(|color| overlay.over(*color)).collect()
        })
        .find(|window| contrast::worst(text, &backdrop::points(window)) >= needed)
        .unwrap_or(window)
}

impl From<&Scheme> for Theme {
    fn from(scheme: &Scheme) -> Self {
        scheme.design().into()
    }
}

impl From<&Scheme> for code::Palette {
    fn from(scheme: &Scheme) -> Self {
        scheme.compute().1
    }
}

/// The opacity of the overlay that each kind of surface and border puts on the
/// background.
struct Opacity {
    color: Color,
    card: Color,
    popover: Color,
    secondary: f32,
    muted: f32,
    selected: f32,
    line: f32,
    card_line: f32,
    popover_line: f32,
    input: f32,
}

impl Opacity {
    fn of(mode: Mode) -> Self {
        match mode {
            Mode::Dark => {
                let color = oklch(0.97, 0.01, 280.0);
                Self {
                    color,
                    card: color.alpha(0.036),
                    popover: color.alpha(0.063),
                    secondary: 0.045,
                    muted: 0.12,
                    selected: 0.11,
                    line: 0.066,
                    card_line: 0.1,
                    popover_line: 0.13,
                    input: 0.145,
                }
            }
            Mode::Light => Self {
                color: oklch(0.2, 0.02, 280.0),
                card: Color::WHITE.alpha(0.75),
                popover: Color::WHITE,
                secondary: 0.045,
                muted: 0.09,
                selected: 0.09,
                line: 0.1,
                card_line: 0.14,
                popover_line: 0.14,
                input: 0.24,
            },
        }
    }
}

/// The colors of a theme by purpose, before they are assigned to the design.
struct Roles {
    body: Color,
    title: Color,
    muted: Color,
    link: Color,
    focus: Color,
    /// The background of the main button, and the text on it.
    primary: (Color, Color),
    danger: (Color, Color),
    danger_text: Color,
    success: Color,
    warning: Color,
    /// The background of code.
    code: Color,
    swatches: Swatches,
}

/// All backgrounds that text can have, as opaque colors, sampled along the
/// gradient.
pub(super) struct Grounds {
    pub(super) sidebar: Vec<Color>,
    pub(super) page: Vec<Color>,
    pub(super) all: Vec<Color>,
}

impl Scheme {
    /// The colors of the window's gradient, first to last, or its only color.
    pub(crate) fn window(&self) -> &[Color] {
        &self.window
    }

    /// The direction of the gradient, in radians.
    pub(crate) fn angle(&self) -> f32 {
        self.direction.angle()
    }

    /// The id and the name of this theme.
    fn entry(&self) -> Entry {
        Entry {
            id: self.id.clone(),
            name: self.name,
        }
    }

    /// Whether the window has a gradient.
    pub fn is_gradient(&self) -> bool {
        self.window.len() > 1
    }

    /// The background of a conversation. For a gradient, where it starts.
    pub(crate) fn page(&self) -> Color {
        self.overlays.page.over(self.window[0])
    }

    /// The background of the main button, and the text on it.
    pub(crate) fn primary(&self) -> (Color, Color) {
        match self.colors {
            Some(colors) => contrast::filled(colors.accent, [colors.page, colors.text]),
            None => (contrast::under_white(self.accent), Color::WHITE),
        }
    }

    /// The text color in a conversation.
    pub(crate) fn text(&self) -> Color {
        self.colors
            .map_or(self.opacity().color, |colors| colors.text)
    }

    /// The same theme with a gradient, or without.
    pub fn with_gradient(self, is_on: bool) -> Self {
        if is_on { self.blended() } else { self.flat() }
    }

    /// A theme without a gradient gets one from lighter and darker shades of
    /// its window color. Nothing else changes.
    fn blended(mut self) -> Self {
        if self.is_gradient() {
            return self;
        }
        let (window, overlays) = blend(self.window[0], self.overlays.page, self.mode);
        self.window = window.into();
        self.direction = CANARD.direction;
        self.overlays = overlays;
        // Semi-transparent, so that the gradient shows through cards.
        if let Some(colors) = &mut self.colors {
            colors.card = match self.mode {
                Mode::Light => Color::WHITE.alpha(0.45),
                Mode::Dark => colors.overlay().alpha(0.036),
            };
        }
        self
    }

    /// A theme with a gradient gets the color in the middle of it.
    fn flat(mut self) -> Self {
        if self.is_gradient() {
            let ground = backdrop::middle(&self.window);
            self.overlays = Overlays {
                sidebar: Color::TRANSPARENT,
                page: self.overlays.page.over(ground),
            };
            self.window = vec![ground].into();
        }
        self
    }

    /// The published syntax palette that comes with this theme, if any.
    #[cfg(test)]
    pub(crate) fn published(&self) -> Option<&'static code::Published> {
        match self.colors?.swatches {
            Swatches::Published(theme) => Some(theme),
            Swatches::Plain { .. } => None,
        }
    }

    /// The same theme with other colors for code.
    pub fn with_code(mut self, colors: code::Colors) -> Self {
        self.code = colors;
        self
    }

    fn opacity(&self) -> Opacity {
        let opacity = Opacity::of(self.mode);
        match self.colors {
            Some(colors) => Opacity {
                color: colors.overlay(),
                card: colors.card,
                popover: colors.popover,
                ..opacity
            },
            None => opacity,
        }
    }

    fn roles(&self, grounds: &Grounds) -> Roles {
        let read = |color, needed| contrast::readable(color, &grounds.all, self.mode, needed);
        let primary = self.primary();
        if let Some(colors) = self.colors {
            let mark = |color| contrast::readable(color, &grounds.page, self.mode, MARK);
            return Roles {
                body: read(colors.text, BODY),
                title: read(colors.title(), BODY),
                muted: read(colors.muted, contrast::TEXT),
                link: read(colors.link, contrast::TEXT),
                focus: colors.focus,
                primary,
                danger: contrast::filled(colors.danger, [colors.page, colors.text]),
                danger_text: read(colors.danger, contrast::TEXT),
                success: mark(colors.success),
                warning: mark(colors.warning),
                code: colors.code,
                swatches: colors.swatches,
            };
        }

        let is_dark = self.is_dark();
        let marks = self.marks;
        let body = marks.text.unwrap_or_else(|| text(self.mode));
        let (title, muted) = match (marks.text, is_dark) {
            (Some(text), _) => (
                read(colors::title(text, self.mode), BODY),
                colors::muted(text, grounds.page[grounds.page.len() / 2]),
            ),
            (None, true) => (oklch(0.988, 0.0, 0.0), muted(self.mode)),
            (None, false) => (oklch(0.17, 0.012, 283.0), muted(self.mode)),
        };
        let muted = read(muted, contrast::TEXT);
        let red = marks.danger.unwrap_or(RED);
        let seen = |color| contrast::readable(color, &grounds.page, self.mode, MARK);
        // The same hue, with a lightness that is readable as text.
        let as_text = |color: Color| {
            let start = Color {
                l: if is_dark { 0.735 } else { 0.5 },
                ..color
            };
            read(start, contrast::TEXT)
        };
        Roles {
            body: read(body, BODY),
            title,
            muted,
            link: as_text(primary.0),
            // The border of a focused control has the accent color.
            focus: primary.0,
            primary,
            danger: match marks.danger {
                Some(red) => contrast::filled(red, [Color::WHITE, Color::BLACK]),
                None => (contrast::under_white(red), Color::WHITE),
            },
            danger_text: as_text(red),
            success: marks.success.map_or(GREEN, seen),
            warning: marks.warning.map_or(YELLOW, seen),
            code: oklch_alpha(0.52, 0.16, 280.0, if is_dark { 0.09 } else { 0.05 }),
            swatches: swatches(self.mode, muted),
        }
    }

    fn is_dark(&self) -> bool {
        self.mode == Mode::Dark
    }

    /// All backgrounds that text can have, from the window to a popover.
    pub(super) fn grounds(&self) -> Grounds {
        /// The highest opacity in the background of a hovered row or message.
        const HOVER: f32 = 0.06;

        let opacity = self.opacity();
        let window = backdrop::points(&self.window);
        let under = |overlay: Color| -> Vec<Color> {
            window.iter().map(|under| overlay.over(*under)).collect()
        };
        let (sidebar, page) = (under(self.overlays.sidebar), under(self.overlays.page));
        let mut all = Vec::new();
        let grounds = window.iter().chain(&sidebar).chain(&page);
        for ground in grounds {
            all.extend([
                *ground,
                opacity.color.alpha(HOVER).over(*ground),
                opacity.card.over(*ground),
                opacity.popover.over(*ground),
            ]);
        }
        Grounds { sidebar, page, all }
    }

    /// Compute all colors of the design, but not the word colors of
    /// [code](code::Palette).
    pub fn design(&self) -> Design {
        self.compute().0
    }

    /// The theme to draw the app with, and the word colors to draw code with.
    pub fn build(&self) -> (Theme, code::Palette) {
        let (design, palette) = self.compute();
        (design.into(), palette)
    }

    fn compute(&self) -> (Design, code::Palette) {
        let is_dark = self.is_dark();
        let opacity = self.opacity();
        let grounds = self.grounds();
        let is_solid = self.window.len() == 1 && self.overlays.page.a == 1.0;
        let middle = |points: &[Color]| points[points.len() / 2];
        let (sidebar, page) = (middle(&grounds.sidebar), middle(&grounds.page));
        // Over a gradient, surfaces stay semi-transparent, so that it shows
        // through.
        let on = |color: Color, ground: Color| if is_solid { color.over(ground) } else { color };
        let overlay = |strength: f32| opacity.color.alpha(strength);
        let roles = self.roles(&grounds);
        let (body, title, muted) = (roles.body, roles.title, roles.muted);

        let design = if is_dark {
            Design::dark()
        } else {
            Design::light()
        };
        let mut design = design
            .with_name(self.id.clone())
            .with_font_sans(crate::font::UI)
            .with_font_mono(crate::font::MONO);
        backdrop::set(&mut design, &self.window, self.direction, self.overlays);

        // The background of a conversation, as an opaque color.
        paint(
            &mut design.neutral,
            page,
            body,
            on(overlay(opacity.line), page),
        );
        // Floating boxes on the page: the composer, the user bar, the sign-in card.
        paint(
            &mut design.card,
            on(opacity.card, page),
            body,
            on(overlay(opacity.card_line), page),
        );
        // Menus, pickers and dialogs, which cover other content.
        paint(
            &mut design.popover,
            opacity.popover.over(page),
            body,
            overlay(opacity.popover_line).over(page),
        );
        // Chips and icon tiles.
        paint(
            &mut design.secondary,
            on(overlay(opacity.secondary), page),
            body,
            on(overlay(opacity.line * 1.2), page),
        );
        // Hovered controls, and muted text.
        paint(
            &mut design.muted,
            on(overlay(opacity.muted), page),
            muted,
            on(overlay(opacity.card_line), page),
        );
        // Hovered items of a menu, a list or a dialog.
        paint(
            &mut design.accent,
            overlay(HOVER),
            body,
            overlay(opacity.popover_line),
        );
        // What the signed-in user selected, such as their own reaction. icedcn
        // has no role for that, so it uses `sidebar.primary`, which Canard has
        // no other use for.
        let accent = roles.primary.0;
        let own = accent.alpha(if is_dark { 0.28 } else { 0.14 });
        let own_grounds: Vec<Color> = grounds.all.iter().map(|under| own.over(*under)).collect();
        let shade = if is_dark { 0.85 } else { 0.45 };
        let own_text = Color {
            l: shade,
            c: accent.c.min(if is_dark { 0.07 } else { 0.16 }),
            ..accent
        };
        design.sidebar.primary.base = on(own, page);
        design.sidebar.primary.foreground =
            contrast::readable(own_text, &own_grounds, self.mode, contrast::TEXT);
        paint(
            &mut design.code,
            on(roles.code, page),
            body,
            on(overlay(opacity.popover_line), page),
        );

        for (role, (color, text)) in [
            (&mut design.primary, roles.primary),
            (&mut design.destructive, roles.danger),
            // These two are only used for dots and highlights, never below
            // text.
            (&mut design.success, (roles.success, Color::WHITE)),
            (&mut design.warning, (roles.warning, Color::WHITE)),
        ] {
            paint(role, color, text, color);
        }
        design.primary.tint_text = roles.link;
        design.destructive.tint_text = roles.danger_text;
        design.neutral.ring = roles.focus;

        design.sidebar.background = sidebar;
        design.sidebar.foreground = title;
        // The selected row of the sidebar.
        let preferred = self.colors.and_then(|colors| colors.selection);
        let selected = preferred.unwrap_or_else(|| overlay(opacity.selected));
        design.sidebar.accent.base = on(selected, sidebar);
        design.sidebar.accent.foreground = title;
        design.sidebar.border = on(overlay(opacity.line), sidebar);
        design.input = on(overlay(opacity.input), page);

        self.code.apply(&mut design, &roles.swatches);
        if self.code != code::Colors::NONE {
            // icedcn caches highlighted inline code by the name of the theme,
            // so the name has to change with the colors of code.
            design.name = format!("{} {:?}", self.id, design.code);
        }
        let palette = self
            .code
            .palette(&design, &roles.swatches, &grounds.page, self.mode);

        // Search matches keep the accent. A light accent behind light text
        // needs a low opacity.
        design.marks.color = if is_dark {
            let washes = (0..=9_u8).map(|step| accent.alpha(0.45 - 0.03 * f32::from(step)));
            preferred
                .into_iter()
                .chain(washes)
                .find(|wash| contrast::ratio(body, wash.over(page)) >= contrast::TEXT)
                .unwrap_or(Color::TRANSPARENT)
        } else {
            accent.alpha(0.45)
        };

        design.radii = Some(Radii {
            control: RADIUS,
            overlay: RADIUS,
            card: RADIUS,
        });
        design.controls = Some(Controls {
            shadow: Color::BLACK.alpha(if is_dark { 0.35 } else { 0.16 }),
            // The overlay behind a dialog.
            scrim: Color::BLACK.alpha(if is_dark { 0.6 } else { 0.4 }),
            selection: selection(&design, &grounds.all),
            on_action_hover: design.primary.foreground,
            edge: 1.0,
        });
        (design, palette)
    }
}

/// Keep the accent hue, easing strong colors and moving close accents away
/// from the page enough to leave room for the background to show through.
fn selection(design: &Design, grounds: &[Color]) -> Color {
    let page = design.neutral.base;
    let card = design.card.base.over(page);
    let text = design.neutral.foreground;
    let accent = design.primary.base;
    let (lightness, target) = if design.neutral.is_dark {
        (accent.l.max(0.72), 1.61)
    } else {
        (accent.l.min(0.47), 1.9)
    };
    let chroma = accent.c / (1.0 + 2.0 * accent.c);
    let ink = oklch(lightness, chroma.min(0.15), accent.h);

    // Find the strongest wash within the composer's contrast ceiling that
    // keeps text readable across the gradient, including hovered messages.
    let mut wash = ink.alpha(0.08);
    let mut high = 0.5;
    for _ in 0..8 {
        let next = ink.alpha(wash.a.midpoint(high));
        if contrast::ratio(card, next.over(card)) <= target
            && grounds
                .iter()
                .all(|under| contrast::ratio(text, next.over(*under)) >= contrast::TEXT)
        {
            wash = next;
        } else {
            high = next.a;
        }
    }
    // Ease back from that ceiling, especially on dark surfaces where a
    // bright block behind several lines of text draws more attention.
    wash.scale_alpha(if design.neutral.is_dark { 0.78 } else { 0.88 })
}

fn paint(role: &mut Palette, base: Color, foreground: Color, border: Color) {
    role.base = base;
    role.foreground = foreground;
    role.border = border;
    role.tint_text = foreground;
    role.ring = border;
}
