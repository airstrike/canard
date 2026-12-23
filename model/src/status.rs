//! What people say they are up to.

use serde_json::Value;

use crate::emoji::{Emoji, Kind};

/// What someone is up to, in words, with an emoji or with both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub words: String,
    pub emoji: Option<Emoji>,
}

/// What someone said about it. What is not there stays as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    words: Option<String>,
    /// One without a name takes the emoji away.
    emoji: Option<Emoji>,
}

impl Change {
    /// Read it from an event, or from what the server tells at first.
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
    /// Whether nothing is said.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.emoji.is_none()
    }

    /// Take in a change.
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
    fn only_what_changed_is_taken_over() {
        let mut status = Status::default();
        let mut hear = |value: Value| {
            status.update(Change::from_value(&value));
            (status.words.clone(), status.emoji.clone().map(|it| it.name))
        };
        let boat = json!({
            "status_text": "On the water",
            "emoji_name": "boat",
            "emoji_code": "26f5",
            "reaction_type": "unicode_emoji",
        });
        assert_eq!(hear(boat), ("On the water".into(), Some("boat".into())));
        let words = json!({"status_text": "Back", "away": false});
        assert_eq!(hear(words), ("Back".into(), Some("boat".into())));
        let gone = json!({"emoji_name": "", "emoji_code": "", "status_text": ""});
        assert_eq!(hear(gone), (String::new(), None));
        assert!(status.is_empty());
    }
}
