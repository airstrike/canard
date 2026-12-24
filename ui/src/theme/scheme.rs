//! The themes, each a short description that [`Scheme::design`] turns into
//! every color the app uses. Adding one with a colorful gradient is a line in
//! [`COLORFUL`], and one with colors from elsewhere is a [`Look`]. All of them
//! can be shown with a gradient or without.

mod classic;
mod family;
mod look;
mod neutral;
mod paper;

use std::borrow::Cow;
use std::sync::LazyLock;

use icedcn::core::oklch_alpha;
use icedcn::{Color, Controls, Design, Palette, Radii, oklch};

use super::backdrop::{self, Direction, Veils};
use super::code::{self, Swatches};
use super::{RADIUS, contrast};
use crate::Theme;

use look::Look;

pub use super::tint::Tint;
pub use family::{Entry, Family, Group, find, latest};

/// How much of the text color lies on what is under the pointer in a menu.
pub(super) const HOVER: f32 = 0.08;

/// What messages need against their background.
const BODY: f32 = 7.0;
/// What a dot or a bar needs to be seen.
const MARK: f32 = 2.5;

/// Whether a theme is light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Light,
    #[default]
    Dark,
}

impl Mode {
    /// Both, in the order that themes are offered in.
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];
}

/// The short description of a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Scheme {
    /// Names it in saved settings.
    pub id: Cow<'static, str>,
    pub name: &'static str,
    pub mode: Mode,
    /// One color for the whole window, or the stops of a gradient.
    window: Cow<'static, [Color]>,
    direction: Direction,
    veils: Veils,
    /// Whether that gradient was made from its one color.
    is_blended: bool,
    accent: Color,
    marks: Marks,
    code: code::Colors,
    /// What it has beyond that.
    look: Option<Look>,
}

/// The colors of text and of what stands for something, where a theme of one's
/// own has others than usual.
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

/// The usual colors for that.
const GREEN: Color = oklch(0.633, 0.137, 149.0);
const YELLOW: Color = oklch(0.755, 0.139, 74.0);
const RED: Color = oklch(0.56, 0.2, 24.5);

fn text(mode: Mode) -> Color {
    match mode {
        Mode::Dark => oklch(0.964, 0.003, 264.5),
        Mode::Light => oklch(0.3, 0.012, 283.0),
    }
}

/// What stays in the background.
fn muted(mode: Mode) -> Color {
    match mode {
        Mode::Dark => oklch(0.65, 0.013, 283.0),
        Mode::Light => oklch(0.5, 0.015, 283.0),
    }
}

/// The colors of code: keywords, functions, types, strings and values, and
/// comments in one that goes with the text around them.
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
    /// The theme of this name with these colors.
    fn wearing(self, look: Look) -> Scheme {
        Scheme {
            id: self.id,
            name: self.name,
            mode: look.mode(),
            window: vec![look.sidebar].into(),
            direction: Direction::Aslant,
            veils: Veils {
                sidebar: Color::TRANSPARENT,
                page: look.page,
            },
            is_blended: false,
            accent: look.accent,
            marks: Marks::NONE,
            code: code::Colors::NONE,
            look: Some(look),
        }
    }
}

/// The colors of a window that gets darker from the top to the bottom as that
/// of [`CANARD`] does, and the veils on it. `ground` is the one color it has
/// otherwise. In the middle the page keeps its color.
fn blend(ground: Color, page: Color, mode: Mode) -> (Vec<Color>, Veils) {
    /// How much of the steps of a dark window a light one takes. They show more
    /// there, and names need the ground to stay light.
    const LIGHT_STEP: f32 = 0.45;
    /// How much lighter the middle of a light window is, for the same reason.
    const LIFT: f32 = 0.017;
    /// How light the top of a dark window may get for them.
    const TOP: f32 = 0.413;

    let (middle, veils, step, top) = match mode {
        Mode::Dark => (beneath(DEEP_VEILS.page, page), DEEP_VEILS, 1.0, TOP),
        Mode::Light => {
            let middle = Color {
                l: (ground.l + LIFT).min(1.0),
                ..ground
            };
            let veil = veil(middle, page);
            let part = DEEP_VEILS.sidebar.a / DEEP_VEILS.page.a;
            let veils = Veils {
                sidebar: veil.alpha(veil.a * part),
                page: veil,
            };
            (middle, veils, LIGHT_STEP, 1.0)
        }
    };
    let model = backdrop::middle(&CANARD.window);
    let shade = |end: &Color| Color {
        l: (middle.l + (end.l - model.l) * step).clamp(0.0, top),
        c: middle.c * (1.0 + (end.c / model.c - 1.0) * step),
        h: middle.h + (end.h - model.h) * step,
        ..middle
    };
    (CANARD.window.iter().map(shade).collect(), veils)
}

/// The veil that turns `ground` into `page`. It is as thin as that allows, so
/// a page that is far from the window, such as a white one, has a thicker one.
fn veil(ground: Color, page: Color) -> Color {
    const STRENGTHS: [f32; 6] = [0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
    /// How far the page may be from its color.
    const NEAR: f32 = 0.025;

    STRENGTHS
        .into_iter()
        .map(|strength| {
            let [from, to] = [ground, page].map(iced::Color::from);
            let part = |from: f32, to: f32| (from + (to - from) / strength).clamp(0.0, 1.0);
            let [r, g, b] = [part(from.r, to.r), part(from.g, to.g), part(from.b, to.b)];
            Color::from_srgb(iced::Color::from_rgb(r, g, b)).alpha(strength)
        })
        .find(|veil| (veil.over(ground).l - page.l).abs() < NEAR)
        .unwrap_or(page.alpha(0.8))
}

/// The color that turns into `page` under a `veil`.
fn beneath(veil: Color, page: Color) -> Color {
    let part = |page: f32, over: f32| ((page - veil.a * over) / (1.0 - veil.a)).clamp(0.0, 1.0);
    let [page, over] = [page, veil.alpha(1.0)].map(iced::Color::from);
    Color::from_srgb(iced::Color::from_rgb(
        part(page.r, over.r),
        part(page.g, over.g),
        part(page.b, over.b),
    ))
}

/// What a theme of one's own is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Custom {
    /// Follows from how light the window is.
    pub mode: Mode,
    pub first: Tint,
    /// With a second color the window is a gradient.
    pub second: Option<Tint>,
    /// Without one it goes with the first color.
    pub accent: Option<Tint>,
    /// These are the usual ones unless they are set.
    pub text: Option<Tint>,
    pub green: Option<Tint>,
    pub yellow: Option<Tint>,
    pub red: Option<Tint>,
}

/// Where a color of a theme of one's own goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    First,
    Second,
    Accent,
    Text,
    /// For who is online.
    Green,
    /// For who is idle, and for mentions.
    Yellow,
    /// For failures, and for what destroys something.
    Red,
}

impl Default for Custom {
    fn default() -> Self {
        let mode = Mode::Dark;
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
}

impl Custom {
    /// The colors of a theme, to go on from. It looks as close to that as the
    /// few colors here can tell, above all on the page.
    pub fn of(scheme: &Scheme) -> Self {
        let own = veils(scheme.mode).page;
        // What has to be under the veil of a theme of one's own.
        let under = |window: &Color| Tint::of(beneath(own, scheme.veils.page.over(*window)));
        let window = &scheme.window;
        let look = scheme.look;
        let accent = Tint::of(scheme.accent);
        Self {
            mode: scheme.mode,
            first: under(&window[0]),
            second: window.last().filter(|_| scheme.is_gradient()).map(under),
            accent: Some(accent),
            text: look.map(|look| Tint::of(look.text)),
            green: look.map(|look| Tint::of(look.success)),
            yellow: look.map(|look| Tint::of(look.warning)),
            red: look.map(|look| Tint::of(look.danger)),
        }
    }

    /// Whether it is as it was at first, or as it came from a theme. Then there
    /// is no work in it that could be lost.
    pub fn is_untouched(&self) -> bool {
        static COPIES: LazyLock<Vec<Custom>> = LazyLock::new(|| {
            let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
            built_in
                .flat_map(|it| [false, true].map(|is_on| it.clone().with_gradient(is_on)))
                .map(|it| Custom::of(&it))
                .collect()
        });

        *self == Self::default() || COPIES.contains(self)
    }

    /// The color of a part. One that was not chosen goes with the first.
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

    /// Whether a part has a color that was chosen for it.
    pub fn is_set(&self, part: Part) -> bool {
        match part {
            Part::First => self.first != Self::default().first,
            Part::Second => self.second.is_some(),
            Part::Accent => self.accent.is_some(),
            Part::Text => self.text.is_some(),
            Part::Green => self.green.is_some(),
            Part::Yellow => self.yellow.is_some(),
            Part::Red => self.red.is_some(),
        }
    }

    /// Give a part another color. The mode follows from it.
    pub fn set(&mut self, part: Part, tint: Tint) {
        self.put(part, Some(tint));
    }

    /// Go back to how a part starts: the second color to none, and the others
    /// to one that goes with the rest.
    pub fn reset(&mut self, part: Part) {
        self.put(part, None);
    }

    fn put(&mut self, part: Part, tint: Option<Tint>) {
        match part {
            Part::First => self.first = tint.unwrap_or(Self::default().first),
            Part::Second => self.second = tint,
            Part::Accent => self.accent = tint,
            Part::Text => self.text = tint,
            Part::Green => self.green = tint,
            Part::Yellow => self.yellow = tint,
            Part::Red => self.red = tint,
        }
        self.settle();
    }

    /// Turn light or dark once the window is clearly so. In between it stays as
    /// it is, or it would flicker while a color is dragged there.
    fn settle(&mut self) {
        const DARK: f32 = 0.6;
        const LIGHT: f32 = 0.68;

        let last = self.second.unwrap_or(self.first);
        let lightness = self.first.lightness().midpoint(last.lightness());
        if lightness < DARK {
            self.mode = Mode::Dark;
        } else if lightness > LIGHT {
            self.mode = Mode::Light;
        }
    }
}

/// How much darker the panes of a dark theme are than its window.
const DEEP_VEILS: Veils = Veils {
    sidebar: oklch_alpha(0.0, 0.0, 0.0, 0.13),
    page: oklch_alpha(0.0, 0.0, 0.0, 0.235),
};

const INDIGO: Color = oklch(0.576, 0.209, 273.9);

/// A conversation over a gradient.
const DARK_VEIL: Color = oklch_alpha(0.0, 0.0, 0.0, 0.3);
const LIGHT_VEIL: Color = oklch_alpha(1.0, 0.0, 0.0, 0.55);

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

/// The theme with the name of the app.
pub static CANARD: Scheme = deep(
    "canard",
    "Canard",
    &[oklch(0.2954, 0.0447, 236.07), oklch(0.2019, 0.0238, 220.34)],
);

/// The themes without a color of their own.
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
        direction: Direction::Aslant,
        veils: Veils {
            sidebar: Color::TRANSPARENT,
            page,
        },
        is_blended: false,
        accent,
        marks: Marks::NONE,
        code: code::Colors::NONE,
        look: None,
    }
}

const fn light(
    id: &'static str,
    name: &'static str,
    window: &'static [Color],
    accent: Color,
) -> Scheme {
    scheme(id, name, Mode::Light, window, LIGHT_VEIL, accent)
}

const fn dark(
    id: &'static str,
    name: &'static str,
    window: &'static [Color],
    accent: Color,
) -> Scheme {
    scheme(id, name, Mode::Dark, window, DARK_VEIL, accent)
}

/// A dark theme that gets darker from the top to the bottom.
const fn deep(id: &'static str, name: &'static str, window: &'static [Color]) -> Scheme {
    let mut scheme = dark(id, name, window, INDIGO);
    scheme.direction = Direction::Down;
    scheme.veils = DEEP_VEILS;
    scheme
}

/// The theme for a device that is set to `mode`.
pub fn device(mode: Mode) -> Scheme {
    match mode {
        Mode::Light => LIGHT,
        Mode::Dark => DARK,
    }
}

/// What lies on the window of a theme of one's own.
const fn veils(mode: Mode) -> Veils {
    match mode {
        Mode::Light => Veils {
            sidebar: Color::TRANSPARENT,
            page: LIGHT_VEIL,
        },
        Mode::Dark => DEEP_VEILS,
    }
}

impl From<Custom> for Scheme {
    /// The colors stay as they were chosen, unless no text could be read on
    /// them: a dark theme then darkens them, and a light one lightens them.
    fn from(custom: Custom) -> Self {
        let mut window = vec![custom.first.color()];
        window.extend(custom.second.map(Tint::color));
        Self {
            // Tells two of them apart, for what is remembered by theme.
            id: format!("custom {custom:?}").into(),
            name: "Custom",
            mode: custom.mode,
            window: legible(window, custom.mode).into(),
            direction: Direction::Aslant,
            veils: veils(custom.mode),
            is_blended: false,
            accent: custom.tint(Part::Accent).color(),
            marks: Marks {
                text: custom.text.map(Tint::color),
                success: custom.green.map(Tint::color),
                warning: custom.yellow.map(Tint::color),
                danger: custom.red.map(Tint::color),
            },
            code: code::Colors::NONE,
            look: None,
        }
    }
}

/// `window`, only as much darker or lighter as it takes to read text on it.
fn legible(window: Vec<Color>, mode: Mode) -> Vec<Color> {
    const STEPS: u8 = 50;

    // More than the text needs, since boxes and shades lie in between, and
    // names keep a color of their own.
    let (ink, veil, needed) = match mode {
        Mode::Light => (Color::BLACK, Color::WHITE, 13.0),
        Mode::Dark => (Color::WHITE, Color::BLACK, 9.0),
    };
    (0..=STEPS)
        .map(|step| -> Vec<Color> {
            let veil = veil.alpha(f32::from(step) / f32::from(STEPS));
            window.iter().map(|color| veil.over(*color)).collect()
        })
        .find(|window| contrast::worst(ink, &backdrop::points(window)) >= needed)
        .unwrap_or(window)
}

impl From<&Scheme> for Theme {
    fn from(scheme: &Scheme) -> Self {
        scheme.design().into()
    }
}

impl From<&Scheme> for code::Inks {
    fn from(scheme: &Scheme) -> Self {
        scheme.colors().1
    }
}

/// How much ink each kind of surface and line has over what is behind it.
struct Lifts {
    ink: Color,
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

impl Lifts {
    fn of(mode: Mode) -> Self {
        match mode {
            Mode::Dark => {
                let ink = oklch(0.97, 0.01, 280.0);
                Self {
                    ink,
                    card: ink.alpha(0.036),
                    popover: ink.alpha(0.063),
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
                ink: oklch(0.2, 0.02, 280.0),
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

/// The colors that mean something, before they are put to use.
struct Roles {
    body: Color,
    title: Color,
    muted: Color,
    link: Color,
    focus: Color,
    /// The main action, and the text on it.
    primary: (Color, Color),
    danger: (Color, Color),
    danger_text: Color,
    success: Color,
    warning: Color,
    /// Behind code.
    code: Color,
    swatches: Swatches,
}

/// The places where text sits, opaque, at every point of the gradient.
pub(super) struct Grounds {
    pub(super) sidebar: Vec<Color>,
    pub(super) page: Vec<Color>,
    pub(super) all: Vec<Color>,
}

impl Scheme {
    /// The colors of the window, first to last.
    pub(crate) fn window(&self) -> &[Color] {
        &self.window
    }

    /// Which way they run, in radians.
    pub(crate) fn angle(&self) -> f32 {
        self.direction.angle()
    }

    /// What it is called.
    fn entry(&self) -> Entry {
        Entry {
            id: self.id.clone(),
            name: self.name,
        }
    }

    /// Whether its window has more than one color.
    pub fn is_gradient(&self) -> bool {
        self.window.len() > 1
    }

    /// Whether that was made from its one color.
    pub(crate) fn is_blended(&self) -> bool {
        self.is_blended
    }

    /// The color of a conversation, at the start where there is a gradient.
    pub(crate) fn page(&self) -> Color {
        self.veils.page.over(self.window[0])
    }

    /// The color of the main action, and of the text on it.
    pub(crate) fn primary(&self) -> (Color, Color) {
        match self.look {
            Some(look) => contrast::filled(look.accent, [look.page, look.text]),
            None => (contrast::under_white(self.accent), Color::WHITE),
        }
    }

    /// The color of text on a conversation.
    pub(crate) fn ink(&self) -> Color {
        self.look.map_or(self.lifts().ink, |look| look.text)
    }

    /// The same theme with a gradient, or without.
    pub fn with_gradient(self, is_on: bool) -> Self {
        if is_on { self.blended() } else { self.flat() }
    }

    /// One that has no gradient gets it from lighter and darker shades of its
    /// own ground, and nothing else changes.
    fn blended(mut self) -> Self {
        if self.is_gradient() {
            return self;
        }
        let (window, veils) = blend(self.window[0], self.veils.page, self.mode);
        self.window = window.into();
        self.direction = CANARD.direction;
        self.veils = veils;
        self.is_blended = true;
        // Boxes let the gradient through.
        if let Some(look) = &mut self.look {
            look.card = match self.mode {
                Mode::Light => Color::WHITE.alpha(0.45),
                Mode::Dark => look.ink().alpha(0.036),
            };
        }
        self
    }

    /// One that has a gradient gets the color of its middle.
    fn flat(mut self) -> Self {
        if self.is_gradient() {
            let ground = backdrop::middle(&self.window);
            self.veils = Veils {
                sidebar: Color::TRANSPARENT,
                page: self.veils.page.over(ground),
            };
            self.window = vec![ground].into();
            self.is_blended = false;
        }
        self
    }

    /// The colors of code that it brings along.
    #[cfg(test)]
    pub(in crate::theme) fn swatches(&self) -> Option<Swatches> {
        self.look.map(|look| look.swatches)
    }

    /// The same theme with these colors for code.
    pub fn with_code(mut self, colors: code::Colors) -> Self {
        self.code = colors;
        self
    }

    fn lifts(&self) -> Lifts {
        let lifts = Lifts::of(self.mode);
        match self.look {
            Some(look) => Lifts {
                ink: look.ink(),
                card: look.card,
                popover: look.popover,
                ..lifts
            },
            None => lifts,
        }
    }

    fn roles(&self, grounds: &Grounds) -> Roles {
        let read = |color, needed| contrast::readable(color, &grounds.all, self.mode, needed);
        let primary = self.primary();
        if let Some(look) = self.look {
            let mark = |color| contrast::readable(color, &grounds.page, self.mode, MARK);
            return Roles {
                body: read(look.text, BODY),
                title: read(look.title(), BODY),
                muted: read(look.muted, contrast::TEXT),
                link: read(look.link, contrast::TEXT),
                focus: look.focus,
                primary,
                danger: contrast::filled(look.danger, [look.page, look.text]),
                danger_text: read(look.danger, contrast::TEXT),
                success: mark(look.success),
                warning: mark(look.warning),
                code: look.code,
                swatches: look.swatches,
            };
        }

        let is_dark = self.is_dark();
        let marks = self.marks;
        let body = marks.text.unwrap_or_else(|| text(self.mode));
        let (title, muted) = match (marks.text, is_dark) {
            (Some(text), _) => (
                read(look::title(text, self.mode), BODY),
                look::muted(text, grounds.page[grounds.page.len() / 2]),
            ),
            (None, true) => (oklch(0.988, 0.0, 0.0), muted(self.mode)),
            (None, false) => (oklch(0.17, 0.012, 283.0), muted(self.mode)),
        };
        let muted = read(muted, contrast::TEXT);
        let red = marks.danger.unwrap_or(RED);
        let seen = |color| contrast::readable(color, &grounds.page, self.mode, MARK);
        // The same hues as text.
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
            // Focus takes the accent color.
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

    /// Every color that text can lie on, from the window up to a popover.
    pub(super) fn grounds(&self) -> Grounds {
        /// The strongest shade that a row or a message has under the pointer.
        const HOVER: f32 = 0.06;

        let lifts = self.lifts();
        let window = backdrop::points(&self.window);
        let under =
            |veil: Color| -> Vec<Color> { window.iter().map(|under| veil.over(*under)).collect() };
        let (sidebar, page) = (under(self.veils.sidebar), under(self.veils.page));
        let mut all = Vec::new();
        let grounds = window.iter().chain(&sidebar).chain(&page);
        for ground in grounds {
            all.extend([
                *ground,
                lifts.ink.alpha(HOVER).over(*ground),
                lifts.card.over(*ground),
                lifts.popover.over(*ground),
            ]);
        }
        Grounds { sidebar, page, all }
    }

    /// Work out every color from the description but those of
    /// [code](code::Inks).
    pub fn design(&self) -> Design {
        self.colors().0
    }

    /// What the app is drawn with, and what the words of code are drawn with.
    pub fn wear(&self) -> (Theme, code::Inks) {
        let (design, inks) = self.colors();
        (design.into(), inks)
    }

    fn colors(&self) -> (Design, code::Inks) {
        let is_dark = self.is_dark();
        let lifts = self.lifts();
        let grounds = self.grounds();
        let is_solid = self.window.len() == 1 && self.veils.page.a == 1.0;
        let middle = |points: &[Color]| points[points.len() / 2];
        let (sidebar, page) = (middle(&grounds.sidebar), middle(&grounds.page));
        // Over a gradient the surfaces let it through.
        let on = |color: Color, ground: Color| if is_solid { color.over(ground) } else { color };
        let ink = |strength: f32| lifts.ink.alpha(strength);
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
        backdrop::set(&mut design, &self.window, self.direction, self.veils);

        // The conversation, as an opaque color.
        paint(&mut design.neutral, page, body, on(ink(lifts.line), page));
        // Floating boxes on the page: the composer, the user bar, the sign-in card.
        paint(
            &mut design.card,
            on(lifts.card, page),
            body,
            on(ink(lifts.card_line), page),
        );
        // Menus, pickers and dialogs, which cover other content.
        paint(
            &mut design.popover,
            lifts.popover.over(page),
            body,
            ink(lifts.popover_line).over(page),
        );
        // Chips and icon tiles.
        paint(
            &mut design.secondary,
            on(ink(lifts.secondary), page),
            body,
            on(ink(lifts.line * 1.2), page),
        );
        // Controls under the pointer, and text that stays in the background.
        paint(
            &mut design.muted,
            on(ink(lifts.muted), page),
            muted,
            on(ink(lifts.card_line), page),
        );
        // What is under the pointer in a menu, a list or a dialog.
        paint(
            &mut design.accent,
            ink(HOVER),
            body,
            ink(lifts.popover_line),
        );
        // Something the signed-in person chose. No role of icedcn is meant for
        // it, and this pair belongs to a sidebar of its own that Canard has no
        // use for.
        let accent = roles.primary.0;
        let own = accent.alpha(if is_dark { 0.28 } else { 0.14 });
        let own_grounds: Vec<Color> = grounds.all.iter().map(|under| own.over(*under)).collect();
        let shade = if is_dark { 0.85 } else { 0.45 };
        let own_ink = Color {
            l: shade,
            c: accent.c.min(if is_dark { 0.07 } else { 0.16 }),
            ..accent
        };
        design.sidebar.primary.base = on(own, page);
        design.sidebar.primary.foreground =
            contrast::readable(own_ink, &own_grounds, self.mode, contrast::TEXT);
        paint(
            &mut design.code,
            on(roles.code, page),
            body,
            on(ink(lifts.popover_line), page),
        );

        for (role, (color, ink)) in [
            (&mut design.primary, roles.primary),
            (&mut design.destructive, roles.danger),
            // These two only mark a presence or a mention.
            (&mut design.success, (roles.success, Color::WHITE)),
            (&mut design.warning, (roles.warning, Color::WHITE)),
        ] {
            paint(role, color, ink, color);
        }
        design.primary.tint_text = roles.link;
        design.destructive.tint_text = roles.danger_text;
        design.neutral.ring = roles.focus;

        design.sidebar.background = sidebar;
        design.sidebar.foreground = title;
        // The selected row.
        design.sidebar.accent.base = on(ink(lifts.selected), sidebar);
        design.sidebar.accent.foreground = title;
        design.sidebar.border = on(ink(lifts.line), sidebar);
        design.input = on(ink(lifts.input), page);

        self.code.dress(&mut design, &roles.swatches);
        if self.code != code::Colors::NONE {
            // Code within a line that was colored once stays so for a theme of
            // the same name.
            design.name = format!("{} {:?}", self.id, design.code);
        }
        let inks = self
            .code
            .inks(&design, &roles.swatches, &grounds.page, self.mode);

        // A light accent behind light text has to stay faint.
        let selection = (0..=9_u8)
            .map(|step| accent.alpha(if is_dark { 0.45 } else { 0.25 } - 0.03 * f32::from(step)))
            .find(|wash| contrast::ratio(body, wash.over(page)) >= contrast::TEXT)
            .unwrap_or(Color::TRANSPARENT);
        design.radii = Some(Radii {
            control: RADIUS,
            overlay: RADIUS,
            card: RADIUS,
        });
        design.controls = Some(Controls {
            shadow: Color::BLACK.alpha(if is_dark { 0.35 } else { 0.16 }),
            // Behind a dialog.
            scrim: Color::BLACK.alpha(if is_dark { 0.6 } else { 0.4 }),
            selection,
            on_action_hover: design.primary.foreground,
            edge: 1.0,
        });
        (design, inks)
    }
}

fn paint(role: &mut Palette, base: Color, foreground: Color, border: Color) {
    role.base = base;
    role.foreground = foreground;
    role.border = border;
    role.tint_text = foreground;
    role.ring = border;
}
