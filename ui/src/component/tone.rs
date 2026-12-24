//! The colors of text and icons, by their meaning.

use iced::widget::text::{Style, StyleFn};
use icedcn::Color;

use super::Rank;
use crate::{Theme, theme};

/// The meaning of a color in text and icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Tone {
    /// Headings, and the names of unread or open conversations.
    Title,
    /// The text color of the button or the container around it.
    Inherit,
    /// Ordinary text.
    #[default]
    Body,
    /// Secondary text.
    Muted,
    /// Muted channels and conversations, and the logo on empty screens.
    Faint,
    /// Links.
    Accent,
    /// The count on a reaction chip that includes the signed-in user.
    Own,
    /// Failures.
    Danger,
    /// Something positive, such as the button for a new version of the app.
    Success,
    /// Ordinary names in the member list, between `Body` and `Muted`.
    Soft,
    /// The name and the icon of someone with this rank.
    Rank(Rank),
    /// The color of the person with this id, which is always the same.
    Peer(i64),
}

impl Tone {
    /// The color in this theme. `None` for [`Tone::Inherit`].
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

/// Lets text take a tone as its style:
/// `text::caption("Idle").style(Tone::Body)`.
impl<'a> From<Tone> for StyleFn<'a, Theme> {
    fn from(tone: Tone) -> Self {
        Box::new(move |theme| Style {
            color: tone.color(theme).map(Into::into),
            ..Style::default()
        })
    }
}
