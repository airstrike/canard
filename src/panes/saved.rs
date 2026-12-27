//! The state of the panes that the cache saves.

use serde::{Deserialize, Serialize};

use super::{chat, sidebar};

/// The state that survives a restart. Older files lack some of the fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The topics the signed-in user takes part in.
    pub joined: sidebar::joined::Topics,
    /// Which groups of channels are collapsed.
    pub collapsed: sidebar::group::Collapsed,
    /// Whether muted channels are left out of the sidebar.
    pub hides_muted: bool,
    /// Whether the organization-wide rows are hidden.
    pub hides_recent: bool,
    pub hides_feed: bool,
    /// Whether the list of members is hidden.
    pub hides_members: bool,
    /// The width of the pane beside a channel, if the user dragged its divider.
    pub beside: Option<f32>,
    /// The emoji that the signed-in user reacts with the most.
    pub favorites: chat::Favorites,
    /// The layouts of forums, read from old cache files. They have a file of
    /// their own, see [`crate::org::disk`], and are not written here.
    #[serde(skip_serializing)]
    pub layouts: Vec<sidebar::layouts::Channel>,
}
