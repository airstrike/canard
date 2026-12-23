//! What a text or icon's color means.

use iced::widget::text::{Style, StyleFn};
use icedcn::Color;

use super::Rank;
use crate::{Theme, theme};

/// The role a color plays in text and icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Tone {
    /// Headings.
    Title,
    /// The color of the control or the disc around it.
    Inherit,
    /// Ordinary text.
    #[default]
    Body,
    /// Text that stays in the background.
    Muted,
    /// What the person does not want to hear of.
    Faint,
    /// Links.
    Accent,
    /// Something the signed-in person chose.
    Own,
    /// Failures.
    Danger,
    /// Something new that is there to be had.
    Success,
    /// Ordinary text among many others of its kind.
    Soft,
    /// The name and the mark of someone with this rank.
    Rank(Rank),
    /// The color that belongs to the person with this id.
    Peer(i64),
}

impl Tone {
    /// The color in this theme, or `None` for the one that surrounds it.
    pub(crate) fn color(self, theme: &Theme) -> Option<Color> {
        Some(match self {
            Self::Inherit => return None,
            Self::Title => theme.sidebar.foreground,
            Self::Body => theme.neutral.foreground,
            Self::Soft => theme::soft(theme),
            Self::Rank(rank) => theme::rank(theme, rank),
            Self::Muted => theme.muted.foreground,
            Self::Faint => theme.muted.foreground.alpha(0.6),
            Self::Accent => theme.primary.tint_text,
            Self::Own => theme.sidebar.primary.foreground,
            Self::Danger => theme.destructive.tint_text,
            Self::Success => theme.success.base,
            Self::Peer(id) => theme::peer(theme, id),
        })
    }
}

/// Lets a text role take a tone: `text::caption("Idle").style(Tone::Body)`.
impl<'a> From<Tone> for StyleFn<'a, Theme> {
    fn from(tone: Tone) -> Self {
        Box::new(move |theme| Style {
            color: tone.color(theme).map(Into::into),
            ..Style::default()
        })
    }
}
