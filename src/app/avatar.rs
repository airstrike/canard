//! Cached avatar image state.
//!
//! An avatar is fetched asynchronously; the cache entry tracks the
//! in-flight/terminal status so the UI can draw a placeholder while
//! loading and degrade gracefully on failure.

use std::collections::HashMap;

use ui::content::image;

/// Cached state of a single user's avatar.
#[derive(Debug, Clone)]
pub enum State {
    /// Fetch in flight.
    Loading,
    /// Decoded image handle, ready to render.
    Loaded(image::Handle),
    /// It was asked for before the server said who this is.
    Wanted,
    /// Fetch failed or user has no avatar URL.
    Failed,
}

impl State {
    /// The decoded picture, once there is one.
    pub fn picture(&self) -> Option<&image::Handle> {
        match self {
            Self::Loaded(handle) => Some(handle),
            Self::Loading | Self::Wanted | Self::Failed => None,
        }
    }
}

/// The picture of a person, once it is loaded.
pub fn picture(cache: &HashMap<i64, State>, user_id: i64) -> Option<&image::Handle> {
    cache.get(&user_id).and_then(State::picture)
}
