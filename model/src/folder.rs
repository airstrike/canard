//! Folders that channels are grouped in.

use serde::{Deserialize, Serialize};

/// A named group of channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    /// The position among the folders. Servers before feature level 414 don't
    /// send it, so folders with the same order are sorted by id.
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub is_archived: bool,
}

impl Folder {
    /// Parse a folder from the API, or `None` without an id and a name.
    pub fn from_value(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_an_older_server_has_no_order() {
        let folder = Folder::from_value(&serde_json::json!({"id": 3, "name": "Boats"})).unwrap();
        assert_eq!((folder.order, folder.is_archived), (0, false));
        assert_eq!(Folder::from_value(&serde_json::json!({"id": 3})), None);
    }
}
