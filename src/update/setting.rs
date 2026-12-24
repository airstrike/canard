//! The settings for updates on this computer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{directory, storage};

/// The settings, as they are saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether the app checks for new versions by itself and shows a notice. In
    /// version 0.1.0, this setting had another name, and also downloaded the
    /// new version.
    #[serde(alias = "is_automatic")]
    pub notifies: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { notifies: true }
    }
}

impl Settings {
    /// Load the saved settings. If the file is missing or damaged, the default
    /// is on.
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(path()) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("The settings of updates can not be read: {error}");
            Self::default()
        })
    }

    /// Save the settings.
    pub fn save(&self) {
        let written = serde_json::to_vec_pretty(self)
            .map_err(Into::into)
            .and_then(|bytes| storage::write(&path(), &bytes));
        if let Err(error) = written {
            tracing::warn!("The settings of updates were not saved: {error}");
        }
    }
}

/// Tests run in parallel, so each thread uses its own file.
fn path() -> PathBuf {
    let folder = directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("updates.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_turned_off_in_the_first_version_stays_off() {
        assert!(Settings::load().notifies);
        storage::write(&path(), br#"{"is_automatic": false}"#).unwrap();
        assert!(!Settings::load().notifies);
        Settings { notifies: true }.save();
        assert!(Settings::load().notifies);
    }
}
