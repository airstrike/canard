//! The status that users set, such as "In a meeting".

use serde_json::Value;

use crate::emoji::{Emoji, Kind};

/// The status of a user: a text, an emoji or both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub words: String,
    pub emoji: Option<Emoji>,
}

/// A change to a status. Fields that are `None` stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    words: Option<String>,
    /// An emoji with an empty name removes the current one.
    emoji: Option<Emoji>,
}

impl Change {
    /// Read a change from a `user_status` event, or from the `user_status` of a
    /// register response.
    pub fn from_value(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Self {
            words: text("status_text"),
            emoji: text("emoji_name").map(|name| Emoji {
                name,
                code: text("emoji_code").unwrap_or_default(),
                kind: text("reaction_type").map(Kind::from).unwrap_or_default(),
            }),
        }
    }
}

impl Status {
    /// Whether there is neither a text nor an emoji.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.emoji.is_none()
    }

    /// Apply a change.
    pub fn update(&mut self, change: Change) {
        if let Some(words) = change.words {
            self.words = words;
        }
        if let Some(emoji) = change.emoji {
            self.emoji = Some(emoji).filter(|emoji| !emoji.name.is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_changed_fields_are_updated() {
        let mut status = Status::default();
        let mut read = |value: Value| {
            status.update(Change::from_value(&value));
            (status.words.clone(), status.emoji.clone().map(|it| it.name))
        };
        let boat = json!({
            "status_text": "On the water",
            "emoji_name": "boat",
            "emoji_code": "26f5",
            "reaction_type": "unicode_emoji",
        });
        assert_eq!(read(boat), ("On the water".into(), Some("boat".into())));
        let words = json!({"status_text": "Back", "away": false});
        assert_eq!(read(words), ("Back".into(), Some("boat".into())));
        let gone = json!({"emoji_name": "", "emoji_code": "", "status_text": ""});
        assert_eq!(read(gone), (String::new(), None));
        assert!(status.is_empty());
    }
}
