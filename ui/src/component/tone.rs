//! The colors of text and icons, by their meaning.

use iced::widget::text::{Style, StyleFn};
use icedcn::Color;

use super::Rank;
use crate::{Theme, theme};

/// The meaning of a color in text and icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// The icon of a channel, in the color that the user picked for it.
    Channel {
        /// Red, green and blue.
        color: [u8; 3],
        /// Whether it is dimmed, because the channel is muted.
        is_faint: bool,
    },
    /// The same icon on a button that is filled with this color, in Feed.
    Filled([u8; 3]),
}

/// The opacity of [`Tone::Faint`] and of the icon of a muted channel.
const FAINT: f32 = 0.6;

impl Tone {
    /// The tone of a channel's icon: this one, or the `color` of the channel if
    /// it has one. The icon of a muted channel, which is [`Tone::Faint`], is
    /// dimmed in both.
    pub(super) fn with_color(self, color: Option<[u8; 3]>) -> Self {
        let is_faint = self == Self::Faint;
        color.map_or(self, |color| Self::Channel { color, is_faint })
    }

    /// The color in this theme. `None` for [`Tone::Inherit`].
    pub(crate) fn color(self, theme: &Theme) -> Option<Color> {
        Some(match self {
            Self::Inherit => return None,
            Self::Title => theme.sidebar.foreground,
            Self::Body => theme.neutral.foreground,
            Self::Soft => theme::soft(theme),
            Self::Rank(rank) => theme::rank(theme, rank),
            Self::Muted => theme.muted.foreground,
            Self::Faint => theme.muted.foreground.alpha(FAINT),
            Self::Accent => theme.primary.tint_text,
            Self::Own => theme.sidebar.primary.foreground,
            Self::Danger => theme.destructive.tint_text,
            Self::Success => theme.success.base,
            Self::Peer(id) => theme::peer(theme, id),
            Self::Channel { color, is_faint } => {
                let color = theme::channel::icon(theme, color);
                if is_faint { color.alpha(FAINT) } else { color }
            }
            Self::Filled(color) => theme::channel::Fill::new(theme, color).icon,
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
