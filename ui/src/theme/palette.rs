//! Colors that are computed from a theme: for code, mentions, people and ranks.

use icedcn::{Color, Radii, Theme};

use super::scheme::Mode;
use super::{backdrop, contrast};
use crate::component::Rank;

/// The theme that Markdown is drawn with. iced draws inline code with the
/// `muted` role, which controls use for hover, and with the corner radius of a
/// control. This theme replaces both with values for code.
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

/// The background of a hovered row.
pub(crate) fn lit(theme: &Theme) -> Color {
    theme.neutral.foreground.alpha(0.06)
}

/// The text color of a mention, or `None` for the color of the text around it,
/// and its background.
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
        // A little more contrast with the page than a link has.
        let link = theme.primary.tint_text;
        let ink = Color {
            l: (link.l + step).clamp(0.0, 1.0),
            c: link.c * 0.8,
            ..link
        };
        // Mentions are also drawn on highlighted messages: those that mention
        // the signed-in user, and the one being replied to.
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

/// The background and the text color of a hovered mention.
pub(crate) fn lit_mention(theme: &Theme) -> (Color, Color) {
    let inks = [theme.primary.foreground, Color::WHITE];
    contrast::filled(mark(theme), inks)
}

/// The opacity of the highlight on a message that mentions the signed-in user.
/// It is low because the bar at the left edge already marks the message, and
/// the mention in it has to stand out.
pub(super) const CALL: f32 = 0.04;

/// The highlight of the message that the user is replying to: the accent at
/// 10%, or less if the text on it would be hard to read, but at least 3%. A
/// faint one is enough, as the bar at its left edge also marks the message.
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

/// The background of the bar along the top of a card, such as "Replying to". It
/// is darker than the card in every theme.
pub(crate) fn strip(theme: &Theme) -> Color {
    if theme.neutral.is_dark {
        Color::BLACK.alpha(0.35)
    } else {
        theme.muted.base
    }
}

/// The color of a link in inline code, for a theme from [`markdown`]. Code can
/// have a background of its own, on which the link color may not be readable.
pub(crate) fn code_link(theme: &Theme) -> Color {
    let ground = theme.code.border.over(theme.neutral.base);
    let link = theme.primary.tint_text;
    if contrast::ratio(link, ground) >= contrast::TEXT {
        link
    } else {
        theme.code.foreground
    }
}

/// The color of a person, always the same for the same `id`. It is readable as
/// text on the page, and as the background of white initials.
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

/// The name color of owners, administrators and moderators.
pub(crate) fn rank(theme: &Theme, rank: Rank) -> Color {
    let (hue, chroma) = match rank {
        Rank::Owner => (85.0, 0.15),
        Rank::Administrator => (15.0, 0.16),
        Rank::Moderator => (165.0, 0.13),
    };
    let lightness = if theme.neutral.is_dark { 0.78 } else { 0.5 };
    icedcn::oklch(lightness, chroma, hue)
}

/// A muted version of [`rank`], for the band of a profile card.
pub(crate) fn rank_fill(theme: &Theme, rank: Rank) -> Color {
    let color = self::rank(theme, rank);
    Color {
        l: 0.6,
        c: color.c * 0.75,
        ..color
    }
}

/// The accent for indicators that show a selection by color alone. If it is too
/// close to the color of the page, this is the color of links instead.
pub(crate) fn mark(theme: &Theme) -> Color {
    let accent = theme.primary.base;
    if contrast::ratio(accent, theme.neutral.base) < 1.8 {
        theme.primary.tint_text
    } else {
        accent
    }
}

/// The background of selected text in a field.
pub(crate) fn selection(theme: &Theme) -> Color {
    match theme.controls {
        Some(controls) if theme.neutral.is_dark => controls.selection,
        _ => theme.primary.base.alpha(0.45),
    }
}

/// The semi-transparent color that a header bar puts over the page. The step
/// looks equally large in every theme, except on black, where there is little
/// room for one.
pub(crate) fn bar(theme: &Theme) -> Color {
    /// The maximum opacity.
    const MOST: f32 = 0.1;
    /// Black dims a color by about as much as the color is light.
    const STEP: f32 = 0.0248;

    let lightness = theme.neutral.base.l.max(STEP);
    Color::BLACK.alpha((STEP / lightness).min(MOST))
}

/// The opacity of colored parts, such as links and code, in a message that is
/// still being sent. The text around them fades by about as much.
pub(crate) const DIM: f32 = 0.55;

/// Halfway between the normal and the muted text color.
pub(crate) fn soft(theme: &Theme) -> Color {
    let (body, muted) = (theme.neutral.foreground, theme.muted.foreground);
    Color {
        l: body.l.midpoint(muted.l),
        ..muted
    }
}

/// The colors of the [ring](crate::component::update::arrival) that shows the
/// download progress of an update: the full circle, and the part that is done.
pub(crate) fn ring(theme: &Theme) -> (iced::Color, iced::Color) {
    let track = theme.muted.foreground.alpha(0.25);
    (track.into(), theme.success.base.into())
}

/// [`peer`], dark enough for white text on it.
pub(crate) fn peer_fill(theme: &Theme, id: i64) -> Color {
    Color {
        l: 0.55,
        ..peer(theme, id)
    }
}
