//! The notification settings on this computer. They apply to all organizations.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{directory, edition, storage};

/// The settings, as they are saved. Everything is on by default, except that
/// "Canard Dev" shows no notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether notifications are shown at all.
    pub is_on: bool,
    /// Whether notifications play a sound.
    pub has_sound: bool,
    /// Whether notifications show the sender and the text of the message.
    pub shows_text: bool,
    /// Whether the Dock icon shows the count of unread direct messages and
    /// mentions.
    pub has_badge: bool,
}

/// A change to one of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    On(bool),
    Sound(bool),
    Text(bool),
    Badge(bool),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // Next to Canard, "Canard Dev" would show every notification twice.
            is_on: !edition::IS_DEV,
            has_sound: true,
            shows_text: true,
            has_badge: true,
        }
    }
}

impl Settings {
    /// Load the saved settings. If the file is missing or damaged, the defaults
    /// are used.
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(path()) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("The settings of notifications can not be read: {error}");
            Self::default()
        })
    }

    /// Change a setting and save it.
    pub fn change(&mut self, change: Change) {
        match change {
            Change::On(is_on) => self.is_on = is_on,
            Change::Sound(has_sound) => self.has_sound = has_sound,
            Change::Text(shows_text) => self.shows_text = shows_text,
            Change::Badge(has_badge) => self.has_badge = has_badge,
        }
        let written = serde_json::to_vec_pretty(self)
            .map_err(Into::into)
            .and_then(|bytes| storage::write(&path(), &bytes));
        if let Err(error) = written {
            tracing::warn!("The settings of notifications were not saved: {error}");
        }
    }
}

/// Tests run in parallel, so each thread uses its own file.
fn path() -> PathBuf {
    let folder = directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("notifications.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_there_after_a_restart() {
        let mut settings = Settings::load();
        assert_eq!(settings, Settings::default());
        settings.change(Change::Text(false));
        settings.change(Change::Badge(false));
        assert_eq!(Settings::load(), settings);
        assert!(!settings.shows_text && settings.is_on);

        // A damaged file gives the defaults, and unknown fields are ignored.
        for text in ["", "{", r#"{"has_badge": true, "more": 1}"#] {
            std::fs::write(path(), text).unwrap();
            assert_eq!(Settings::load(), Settings::default(), "{text}");
        }
    }
}
