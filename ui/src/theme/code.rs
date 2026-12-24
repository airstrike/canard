//! The colors of code, which can come from another theme than the rest of the
//! app.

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

/// A part of code whose color the user can change in the settings.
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

    /// The name of this part in the settings.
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

    /// The kind of word that has this part's color. `None` for the background.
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

    /// The part whose [`kind`](Self::kind) is `kind`.
    fn of(kind: Kind) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.kind() == Some(kind))
    }
}

/// The user's own colors for code. Parts without a color use the one that goes
/// with the theme of the app.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Custom {
    /// The published theme that these colors were copied from. The kinds that
    /// it colors apart from the seven parts keep its colors, for as long as
    /// their part does.
    base: Option<&'static Published>,
    /// One color per part, in the order of [`Part`].
    parts: [Option<Tint>; 7],
}

impl Custom {
    /// The color that the user set for a part.
    pub fn get(&self, part: Part) -> Option<Tint> {
        self.parts[part as usize]
    }

    /// Set the color of a part. `None` goes back to the color of the theme.
    pub fn set(&mut self, part: Part, tint: Option<Tint>) {
        self.parts[part as usize] = tint;
        *self = self.copied_from(self.base);
    }

    /// The published theme these colors were copied from, if any part still has
    /// its color.
    pub fn base(&self) -> Option<&'static Published> {
        self.base
    }

    /// Set `base` as the theme that these colors were copied from, or `None` if
    /// none of them match it.
    #[must_use]
    pub fn copied_from(mut self, base: Option<&'static Published>) -> Self {
        self.base = base;
        if !Part::ALL.into_iter().any(|part| self.is_copied(part)) {
            self.base = None;
        }
        self
    }

    /// Whether a part still has the color of the theme it was copied from.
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
    /// Start from the colors of a published theme.
    fn from(theme: &'static Published) -> Self {
        Self {
            base: Some(theme),
            parts: Part::ALL.map(|part| Some(theme.tint(part))),
        }
    }
}

impl Published {
    fn tint(&self, part: Part) -> Tint {
        let number = self.colors.get(part as usize);
        Tint::of(rgb(*number.unwrap_or(&self.background)))
    }
}

/// The colors of code that go with a theme of the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Swatches {
    /// One color for each part.
    Plain {
        /// In the order of [`Part`].
        parts: [Color; 6],
        /// The color of macros. `None` uses the color of functions.
        macros: Option<Color>,
        /// The color of `self`. `None` uses the color of text.
        receiver: Option<Color>,
    },
    /// The colors that the authors of the theme published.
    Published(&'static Published),
}

impl Swatches {
    /// The color of a kind, or `None` for the color of the text around it.
    fn color(&self, kind: Kind) -> Option<Color> {
        match self {
            Self::Published(theme) => theme.color(kind).map(rgb),
            Self::Plain {
                parts: [keywords, functions, types, strings, values, comments],
                macros,
                receiver,
            } => match kind {
                Kind::Arrow | Kind::Path | Kind::Colon | Kind::Bar => None,
                Kind::This | Kind::Radix => None,
                Kind::Receiver => *receiver,
                Kind::Macro | Kind::Attribute => Some(macros.unwrap_or(*functions)),
                // Types of the standard library look different from those of
                // the project.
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

    /// The part that this kind changes color with: the one whose color it has
    /// here, or else the one that its [broader](Kind::broader) kind belongs to.
    /// `None` for kinds in the text color.
    fn part(&self, kind: Kind) -> Option<Part> {
        let own = Part::of(kind.broadest())?;
        if Part::of(kind).is_some() {
            return Some(own);
        }
        let color = self.color(kind);
        if color == self.color(Kind::Plain) {
            return None;
        }
        let is_like = |part: &Part| part.kind().is_some_and(|kind| self.color(kind) == color);
        Some(if is_like(&own) {
            own
        } else {
            Part::ALL.into_iter().find(is_like).unwrap_or(own)
        })
    }
}

/// The color of each kind of word in code. The colors of a published theme stay
/// exactly as published. All others are adjusted to be readable on the
/// background of code. A code block is drawn with these and a [`Theme`], which
/// can't hold so many colors. Clones share the same data.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette(Arc<[Option<Color>; Kind::COUNT]>);

impl Palette {
    /// The color of a kind, or `None` for the color of the text around it.
    pub(crate) fn get(&self, kind: Kind) -> Option<Color> {
        self.0[kind as usize]
    }
}

/// Where the color of a part comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    /// The theme of the app.
    Theme,
    /// The published theme that the colors were copied from.
    Base,
    Own(Color),
}

/// The colors of code that differ from the theme of the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    base: Option<&'static Published>,
    /// In the order of [`Part`].
    parts: [Source; 6],
    background: Source,
}

impl Colors {
    /// No colors of its own: code goes with the theme of the app.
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

    /// Set the background of code in a `design` that is otherwise complete,
    /// with a text color that is readable on it. `usual` are the code colors
    /// that go with the theme.
    pub(super) fn apply(&self, design: &mut Design, usual: &Swatches) {
        let Some(background) = self.background() else {
            if let Swatches::Published(theme) = usual {
                design.code.foreground = rgb(theme.text);
            }
            return;
        };
        let text = self
            .base
            .map_or(design.code.foreground, |base| rgb(base.text));
        let read = |grounds: &[Color]| match self.background {
            // Exactly as its authors published it.
            Source::Base => text,
            _ => contrast::readable(text, grounds, mode_of(background), contrast::TEXT),
        };
        // iced draws the background of inline code in the border color.
        let edge = read(&[background]).alpha(0.1).over(background);
        design.code.base = background;
        design.code.foreground = read(&[background, edge]);
        design.code.border = edge;
    }

    /// The word colors for a design after [`apply`](Self::apply). `usual` are
    /// the code colors that go with the theme, and `page` is the background
    /// below a code block.
    pub(super) fn palette(
        &self,
        design: &Design,
        usual: &Swatches,
        page: &[Color],
        mode: Mode,
    ) -> Palette {
        let (grounds, mode) = match self.background() {
            Some(background) => (vec![background], mode_of(background)),
            None => {
                let wash = design.code.base;
                (page.iter().map(|under| wash.over(*under)).collect(), mode)
            }
        };
        let read = |color| contrast::readable(color, &grounds, mode, contrast::TEXT);
        let base = self.base.map(Swatches::Published);
        let start = base.as_ref().unwrap_or(usual);
        let color = |kind: Kind| {
            if kind == Kind::Invalid {
                return Some(read(design.destructive.tint_text));
            }
            let source = start
                .part(kind)
                .map_or(Source::Base, |part| self.parts[part as usize]);
            let swatches = match source {
                Source::Base => start,
                Source::Theme => usual,
                Source::Own(color) => return Some(read(color)),
            };
            // On the background of their own theme, colors keep the contrast
            // that the authors chose, even if it is low. On any other
            // background they could be invisible.
            let is_original = match self.background {
                Source::Theme => swatches == usual,
                Source::Base => swatches == start,
                Source::Own(_) => false,
            };
            let color = swatches.color(kind)?;
            Some(match swatches {
                Swatches::Published(_) if is_original => color,
                _ => read(color),
            })
        };
        Palette(Arc::new(Kind::ALL.map(color)))
    }
}

/// Whether this background needs the text color of a light or of a dark theme.
fn mode_of(background: Color) -> Mode {
    let [white, black] =
        [Color::WHITE, Color::BLACK].map(|color| contrast::ratio(color, background));
    if white >= black {
        Mode::Dark
    } else {
        Mode::Light
    }
}

impl From<&'static Published> for Colors {
    /// All colors stay as published.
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

/// The current color of a part, to start from in the color picker.
pub fn tint(theme: &Theme, palette: &Palette, part: Part) -> Tint {
    Tint::of(match part.kind() {
        Some(kind) => palette.get(kind).unwrap_or(theme.code.foreground),
        None => theme.code.base.over(theme.neutral.base),
    })
}

/// Parse a color as theme files write it: `0xRRGGBB`.
fn rgb(number: u32) -> Color {
    Color::from_srgb(iced::Color::from_packed_rgb8(number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;
    use crate::theme::scheme::{self, Family};

    fn build(scheme: &Scheme, colors: impl Into<Colors>) -> (Theme, Palette) {
        scheme.clone().with_code(colors.into()).build()
    }

    fn schemes() -> impl Iterator<Item = Scheme> {
        let schemes = Family::ALL.into_iter().flat_map(Family::schemes);
        schemes.flat_map(|it| [false, true].map(|is_on| it.clone().with_gradient(is_on)))
    }

    /// Check the contrast of every color with its background. Colors that are the
    /// same as in `makers`, the published theme, may have less.
    fn check((theme, palette): &(Theme, Palette), page: &[Color], makers: Option<&Published>) {
        let code = &theme.code;
        let on = |fill: Color| -> Vec<Color> { page.iter().map(|page| fill.over(*page)).collect() };
        for kind in Kind::ALL {
            let theirs = makers.and_then(|it| it.color(kind)).map(rgb);
            if let Some(color) = palette.get(kind)
                && Some(color) != theirs
            {
                assert!(
                    contrast::worst(color, &on(code.base)) >= contrast::TEXT,
                    "{kind:?}"
                );
            }
        }
        if makers.is_some_and(|it| code.foreground == rgb(it.text)) {
            return;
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
            let makers = match scheme.swatches() {
                Some(Swatches::Published(theme)) => Some(theme),
                _ => None,
            };
            check(&scheme.build(), &page, makers);
            for published in &PUBLISHED {
                check(&build(&scheme, published), &page, Some(published));
                if makers == Some(published) {
                    continue;
                }
                // The published colors on another background than their own.
                let mut custom = Custom::from(published);
                custom.set(Part::Background, None);
                check(&build(&scheme, custom), &page, makers);
                let mut custom = Custom::from(published);
                custom.set(Part::Strings, None);
                let built = build(&scheme, custom);
                let ground = [built.0.code.base];
                let string = built.1.get(Kind::String).unwrap();
                assert!(contrast::worst(string, &ground) >= contrast::TEXT);
            }
            for part in Part::ALL {
                for lightness in [0.0, 0.5, 1.0] {
                    let tint = Tint::new(30.0, 0.7, lightness);
                    let built = build(&scheme, with(part, tint));
                    let is_ground = part == Part::Background;
                    check(&built, &page, makers.filter(|_| !is_ground));
                    if let Some(kind) = part.kind() {
                        let own = built.1.get(kind).unwrap();
                        let ground: Vec<Color> =
                            page.iter().map(|it| built.0.code.base.over(*it)).collect();
                        assert!(contrast::worst(own, &ground) >= contrast::TEXT);
                    }
                }
            }
        }
    }

    #[test]
    fn a_published_theme_keeps_its_colors_in_any_other() {
        for id in ["canard", "light", "classic-nord", "paper-light"] {
            for published in &PUBLISHED {
                let (theme, palette) = build(&scheme::find(id).unwrap(), published);
                assert_eq!(theme.code.base, rgb(published.background));
                assert_exact(published, &theme, &palette);
            }
        }
    }

    fn assert_exact(published: &Published, theme: &Theme, palette: &Palette) {
        for kind in Kind::ALL.into_iter().filter(|it| *it != Kind::Invalid) {
            let wanted = published.color(kind).map(rgb);
            assert_eq!(palette.get(kind), wanted, "{kind:?} in {}", published.name);
        }
        assert_eq!(theme.code.foreground, rgb(published.text));
    }

    #[test]
    fn a_classic_theme_has_the_colors_of_its_makers() {
        let mut count = 0;
        for scheme in schemes() {
            if let Some(Swatches::Published(published)) = scheme.swatches() {
                let (theme, palette) = scheme.build();
                assert_exact(published, &theme, &palette);
                count += 1;
            }
        }
        assert_eq!(count, 2 * 22);
    }

    #[test]
    fn a_copy_looks_like_the_theme_until_a_part_changes() {
        let ash = scheme::ASH;
        for published in &PUBLISHED {
            let mut custom = Custom::from(published);
            let (theme, palette) = build(&ash, published);
            let (copy, copied) = build(&ash, custom);
            assert_eq!(copied, palette, "{}", published.name);
            assert_eq!(copy.code, theme.code, "{}", published.name);

            custom.set(Part::Strings, Some(Tint::new(30.0, 0.7, 0.8)));
            let (_, changed) = build(&ash, custom);
            for kind in Kind::ALL {
                let part = Swatches::Published(published).part(kind);
                let is_same = changed.get(kind) == palette.get(kind);
                assert_eq!(is_same, part != Some(Part::Strings), "{kind:?}");
            }
            assert_ne!(changed.get(Kind::String), palette.get(Kind::String));
        }
    }

    #[test]
    fn a_color_also_applies_to_the_finer_kinds() {
        let dracula = scheme::find("classic-dracula").unwrap();
        let (_, before) = dracula.build();
        let tint = Tint::new(200.0, 0.7, 0.8);
        let (_, palette) = build(&dracula, with(Part::Types, tint));
        for kind in [Kind::Type, Kind::Library, Kind::Primitive, Kind::Declared] {
            assert_eq!(palette.get(kind), palette.get(Kind::Type));
            assert_ne!(palette.get(kind), before.get(kind));
        }
        // Escapes are pink there like keywords, and variants like text.
        for kind in [Kind::Escape, Kind::Variant, Kind::Keyword, Kind::Parameter] {
            assert_eq!(palette.get(kind), before.get(kind));
        }
        let (_, palette) = build(&dracula, with(Part::Keywords, tint));
        for kind in [Kind::Storage, Kind::Escape, Kind::Operator, Kind::Colon] {
            assert_eq!(palette.get(kind), palette.get(Kind::Keyword));
        }
    }

    #[test]
    fn a_copy_without_any_original_color_has_no_base() {
        let mut custom = Custom::from(&PUBLISHED[0]);
        for part in Part::ALL {
            assert!(custom.base().is_some());
            custom.set(part, None);
        }
        assert_eq!(custom, Custom::default());
    }

    #[test]
    fn code_in_a_light_theme_has_light_theme_colors() {
        let paper = scheme::find("paper-light").unwrap();
        for has_gradient in [false, true] {
            let palette = Palette::from(&paper.clone().with_gradient(has_gradient));
            for (kind, wanted) in [
                (Kind::Keyword, 0x5a5751),
                (Kind::Function, 0x1e5fa8),
                (Kind::Type, 0x2b2620),
                (Kind::String, 0x216609),
                (Kind::Constant, 0xa55000),
                (Kind::Macro, 0x5c21a5),
                (Kind::Comment, 0x6a6760),
            ] {
                assert_eq!(palette.get(kind), Some(rgb(wanted)), "{kind:?}");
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
            let has_one = Palette::from(&scheme).get(Kind::Receiver).is_some();
            assert_eq!(has_one, having.contains(&&*scheme.id), "{}", scheme.id);
        }
    }

    #[test]
    fn macros_have_the_color_of_functions_unless_a_theme_says_otherwise() {
        let is_same = |palette: &Palette| palette.get(Kind::Macro) == palette.get(Kind::Function);
        for scheme in schemes() {
            if let Some(Swatches::Published(_)) = scheme.swatches() {
                continue;
            }
            assert_eq!(is_same(&(&scheme).into()), scheme.id != "paper-light");
            let own = with(Part::Functions, Tint::new(30.0, 0.7, 0.4));
            assert!(is_same(&build(&scheme, own).1));
        }
    }

    #[test]
    fn only_what_is_chosen_leaves_the_theme() {
        let ash = scheme::ASH;
        let (plain, usual) = ash.build();
        let same = build(&ash, Custom::default());
        assert!(same.0.design() == plain.design() && same.1 == usual);
        let own = with(Part::Strings, Tint::new(30.0, 0.7, 0.8));
        let (theme, palette) = build(&ash, own);
        assert_ne!(palette.get(Kind::String), usual.get(Kind::String));
        assert_eq!(palette.get(Kind::Keyword), usual.get(Kind::Keyword));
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
