//! Reactions to messages.

use serde::{Deserialize, Serialize};

use crate::emoji::{Emoji, Kind};

/// A reaction on a Zulip message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    /// The emoji name (e.g., "+1", "heart").
    pub emoji_name: String,
    /// The emoji code.
    #[serde(default)]
    pub emoji_code: String,
    /// The type of the emoji, which decides what the code means.
    #[serde(default, rename = "reaction_type")]
    pub kind: Kind,
    /// ID of the user who added this reaction.
    pub user_id: i64,
}

impl Reaction {
    /// The emoji of the reaction, without the user.
    pub fn emoji(&self) -> Emoji {
        Emoji {
            name: self.emoji_name.clone(),
            code: self.emoji_code.clone(),
            kind: self.kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_serialization() {
        let reaction = Reaction {
            emoji_name: "+1".into(),
            emoji_code: "1f44d".into(),
            kind: Kind::Unicode,
            user_id: 42,
        };
        let json = serde_json::to_string(&reaction).unwrap();
        let deserialized: Reaction = serde_json::from_str(&json).unwrap();
        assert_eq!(reaction.emoji_name, deserialized.emoji_name);
        assert_eq!(reaction.emoji_code, deserialized.emoji_code);
        assert_eq!(reaction.user_id, deserialized.user_id);
    }

    #[test]
    fn an_emoji_of_the_organization_is_told_from_a_character() {
        let json = r#"{"emoji_name": "duck", "emoji_code": "25", "user_id": 7,
                       "reaction_type": "realm_emoji"}"#;
        let reaction: Reaction = serde_json::from_str(json).unwrap();
        assert_eq!(reaction.kind, Kind::Custom);
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"emoji_name": "heart", "user_id": 7}"#;
        let reaction: Reaction = serde_json::from_str(json).unwrap();
        assert_eq!(reaction.emoji_name, "heart");
        assert_eq!(reaction.emoji_code, "");
        assert_eq!(reaction.user_id, 7);
    }
}
