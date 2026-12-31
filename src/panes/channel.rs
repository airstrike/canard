//! The color of a channel's icon.

use canard_model::stream::{Color, Stream};

/// Whether the icons of channels have a color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// They look like the text beside them.
    #[default]
    Plain,
    /// Each has the color that the user picked for the channel in Zulip.
    Colorful,
}

impl Style {
    /// The color for the icon of this channel, as red, green and blue.
    pub fn color(self, stream: &Stream) -> Option<[u8; 3]> {
        match self {
            Self::Plain => None,
            Self::Colorful => stream.color.map(Color::rgb),
        }
    }
}
