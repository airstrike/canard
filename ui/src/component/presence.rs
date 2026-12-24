//! Whether a person is online, idle or offline.

use super::{View, container};
use crate::theme::container::Ground;
use crate::{layout, theme};

/// Whether a person is online, idle or offline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Presence {
    /// Using Zulip now.
    Active,
    /// Connected, but not using it.
    Idle,
    /// Not connected.
    #[default]
    Offline,
}

impl Presence {
    /// The label of this presence.
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Online",
            Self::Idle => "Idle",
            Self::Offline => "Offline",
        }
    }

    /// The dot on an avatar: a full dot, a crescent or a ring. The shapes
    /// differ so that the color isn't needed to tell them apart.
    pub(super) fn mark<'a, Message: 'a>(self, ground: Ground, size: f32) -> View<'a, Message> {
        let (dot, bite, gap) = if size < theme::AVATAR_ROW {
            (8.0, 5.0, 2.0)
        } else if size > theme::AVATAR {
            (16.0, 10.5, 4.0)
        } else {
            (10.0, 6.5, 2.5)
        };
        let bite: View<'a, Message> = match self {
            Self::Idle => container(layout::space().width(bite).height(bite))
                .style(theme::container::cutout(ground))
                .into(),
            Self::Active | Self::Offline => layout::space().into(),
        };
        let mark = container(bite)
            .width(dot)
            .height(dot)
            .style(theme::container::presence(self));
        container(mark)
            .padding(gap)
            .style(theme::container::cutout(ground))
            .into()
    }
}
