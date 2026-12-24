//! User groups, which can be mentioned.

use serde::{Deserialize, Serialize};

/// A user group of the organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: i64,
    pub name: String,
    /// The ids of its direct members. Members of its subgroups are not
    /// included.
    #[serde(default, rename = "members")]
    pub people: Vec<i64>,
    /// Whether it is a system group, which the server creates for each role.
    #[serde(default, rename = "is_system_group")]
    pub is_system: bool,
    /// Whether the group was deactivated.
    #[serde(default, rename = "deactivated")]
    pub is_deactivated: bool,
}

impl Group {
    /// Parse a group from the API, or `None` without an id and a name.
    pub fn from_value(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_of_an_older_server_is_in_use() {
        let value = serde_json::json!({"id": 3, "name": "crew", "members": [7, 8]});
        let group = Group::from_value(&value).unwrap();
        assert_eq!(group.people, [7, 8]);
        assert!(!group.is_system && !group.is_deactivated);
        assert_eq!(Group::from_value(&serde_json::json!({"id": 3})), None);
    }
}
