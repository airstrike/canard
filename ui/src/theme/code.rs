//! The colors of code, which can come from another theme than the rest.

mod kind;
mod published;

use std::sync::Arc;

use icedcn::{Color, Design};

use super::contrast;
use super::scheme::{Mode, Tint};
use crate::Theme;

pub(crate) use kind::Kind;
pub(crate) use published::known;
pub use published::{PUBLISHED, Published, find};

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

    /// The kind that has its color.
    fn kind(self) -> Option<Kind> {
        Some(match self {
            Self::Keywords => Kind::Keyword,
            Self::Functions => Kind::Function,
            Self::Types => Kind::Type,
            Self::Strings => Kind::String,
            Self::Values => Kind::Number,
            Self::Comments => Kind::Comment,
            Self::Background => return None,
        })
    }

    /// The part whose [`kind`](Self::kind) this is.
    fn of(kind: Kind) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.kind() == Some(kind))
    }
}

/// Colors of one's own for code. What is not chosen goes with the theme of the
/// app.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Custom {
    /// The theme they are a copy of, whose finer kinds stay for as long as the
    /// part they belong to does.
    base: Option<&'static Published>,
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
        *self = self.copied_from(self.base);
    }

    /// The published theme these colors were copied from, if some still are.
    pub fn base(&self) -> Option<&'static Published> {
        self.base
    }

    /// The same colors as a copy of `base`, or of nothing if none of them is
    /// from there.
    #[must_use]
    pub fn copied_from(mut self, base: Option<&'static Published>) -> Self {
        self.base = base;
        if !Part::ALL.into_iter().any(|part| self.is_copied(part)) {
            self.base = None;
        }
        self
    }

    /// Whether a part is as in the theme that was copied.
    fn is_copied(&self, part: Part) -> bool {
        self.base
            .is_some_and(|base| self.get(part) == Some(base.tint(part)))
    }

    fn source(&self, part: Part) -> Source {
        match self.get(part) {
            Some(_) if self.is_copied(part) => Source::Base,
            Some(tint) => Source::Own(tint.color()),
            None => Source::Theme,
        }
    }
}

impl From<&'static Published> for Custom {
    /// Go on from the colors of a published theme.
    fn from(theme: &'static Published) -> Self {
        Self {
            base: Some(theme),
            parts: Part::ALL.map(|part| Some(theme.tint(part))),
        }
    }
}

impl Published {
    fn tint(&self, part: Part) -> Tint {
        let number = self.inks.get(part as usize);
        Tint::of(rgb(*number.unwrap_or(&self.background)))
    }
}

/// The colors of code that go with a theme of the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Swatches {
    /// One for each part.
    Plain {
        /// In the order of [`Part`].
        parts: [Color; 6],
        /// Macros, which otherwise have the color of functions.
        macros: Option<Color>,
        /// `self`, which otherwise has the color of text.
        receiver: Option<Color>,
    },
    /// Those of the makers of the theme.
    Published(&'static Published),
}

impl Swatches {
    /// The color of a kind, or `None` for that of the text around it.
    fn ink(&self, kind: Kind) -> Option<Color> {
        match self {
            Self::Published(theme) => theme.ink(kind).map(rgb),
            Self::Plain {
                parts: [keywords, functions, types, strings, values, comments],
                macros,
                receiver,
            } => match kind {
                Kind::Arrow | Kind::Path | Kind::Colon | Kind::Bar => None,
                Kind::This | Kind::Radix => None,
                Kind::Receiver => *receiver,
                Kind::Macro | Kind::Attribute => Some(macros.unwrap_or(*functions)),
                // Types that come with the language are not like one's own.
                Kind::Library => Some(*functions),
                Kind::Primitive | Kind::SelfType => Some(*keywords),
                _ => match kind.broadest() {
                    Kind::Keyword => Some(*keywords),
                    Kind::Function => Some(*functions),
                    Kind::Type => Some(*types),
                    Kind::String => Some(*strings),
                    Kind::Number => Some(*values),
                    Kind::Comment => Some(*comments),
                    _ => None,
                },
            },
        }
    }

    /// What its inks need against the background it is made for.
    fn needed(&self) -> f32 {
        match self {
            Self::Plain { .. } => contrast::TEXT,
            Self::Published(_) => SEEN,
        }
    }

    /// The part that a kind changes with: the one whose color it has here, or
    /// else the one it is a finer kind of. What looks like text has none.
    fn part(&self, kind: Kind) -> Option<Part> {
        let own = Part::of(kind.broadest())?;
        if Part::of(kind).is_some() {
            return Some(own);
        }
        let ink = self.ink(kind);
        if ink == self.ink(Kind::Plain) {
            return None;
        }
        let is_like = |part: &Part| part.kind().is_some_and(|kind| self.ink(kind) == ink);
        Some(if is_like(&own) {
            own
        } else {
            Part::ALL.into_iter().find(is_like).unwrap_or(own)
        })
    }
}

/// The color that each kind of word has, made to be read on the background of
/// code in one theme. A block of code is drawn with these and a [`Theme`],
/// which has no room for them. Clones share them.
#[derive(Debug, Clone, PartialEq)]
pub struct Inks(Arc<[Option<Color>; Kind::COUNT]>);

impl Inks {
    /// The color of a kind, or `None` for that of the text around it.
    pub(crate) fn get(&self, kind: Kind) -> Option<Color> {
        self.0[kind as usize]
    }
}

/// Where the color of a part comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    /// The theme of the app.
    Theme,
    /// The published theme.
    Base,
    Own(Color),
}

/// The colors that code has apart from the theme around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    base: Option<&'static Published>,
    /// In the order of [`Part`].
    parts: [Source; 6],
    background: Source,
}

impl Colors {
    /// None of its own.
    pub const NONE: Self = Self {
        base: None,
        parts: [Source::Theme; 6],
        background: Source::Theme,
    };

    fn background(&self) -> Option<Color> {
        match self.background {
            Source::Theme => None,
            Source::Base => self.base.map(|base| rgb(base.background)),
            Source::Own(color) => Some(color),
        }
    }

    /// Put its background into a design that is ready but for that, with a
    /// color for text on it.
    pub(super) fn dress(&self, design: &mut Design) {
        let Some(background) = self.background() else {
            return;
        };
        let text = self
            .base
            .map_or(design.code.foreground, |base| rgb(base.text));
        let read = |grounds: &[Color]| {
            contrast::readable(text, grounds, mode_of(background), contrast::TEXT)
        };
        // Code within a line lies on the color of the edge.
        let edge = read(&[background]).alpha(0.1).over(background);
        design.code.base = background;
        design.code.foreground = read(&[background, edge]);
        design.code.border = edge;
    }

    /// The inks for a design that is [dressed](Self::dress). `usual` are those
    /// that go with the theme, and `page` is what code lies on.
    pub(super) fn inks(
        &self,
        design: &Design,
        usual: &Swatches,
        page: &[Color],
        mode: Mode,
    ) -> Inks {
        let (grounds, mode) = match self.background() {
            Some(background) => (vec![background], mode_of(background)),
            None => {
                let wash = design.code.base;
                (page.iter().map(|under| wash.over(*under)).collect(), mode)
            }
        };
        let read = |ink, needed| contrast::readable(ink, &grounds, mode, needed);
        let base = self.base.map(Swatches::Published);
        let start = base.as_ref().unwrap_or(usual);
        let ink = |kind: Kind| {
            if kind == Kind::Invalid {
                return Some(read(design.destructive.tint_text, contrast::TEXT));
            }
            let source = start
                .part(kind)
                .map_or(Source::Base, |part| self.parts[part as usize]);
            let (swatches, own) = match source {
                Source::Base => (start, None),
                Source::Theme => (usual, None),
                Source::Own(color) => (start, Some(color)),
            };
            if let Some(own) = own {
                return Some(read(own, contrast::TEXT));
            }
            let needed = match self.background {
                Source::Own(_) => contrast::TEXT,
                _ => swatches.needed(),
            };
            swatches.ink(kind).map(|ink| read(ink, needed))
        };
        Inks(Arc::new(Kind::ALL.map(ink)))
    }
}

/// Whether text on this background is that of a light or of a dark theme.
fn mode_of(background: Color) -> Mode {
    let [white, black] = [Color::WHITE, Color::BLACK].map(|ink| contrast::ratio(ink, background));
    if white >= black {
        Mode::Dark
    } else {
        Mode::Light
    }
}

impl From<&'static Published> for Colors {
    /// They stay as they are, but for the few that can hardly be seen.
    fn from(theme: &'static Published) -> Self {
        Self {
            base: Some(theme),
            parts: [Source::Base; 6],
            background: Source::Base,
        }
    }
}

impl From<Custom> for Colors {
    fn from(custom: Custom) -> Self {
        let [parts @ .., background] = Part::ALL.map(|part| custom.source(part));
        Self {
            base: custom.base,
            parts,
            background,
        }
    }
}

/// What the inks of a published theme need. Some of them ask for less than
/// other text, above all for comments.
pub(super) const SEEN: f32 = 3.0;

/// The color that a part has now.
pub fn tint(theme: &Theme, inks: &Inks, part: Part) -> Tint {
    Tint::of(match part.kind() {
        Some(kind) => inks.get(kind).unwrap_or(theme.code.foreground),
        None => theme.code.base.over(theme.neutral.base),
    })
}

/// A color as it is written in the files of a theme: `0xRRGGBB`.
fn rgb(number: u32) -> Color {
    Color::from_srgb(iced::Color::from_packed_rgb8(number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;
    use crate::theme::scheme::{self, Family};

    fn dressed(scheme: &Scheme, colors: impl Into<Colors>) -> (Theme, Inks) {
        scheme.clone().with_code(colors.into()).wear()
    }

    fn schemes() -> impl Iterator<Item = Scheme> {
        let schemes = Family::ALL.into_iter().flat_map(Family::schemes);
        schemes.flat_map(|it| [false, true].map(|is_on| it.clone().with_gradient(is_on)))
    }

    /// Every ink with what is behind it, and what it needs.
    fn check((theme, inks): &(Theme, Inks), page: &[Color], needed: f32) {
        let code = &theme.code;
        let on = |fill: Color| -> Vec<Color> { page.iter().map(|page| fill.over(*page)).collect() };
        for kind in Kind::ALL {
            let needed = match kind {
                Kind::Invalid => contrast::TEXT,
                _ => needed,
            };
            if let Some(ink) = inks.get(kind) {
                assert!(contrast::worst(ink, &on(code.base)) >= needed, "{kind:?}");
            }
        }
        for ground in [code.base, code.border] {
            assert!(contrast::worst(code.foreground, &on(ground)) >= contrast::TEXT);
        }
    }

    fn with(part: Part, tint: Tint) -> Custom {
        let mut custom = Custom::default();
        custom.set(part, Some(tint));
        custom
    }

    #[test]
    fn code_can_be_read_in_every_mix_of_themes() {
        for scheme in schemes() {
            let page = scheme.grounds().page;
            let has_makers = matches!(scheme.swatches(), Some(Swatches::Published(_)));
            let needed = if has_makers { SEEN } else { contrast::TEXT };
            check(&scheme.wear(), &page, needed);
            for published in &PUBLISHED {
                check(&dressed(&scheme, published), &page, SEEN);
            }
            for part in Part::ALL {
                for lightness in [0.0, 0.5, 1.0] {
                    let tint = Tint::new(30.0, 0.7, lightness);
                    let worn = dressed(&scheme, with(part, tint));
                    let is_ground = part == Part::Background;
                    let needed = if is_ground { contrast::TEXT } else { needed };
                    check(&worn, &page, needed);
                    if let Some(kind) = part.kind() {
                        let own = worn.1.get(kind).unwrap();
                        let ground: Vec<Color> =
                            page.iter().map(|it| worn.0.code.base.over(*it)).collect();
                        assert!(contrast::worst(own, &ground) >= contrast::TEXT);
                    }
                }
            }
        }
    }

    /// A published ink, moved only if it can hardly be seen on `grounds`.
    fn seen(ink: u32, grounds: &[Color], mode: Mode) -> Color {
        let ink = rgb(ink);
        if contrast::worst(ink, grounds) >= SEEN {
            ink
        } else {
            contrast::readable(ink, grounds, mode, SEEN)
        }
    }

    #[test]
    fn a_published_theme_keeps_its_colors_in_any_other() {
        for id in ["canard", "light", "classic-nord", "paper-light"] {
            for published in &PUBLISHED {
                let (theme, inks) = dressed(&scheme::find(id).unwrap(), published);
                let ground = rgb(published.background);
                assert_eq!(theme.code.base, ground);
                for kind in Kind::ALL.into_iter().filter(|it| *it != Kind::Invalid) {
                    let wanted = seen(published.ink(kind).unwrap(), &[ground], published.mode);
                    assert_eq!(inks.get(kind), Some(wanted), "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn a_copy_looks_like_the_theme_until_a_part_changes() {
        let ash = scheme::ASH;
        for published in &PUBLISHED {
            let mut custom = Custom::from(published);
            let (theme, inks) = dressed(&ash, published);
            let (copy, copied) = dressed(&ash, custom);
            assert_eq!(copied, inks, "{}", published.name);
            assert_eq!(copy.code, theme.code, "{}", published.name);

            custom.set(Part::Strings, Some(Tint::new(30.0, 0.7, 0.8)));
            let (_, changed) = dressed(&ash, custom);
            for kind in Kind::ALL {
                let part = Swatches::Published(published).part(kind);
                let is_same = changed.get(kind) == inks.get(kind);
                assert_eq!(is_same, part != Some(Part::Strings), "{kind:?}");
            }
            assert_ne!(changed.get(Kind::String), inks.get(Kind::String));
        }
    }

    #[test]
    fn a_part_takes_its_finer_kinds_along() {
        let dracula = scheme::find("classic-dracula").unwrap();
        let (_, before) = dracula.wear();
        let tint = Tint::new(200.0, 0.7, 0.8);
        let (_, inks) = dressed(&dracula, with(Part::Types, tint));
        for kind in [Kind::Type, Kind::Library, Kind::Primitive, Kind::Declared] {
            assert_eq!(inks.get(kind), inks.get(Kind::Type));
            assert_ne!(inks.get(kind), before.get(kind));
        }
        // Escapes are pink there like keywords, and variants like text.
        for kind in [Kind::Escape, Kind::Variant, Kind::Keyword, Kind::Parameter] {
            assert_eq!(inks.get(kind), before.get(kind));
        }
        let (_, inks) = dressed(&dracula, with(Part::Keywords, tint));
        for kind in [Kind::Storage, Kind::Escape, Kind::Operator, Kind::Colon] {
            assert_eq!(inks.get(kind), inks.get(Kind::Keyword));
        }
    }

    #[test]
    fn a_copy_that_changed_all_over_is_none_anymore() {
        let mut custom = Custom::from(&PUBLISHED[0]);
        for part in Part::ALL {
            assert!(custom.base().is_some());
            custom.set(part, None);
        }
        assert_eq!(custom, Custom::default());
    }

    #[test]
    fn code_on_paper_has_the_colors_of_paper() {
        let paper = scheme::find("paper-light").unwrap();
        for has_gradient in [false, true] {
            let inks = Inks::from(&paper.clone().with_gradient(has_gradient));
            for (kind, wanted) in [
                (Kind::Keyword, 0x5a5751),
                (Kind::Function, 0x1e5fa8),
                (Kind::Type, 0x2b2620),
                (Kind::String, 0x216609),
                (Kind::Constant, 0xa55000),
                (Kind::Macro, 0x5c21a5),
                (Kind::Comment, 0x6a6760),
            ] {
                assert_eq!(inks.get(kind), Some(rgb(wanted)), "{kind:?}");
            }
        }
    }

    #[test]
    fn only_a_few_themes_without_makers_have_a_color_for_self() {
        let having = [
            "paper-light",
            "paper-dark",
            "icedcn-light",
            "icedcn-dark",
            "icedcn-darker",
        ];
        for scheme in schemes() {
            if let Some(Swatches::Published(_)) = scheme.swatches() {
                continue;
            }
            let has_one = Inks::from(&scheme).get(Kind::Receiver).is_some();
            assert_eq!(has_one, having.contains(&&*scheme.id), "{}", scheme.id);
        }
    }

    #[test]
    fn macros_have_the_color_of_functions_unless_a_theme_says_otherwise() {
        let is_same = |inks: &Inks| inks.get(Kind::Macro) == inks.get(Kind::Function);
        for scheme in schemes() {
            if let Some(Swatches::Published(_)) = scheme.swatches() {
                continue;
            }
            assert_eq!(is_same(&(&scheme).into()), scheme.id != "paper-light");
            let own = with(Part::Functions, Tint::new(30.0, 0.7, 0.4));
            assert!(is_same(&dressed(&scheme, own).1));
        }
    }

    #[test]
    fn only_what_is_chosen_leaves_the_theme() {
        let ash = scheme::ASH;
        let (plain, usual) = ash.wear();
        let same = dressed(&ash, Custom::default());
        assert!(same.0.design() == plain.design() && same.1 == usual);
        let own = with(Part::Strings, Tint::new(30.0, 0.7, 0.8));
        let (theme, inks) = dressed(&ash, own);
        assert_ne!(inks.get(Kind::String), usual.get(Kind::String));
        assert_eq!(inks.get(Kind::Keyword), usual.get(Kind::Keyword));
        assert_eq!(theme.code, plain.code);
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
