//! The colors of mentions, and of the messages with a mention of the signed-in
//! user.

use icedcn::{Color, Theme};

use super::{mark, reply};
use crate::theme::contrast;
use crate::theme::scheme::Mode;

/// The text color of a mention, or `None` for the color of the text around it,
/// and its background.
pub(crate) fn normal(theme: &Theme, is_quiet: bool) -> (Option<Color>, Color) {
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
        let color = Color {
            l: (link.l + step).clamp(0.0, 1.0),
            c: link.c * 0.8,
            ..link
        };
        // Mentions are also drawn on highlighted messages: those that mention
        // the signed-in user, and the one being replied to.
        let page = theme.neutral.base;
        let highlight = theme.warning.base.alpha(HIGHLIGHT).over(page);
        let reply = reply(theme).over(page);
        let card = theme.card.base.over(page);
        let grounds = [page, highlight, reply, card].map(|it| ground.over(it));
        (
            Some(contrast::readable(color, &grounds, mode, contrast::TEXT)),
            ground,
        )
    }
}

/// The background and the text color of a hovered mention.
pub(crate) fn hovered(theme: &Theme) -> (Color, Color) {
    let texts = [theme.primary.foreground, Color::WHITE];
    contrast::filled(mark(theme), texts)
}

/// The opacity of the highlight on a message that mentions the signed-in user.
/// It is low because the bar at the left edge already marks the message, and
/// the mention in it has to stand out.
pub(crate) const HIGHLIGHT: f32 = 0.04;
