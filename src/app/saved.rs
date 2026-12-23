//! What the cache keeps of what the signed-in person does.

use serde::{Deserialize, Serialize};

use super::{chat, stream};

/// What survives a restart. Older files lack some of it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The topics the signed-in person takes part in.
    pub joined: stream::joined::Topics,
    /// Which groups of channels are collapsed.
    pub collapsed: stream::group::Collapsed,
    /// Whether muted channels are left out of the sidebar.
    pub hides_muted: bool,
    /// Whether the list of members is hidden.
    pub hides_members: bool,
    /// How wide the topic beside a channel was made.
    pub beside: Option<f32>,
    /// The emoji that the signed-in person reacts with the most.
    pub favorites: chat::Favorites,
    /// How forums are laid out, in files from before that had a file of its
    /// own, see [`crate::org::kept`].
    #[serde(skip_serializing)]
    pub layouts: Vec<stream::layouts::Channel>,
}
