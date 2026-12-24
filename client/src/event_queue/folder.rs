//! Changes to the folders that channels are in.

use canard_model::folder::Folder;
use serde_json::Value;

/// A change to the folders of the organization.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    Added(Folder),
    Updated {
        id: i64,
        name: Option<String>,
        is_archived: Option<bool>,
    },
    /// The ids of all folders, in the new order.
    Reordered(Vec<i64>),
}

impl Change {
    /// Read a `channel_folder` event. `None` for an operation that Canard
    /// doesn't use.
    pub(crate) fn from_event(event: &Value) -> Option<Self> {
        match event.get("op")?.as_str()? {
            "add" => Folder::from_value(event.get("channel_folder")?).map(Self::Added),
            "update" => {
                let data = event.get("data")?;
                Some(Self::Updated {
                    id: event.get("channel_folder_id")?.as_i64()?,
                    name: data.get("name").and_then(Value::as_str).map(String::from),
                    is_archived: data.get("is_archived").and_then(Value::as_bool),
                })
            }
            "reorder" => {
                let order = event.get("order")?.as_array()?;
                Some(Self::Reordered(
                    order.iter().filter_map(Value::as_i64).collect(),
                ))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn folders_are_added_renamed_and_reordered() {
        let read = |event: Value| Change::from_event(&event);
        assert!(matches!(
            read(json!({"op": "add", "channel_folder": {"id": 1, "name": "Boats"}})),
            Some(Change::Added(_))
        ));
        assert_eq!(
            read(json!({"op": "update", "channel_folder_id": 1, "data": {"name": "Ships"}})),
            Some(Change::Updated {
                id: 1,
                name: Some("Ships".into()),
                is_archived: None
            })
        );
        assert_eq!(
            read(json!({"op": "reorder", "order": [2, 1]})),
            Some(Change::Reordered(vec![2, 1]))
        );
        assert_eq!(read(json!({"op": "add"})), None);
    }
}
