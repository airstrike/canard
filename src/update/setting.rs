//! What is chosen about updates on this computer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{directory, storage};

/// The choices, as they are on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether the app looks for new versions by itself, and says so if there is
    /// one. Version 0.1.0 also downloaded it, and had another name for this.
    #[serde(alias = "is_automatic")]
    pub notifies: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { notifies: true }
    }
}

impl Settings {
    /// What was saved. Without a file, or with a damaged one, it is on.
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(path()) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("The settings of updates can not be read: {error}");
            Self::default()
        })
    }

    /// Write it down.
    pub fn save(&self) {
        let written = serde_json::to_vec_pretty(self)
            .map_err(Into::into)
            .and_then(|bytes| storage::write(&path(), &bytes));
        if let Err(error) = written {
            tracing::warn!("The settings of updates were not saved: {error}");
        }
    }
}

/// Tests run side by side, and each keeps a file of its own.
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
