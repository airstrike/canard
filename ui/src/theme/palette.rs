//! Colors that are worked out from a theme: for code, people and ranks.

use icedcn::{Color, Radii, Theme};

use super::scheme::Mode;
use super::{backdrop, contrast};
use crate::component::Rank;

/// The theme as Markdown reads it. It paints inline code on the `muted` role,
/// which the controls use for hover, and rounds it like a control.
pub(crate) fn markdown(theme: &Theme) -> Theme {
    let mut design = theme.design().clone();
    design.muted.base = design.code.border;
    design.neutral.foreground = design.code.foreground;
    design.radii = design.radii.map(|radii| Radii {
        control: 4.0,
        ..radii
    });
    design.into()
}

/// What is behind a row under the pointer.
pub(crate) fn lit(theme: &Theme) -> Color {
    theme.neutral.foreground.alpha(0.06)
}

/// The color of a mention, or `None` for the text color, and of what is behind
/// it.
pub(crate) fn mention(theme: &Theme, is_quiet: bool) -> (Option<Color>, Color) {
    if is_quiet {
        (None, theme.muted.foreground.alpha(0.12))
    } else {
        let accent = mark(theme);
        let ground = accent.alpha(0.2);
        let (mode, step) = if theme.neutral.is_dark {
            (Mode::Dark, 0.1)
        } else {
            (Mode::Light, -0.06)
        };
        // A little further from the page than a link.
        let link = theme.primary.tint_text;
        let ink = Color {
            l: (link.l + step).clamp(0.0, 1.0),
            c: link.c * 0.8,
            ..link
        };
        // It also stands on what mentions the signed-in person or is answered.
        let page = theme.neutral.base;
        let called = theme.warning.base.alpha(CALL).over(page);
        let answered = answer(theme).over(page);
        let card = theme.card.base.over(page);
        let grounds = [page, called, answered, card].map(|it| ground.over(it));
        (
            Some(contrast::readable(ink, &grounds, mode, contrast::TEXT)),
            ground,
        )
    }
}

/// The color of a mention under the pointer: what fills it, and its words.
pub(crate) fn lit_mention(theme: &Theme) -> (Color, Color) {
    let inks = [theme.primary.foreground, Color::WHITE];
    contrast::filled(mark(theme), inks)
}

/// How much color is behind a message that mentions the signed-in person. The
/// bar at its edge says it, and the name in it has to stand out.
pub(super) const CALL: f32 = 0.04;

/// What is behind a message while a reply to it is written. Its bar and its
/// width tell it from others, so it can be as faint as the text on it needs.
pub(crate) fn answer(theme: &Theme) -> Color {
    let accent = mark(theme);
    let inks = [
        theme.neutral.foreground,
        theme.muted.foreground,
        theme.primary.tint_text,
    ];
    let ends = backdrop::page_ends(theme);
    let is_readable = |wash: &Color| {
        let grounds = ends.map(|end| wash.over(end));
        let mut worst = inks.iter().map(|ink| contrast::worst(*ink, &grounds));
        worst.all(|ratio| ratio >= contrast::TEXT)
    };
    let mut washes = (3..=10_u8).rev();
    washes
        .find_map(|percent| {
            let wash = accent.alpha(f32::from(percent) / 100.0);
            Some(wash).filter(is_readable)
        })
        .unwrap_or(accent.alpha(0.03))
}

/// What is behind the bar along the top of a card. It is darker than the card
/// in every theme.
pub(crate) fn strip(theme: &Theme) -> Color {
    if theme.neutral.is_dark {
        Color::BLACK.alpha(0.35)
    } else {
        theme.muted.base
    }
}

/// The color of a link that is code, for a theme of [`markdown`]. Code can have
/// a ground of its own that the color of links is not made for.
pub(crate) fn code_link(theme: &Theme) -> Color {
    let ground = theme.code.border.over(theme.neutral.base);
    let link = theme.primary.tint_text;
    if contrast::ratio(link, ground) >= contrast::TEXT {
        link
    } else {
        theme.code.foreground
    }
}

/// A color that is always the same for the same person, readable as text on
/// the theme's page and behind white initials.
pub(crate) fn peer(theme: &Theme, id: i64) -> Color {
    const HUES: [f32; 12] = [
        20.0, 45.0, 75.0, 110.0, 145.0, 170.0, 200.0, 230.0, 260.0, 290.0, 320.0, 350.0,
    ];
    let hue = HUES[(id.unsigned_abs() as usize) % HUES.len()];
    if theme.neutral.is_dark {
        icedcn::oklch(0.74, 0.12, hue)
    } else {
        icedcn::oklch(0.48, 0.14, hue)
    }
}

/// The color of those who run the organization, by rank.
pub(crate) fn rank(theme: &Theme, rank: Rank) -> Color {
    let (hue, chroma) = match rank {
        Rank::Owner => (85.0, 0.15),
        Rank::Administrator => (15.0, 0.16),
        Rank::Moderator => (165.0, 0.13),
    };
    let lightness = if theme.neutral.is_dark { 0.78 } else { 0.5 };
    icedcn::oklch(lightness, chroma, hue)
}

/// [`rank`] as a calm surface.
pub(crate) fn rank_fill(theme: &Theme, rank: Rank) -> Color {
    let color = self::rank(theme, rank);
    Color {
        l: 0.6,
        c: color.c * 0.75,
        ..color
    }
}

/// The accent where nothing but its color tells what is chosen. One that is as
/// dark as the page gives way to the color of links.
pub(crate) fn mark(theme: &Theme) -> Color {
    let accent = theme.primary.base;
    if contrast::ratio(accent, theme.neutral.base) < 1.8 {
        theme.primary.tint_text
    } else {
        accent
    }
}

/// Behind text that is selected in a field.
pub(crate) fn selection(theme: &Theme) -> Color {
    match theme.controls {
        Some(controls) if theme.neutral.is_dark => controls.selection,
        _ => theme.primary.base.alpha(0.45),
    }
}

/// What the bar above a page puts over it: a small step that looks as large in
/// every theme, except on black, where there is hardly room for one.
pub(crate) fn bar(theme: &Theme) -> Color {
    /// The strongest that it gets.
    const MOST: f32 = 0.1;
    /// Black dims a color by about as much as the color is light.
    const STEP: f32 = 0.0248;

    let lightness = theme.neutral.base.l.max(STEP);
    Color::BLACK.alpha((STEP / lightness).min(MOST))
}

/// What is left of a color of its own, such as that of code, in a message that
/// is on its way. The words around it lose about as much.
pub(crate) const DIM: f32 = 0.55;

/// Halfway between ordinary and muted text.
pub(crate) fn soft(theme: &Theme) -> Color {
    let (body, muted) = (theme.neutral.foreground, theme.muted.foreground);
    Color {
        l: body.l.midpoint(muted.l),
        ..muted
    }
}

/// The whole circle of a [ring](crate::component::update::arrival), and the part
/// of it that is done.
pub(crate) fn ring(theme: &Theme) -> (iced::Color, iced::Color) {
    let track = theme.muted.foreground.alpha(0.25);
    (track.into(), theme.success.base.into())
}

/// [`peer`] deep enough for white text on top.
pub(crate) fn peer_fill(theme: &Theme, id: i64) -> Color {
    Color {
        l: 0.55,
        ..peer(theme, id)
    }
}
