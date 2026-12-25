//! Messages.

use serde::{Deserialize, Serialize};

use crate::people::People;
use crate::place::Place;
use crate::reaction;
use crate::topic;

/// A Zulip message.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    /// Unique message ID.
    pub id: i64,
    /// ID of the user who sent this message.
    pub sender_id: i64,
    /// Stream ID (None for direct messages).
    pub stream_id: Option<i64>,
    /// The ids of everyone in a direct conversation, including the sender.
    /// Empty for a message in a stream.
    #[serde(skip)]
    pub people: Vec<i64>,
    /// Topic name (every stream message has one).
    ///
    /// Zulip's REST API uses the legacy JSON key `"subject"`; feature level
    /// 276+ also sends `"topic"`. Deserialized via a custom `Deserialize`
    /// impl that accepts either or both keys — see [`Message::deserialize`].
    pub topic: topic::Name,
    /// Raw markdown content.
    pub content: String,
    /// Server-rendered HTML content.
    pub rendered_content: String,
    /// Unix timestamp of the message.
    pub timestamp: i64,
    /// Display name of the sender.
    pub sender_full_name: String,
    /// Email of the sender.
    pub sender_email: String,
    /// The app that sent this message, such as `website` or, for the GitHub
    /// integration, `ZulipGitHubWebhook`.
    pub client: String,
    /// Avatar URL of the sender.
    pub avatar_url: Option<String>,
    /// Reactions on this message.
    pub reactions: Vec<reaction::Reaction>,
    /// Message flags (e.g., "read", "starred").
    pub flags: Vec<String>,
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // Intermediate struct with `subject` and `topic` as distinct
        // optional fields so serde doesn't treat them as duplicate
        // assignments when both are present. Zulip feature level 276+
        // sends both; older versions send only `subject`.
        #[derive(Deserialize)]
        struct Raw {
            id: i64,
            sender_id: i64,
            #[serde(default)]
            stream_id: Option<i64>,
            #[serde(default)]
            display_recipient: serde_json::Value,
            #[serde(default)]
            subject: Option<topic::Name>,
            #[serde(default)]
            topic: Option<topic::Name>,
            #[serde(default)]
            content: String,
            #[serde(default)]
            rendered_content: String,
            timestamp: i64,
            #[serde(default)]
            sender_full_name: String,
            #[serde(default)]
            sender_email: String,
            #[serde(default)]
            client: String,
            #[serde(default)]
            avatar_url: Option<String>,
            #[serde(default)]
            reactions: Vec<reaction::Reaction>,
            #[serde(default)]
            flags: Vec<String>,
        }

        let raw = Raw::deserialize(deserializer)?;
        Ok(Message {
            id: raw.id,
            sender_id: raw.sender_id,
            stream_id: raw.stream_id,
            people: people(&raw.display_recipient),
            // Prefer the canonical `topic` field; fall back to `subject`.
            topic: raw.topic.or(raw.subject).unwrap_or_default(),
            content: raw.content,
            rendered_content: raw.rendered_content,
            timestamp: raw.timestamp,
            sender_full_name: raw.sender_full_name,
            sender_email: raw.sender_email,
            client: raw.client,
            avatar_url: raw.avatar_url,
            reactions: raw.reactions,
            flags: raw.flags,
        })
    }
}

impl Message {
    /// The conversation that the message is in. `None` if it isn't in a channel
    /// and the server didn't send the people.
    pub fn place(&self) -> Option<Place> {
        match self.stream_id {
            Some(stream_id) => Some(Place::Topic {
                stream_id,
                topic: self.topic.clone(),
            }),
            None => self.conversation().map(Place::Direct),
        }
    }

    /// The direct conversation that the message is in. `None` for a message in
    /// a channel.
    pub fn conversation(&self) -> Option<People> {
        let is_direct = self.stream_id.is_none() && !self.people.is_empty();
        is_direct.then(|| People::new(self.people.iter().copied()))
    }

    /// Parse a `Message` from a raw Zulip JSON message object.
    ///
    /// Required fields: `id`, `sender_id`. Missing optional fields fall
    /// back to their documented defaults (`topic` from `subject`, empty
    /// strings, zero timestamp, `None` avatar). Returns `None` if a
    /// required field is missing or malformed.
    ///
    /// `reactions` is initialized empty (reactions arrive as separate
    /// events). `flags` is also initialized empty because the `flags`
    /// array lives on the *outer* event object in Zulip's wire format,
    /// not inside the `message` payload; the caller should populate it
    /// from the outer event after calling this constructor.
    pub fn from_value(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            id: v.get("id").and_then(|v| v.as_i64())?,
            sender_id: v.get("sender_id").and_then(|v| v.as_i64())?,
            stream_id: v.get("stream_id").and_then(|v| v.as_i64()),
            people: v.get("display_recipient").map(people).unwrap_or_default(),
            topic: v
                .get("subject")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .into(),
            content: v
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            rendered_content: v
                .get("rendered_content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            timestamp: v.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0),
            sender_full_name: v
                .get("sender_full_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            sender_email: v
                .get("sender_email")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            client: v
                .get("client")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            avatar_url: v
                .get("avatar_url")
                .and_then(|v| v.as_str())
                .map(String::from),
            reactions: Vec::new(),
            flags: Vec::new(),
        })
    }
}

/// The ids of the people in a `display_recipient`. For a message in a stream it
/// is the name of the stream, so the list is empty.
fn people(recipient: &serde_json::Value) -> Vec<i64> {
    let people = recipient.as_array().into_iter().flatten();
    people
        .filter_map(|person| person.get("id")?.as_i64())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direct_message_names_the_people_in_it() {
        let direct = serde_json::json!({
            "id": 1, "sender_id": 2, "timestamp": 3,
            "display_recipient": [{"id": 2, "full_name": "Ada"}, {"id": 5, "full_name": "Teo"}],
        });
        let posted = serde_json::json!({
            "id": 1, "sender_id": 2, "timestamp": 3, "stream_id": 4,
            "display_recipient": "boats",
        });
        for (value, expected) in [(direct, vec![2, 5]), (posted, vec![])] {
            assert_eq!(Message::from_value(&value).unwrap().people, expected);
            let read: Message = serde_json::from_value(value).unwrap();
            assert_eq!(read.people, expected);
        }
    }

    #[test]
    fn round_trip_serialization() {
        let msg = Message {
            id: 12345,
            sender_id: 42,
            stream_id: Some(1),
            people: vec![],
            topic: "test topic".into(),
            content: "hello world".into(),
            rendered_content: "<p>hello world</p>".into(),
            timestamp: 1700000000,
            sender_full_name: "Test User".into(),
            sender_email: "test@example.com".into(),
            client: "website".into(),
            avatar_url: Some("https://example.com/avatar.png".into()),
            reactions: vec![],
            flags: vec!["read".into()],
        };
        let json = serde_json::to_string(&msg).unwrap();
        let deserialized: Message = serde_json::from_str(&json).unwrap();
        assert_eq!(msg.id, deserialized.id);
        assert_eq!(msg.sender_id, deserialized.sender_id);
        assert_eq!(msg.stream_id, deserialized.stream_id);
        assert_eq!(msg.topic, deserialized.topic);
        assert_eq!(msg.content, deserialized.content);
        assert_eq!(msg.rendered_content, deserialized.rendered_content);
        assert_eq!(msg.timestamp, deserialized.timestamp);
        assert_eq!(msg.sender_full_name, deserialized.sender_full_name);
        assert_eq!(msg.sender_email, deserialized.sender_email);
        assert_eq!(msg.client, deserialized.client);
        assert_eq!(msg.avatar_url, deserialized.avatar_url);
        assert_eq!(msg.flags, deserialized.flags);
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"id": 1, "sender_id": 2, "timestamp": 1700000000}"#;
        let msg: Message = serde_json::from_str(json).unwrap();
        assert_eq!(msg.id, 1);
        assert_eq!(msg.sender_id, 2);
        assert_eq!(msg.stream_id, None);
        assert_eq!(msg.topic.as_str(), "");
        assert_eq!(msg.content, "");
        assert_eq!(msg.rendered_content, "");
        assert_eq!(msg.timestamp, 1700000000);
        assert_eq!(msg.sender_full_name, "");
        assert_eq!(msg.sender_email, "");
        assert_eq!(msg.client, "");
        assert_eq!(msg.avatar_url, None);
        assert!(msg.reactions.is_empty());
        assert!(msg.flags.is_empty());
    }

    #[test]
    fn deserialize_accepts_subject_as_topic() {
        // Zulip's REST /api/v1/messages returns topic under the legacy
        // "subject" key; the narrow filter breaks if we miss it.
        let json =
            r#"{"id": 1, "sender_id": 2, "timestamp": 0, "subject": "lamps: where to order"}"#;
        let msg: Message = serde_json::from_str(json).unwrap();
        assert_eq!(msg.topic.as_str(), "lamps: where to order");
    }

    #[test]
    fn deserialize_prefers_topic_when_both_present() {
        // Feature level 276+ sends both. The canonical field wins.
        let json =
            r#"{"id": 1, "sender_id": 2, "timestamp": 0, "subject": "legacy", "topic": "modern"}"#;
        let msg: Message = serde_json::from_str(json).unwrap();
        assert_eq!(msg.topic.as_str(), "modern");
    }

    #[test]
    fn deserialize_uses_topic_when_only_topic_present() {
        let json = r#"{"id": 1, "sender_id": 2, "timestamp": 0, "topic": "modern"}"#;
        let msg: Message = serde_json::from_str(json).unwrap();
        assert_eq!(msg.topic.as_str(), "modern");
    }

    #[test]
    fn deserialize_with_reactions() {
        let json = r#"{
            "id": 100,
            "sender_id": 5,
            "timestamp": 1700000000,
            "reactions": [
                {"emoji_name": "+1", "emoji_code": "1f44d", "user_id": 10},
                {"emoji_name": "heart", "emoji_code": "2764", "user_id": 11}
            ]
        }"#;
        let msg: Message = serde_json::from_str(json).unwrap();
        assert_eq!(msg.reactions.len(), 2);
        assert_eq!(msg.reactions[0].emoji_name, "+1");
        assert_eq!(msg.reactions[1].user_id, 11);
    }

    #[test]
    fn from_value_happy_path() {
        let v = serde_json::json!({
            "id": 100,
            "sender_id": 42,
            "stream_id": 5,
            "subject": "greetings",
            "content": "hello",
            "rendered_content": "<p>hello</p>",
            "timestamp": 1700000000,
            "sender_full_name": "Test User",
            "sender_email": "test@example.com",
            "client": "website",
            "avatar_url": "https://example.com/a.png"
        });
        let msg = Message::from_value(&v).unwrap();
        assert_eq!(msg.id, 100);
        assert_eq!(msg.sender_id, 42);
        assert_eq!(msg.stream_id, Some(5));
        assert_eq!(msg.topic.as_str(), "greetings");
        assert_eq!(msg.content, "hello");
        assert_eq!(msg.rendered_content, "<p>hello</p>");
        assert_eq!(msg.timestamp, 1700000000);
        assert_eq!(msg.sender_full_name, "Test User");
        assert_eq!(msg.sender_email, "test@example.com");
        assert_eq!(msg.client, "website");
        assert_eq!(msg.avatar_url.as_deref(), Some("https://example.com/a.png"));
        // reactions + flags always start empty — caller populates flags
        // from the outer event; reactions arrive as separate events.
        assert!(msg.reactions.is_empty());
        assert!(msg.flags.is_empty());
    }

    #[test]
    fn from_value_missing_required_returns_none() {
        let without_id = serde_json::json!({"sender_id": 42, "timestamp": 1});
        assert!(Message::from_value(&without_id).is_none());

        let without_sender = serde_json::json!({"id": 1, "timestamp": 1});
        assert!(Message::from_value(&without_sender).is_none());
    }

    #[test]
    fn from_value_missing_optionals_uses_defaults() {
        let v = serde_json::json!({"id": 1, "sender_id": 2});
        let msg = Message::from_value(&v).unwrap();
        assert_eq!(msg.id, 1);
        assert_eq!(msg.sender_id, 2);
        assert_eq!(msg.stream_id, None);
        assert_eq!(msg.topic.as_str(), "");
        assert_eq!(msg.content, "");
        assert_eq!(msg.rendered_content, "");
        assert_eq!(msg.timestamp, 0);
        assert_eq!(msg.sender_full_name, "");
        assert_eq!(msg.sender_email, "");
        assert_eq!(msg.client, "");
        assert_eq!(msg.avatar_url, None);
        assert!(msg.reactions.is_empty());
        assert!(msg.flags.is_empty());
    }

    #[test]
    fn from_value_ignores_flags_field_on_message_object() {
        // Flags live on the OUTER event, not the message object. Even if
        // a caller mistakenly puts `flags` here, `from_value` returns an
        // empty flags list; the outer parse is authoritative.
        let v = serde_json::json!({
            "id": 1,
            "sender_id": 2,
            "flags": ["read", "starred"]
        });
        let msg = Message::from_value(&v).unwrap();
        assert!(msg.flags.is_empty());
    }
}
