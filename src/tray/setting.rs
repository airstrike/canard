//! The setting for the icon in the menu bar, on this computer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{directory, storage};

/// The setting, as it is saved. It is off by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether the icon is shown, and Canard keeps running without a window.
    pub is_on: bool,
}

impl Settings {
    /// Load the saved setting. If the file is missing or damaged, it is off.
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|text| {
                serde_json::from_str(&text)
                    .inspect_err(|error| {
                        tracing::warn!("The setting of the menu bar icon can not be read: {error}");
                    })
                    .ok()
            })
            .unwrap_or_default()
    }

    /// Save the setting.
    pub fn save(&self) {
        let written = serde_json::to_vec_pretty(self)
            .map_err(Into::into)
            .and_then(|bytes| storage::write(&path(), &bytes));
        if let Err(error) = written {
            tracing::warn!("The setting of the menu bar icon was not saved: {error}");
        }
    }
}

/// Tests run in parallel, so each thread uses its own file.
fn path() -> PathBuf {
    let folder = directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("tray.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_off_until_someone_turns_it_on() {
        assert!(!Settings::load().is_on);
        Settings { is_on: true }.save();
        assert!(Settings::load().is_on);
        for text in ["", "{}", "[1]", r#"{"is_on": "yes"}"#, r#"{"other": true}"#] {
            storage::write(&path(), text.as_bytes()).unwrap();
            assert!(!Settings::load().is_on, "{text}");
        }
    }
}
