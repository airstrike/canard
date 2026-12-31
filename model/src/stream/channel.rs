//! Channels, which the Zulip API calls streams.

use serde::{Deserialize, Serialize};

use super::{Color, color, topics};

/// A Zulip stream (analogous to a Discord channel).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stream {
    /// Zulip stream ID.
    pub id: i64,
    /// Stream name (e.g., "general").
    pub name: String,
    /// Stream description.
    #[serde(default)]
    pub description: String,
    /// Whether the stream is invite-only.
    #[serde(default)]
    pub invite_only: bool,
    /// Whether the current user has muted this stream.
    #[serde(default)]
    pub is_muted: bool,
    /// The color that the current user picked for it. A new channel gets one
    /// from the server.
    #[serde(default, deserialize_with = "color::lenient")]
    pub color: Option<Color>,
    /// Per-channel topics policy (Zulip FL 392+). `None` means the server
    /// didn't send the field, in which case callers should fall back to
    /// the realm-level `realm_topics_policy` (itself possibly `None` on
    /// very old servers). `Some(Inherit)` also defers to the realm.
    #[serde(default)]
    pub topics_policy: Option<topics::Policy>,
    /// The folder it is in, if any.
    #[serde(default)]
    pub folder_id: Option<i64>,
    /// Whether it is archived, so that nobody can write in it.
    #[serde(default)]
    pub is_archived: bool,
    /// Whether the current user pinned it to the top.
    #[serde(default)]
    pub is_pinned: bool,
    /// Whether it is for announcements: only some people may write in it, or it
    /// is the organization's channel for announcements.
    #[serde(default)]
    pub is_announcements: bool,
    /// Whether the current user is not allowed to write in it, as far as Canard
    /// can tell.
    #[serde(default)]
    pub is_closed: bool,
    /// Whether the current user is notified of every message in it, or only of
    /// mentions. `None` means their default for all channels.
    #[serde(default)]
    pub notifies_all: Option<bool>,
    /// Whether mentions of everyone, such as `@all`, notify the current user.
    /// `None` means their default for all channels.
    #[serde(default)]
    pub notifies_mentions_of_all: Option<bool>,
}

impl Stream {
    /// Parse a `Stream` from a raw Zulip JSON object.
    ///
    /// Zulip uses `stream_id` (not `id`) in register/subscription payloads.
    /// Required fields: `stream_id`, `name`. Missing optional fields fall
    /// back to their documented defaults; returns `None` if a required
    /// field is missing or malformed.
    pub fn from_value(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            id: v.get("stream_id").and_then(|v| v.as_i64())?,
            name: v.get("name").and_then(|v| v.as_str())?.to_string(),
            description: v
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            invite_only: v
                .get("invite_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            is_muted: v.get("is_muted").and_then(|v| v.as_bool()).unwrap_or(false),
            color: v
                .get("color")
                .and_then(|v| v.as_str())
                .and_then(Color::from_hex),
            topics_policy: parse_topics_policy(v.get("topics_policy")),
            folder_id: v.get("folder_id").and_then(|v| v.as_i64()),
            is_archived: v
                .get("is_archived")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            is_pinned: v
                .get("pin_to_top")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            is_announcements: false,
            is_closed: false,
            notifies_all: v.get("desktop_notifications").and_then(|v| v.as_bool()),
            notifies_mentions_of_all: v.get("wildcard_mentions_notify").and_then(|v| v.as_bool()),
        })
    }
}

/// Parse an optional `topics_policy` JSON value into `Option<topics::Policy>`.
///
/// Tolerates missing fields and unknown variants (both map to `None`), so
/// older servers and future-added enum values don't break deserialization.
fn parse_topics_policy(value: Option<&serde_json::Value>) -> Option<topics::Policy> {
    let raw = value?.as_str()?;
    serde_json::from_value(serde_json::Value::String(raw.to_string())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_serialization() {
        let stream = Stream {
            id: 42,
            name: "general".into(),
            description: "General discussion".into(),
            invite_only: false,
            is_muted: true,
            color: Color::from_hex("#c2c2c2"),
            topics_policy: Some(topics::Policy::DisableEmptyTopic),
            folder_id: Some(3),
            is_archived: false,
            is_pinned: true,
            is_announcements: true,
            is_closed: true,
            notifies_all: Some(true),
            notifies_mentions_of_all: None,
        };
        let json = serde_json::to_string(&stream).unwrap();
        let deserialized: Stream = serde_json::from_str(&json).unwrap();
        assert_eq!(stream.id, deserialized.id);
        assert_eq!(stream.name, deserialized.name);
        assert_eq!(stream.description, deserialized.description);
        assert_eq!(stream.invite_only, deserialized.invite_only);
        assert_eq!(stream.is_muted, deserialized.is_muted);
        assert_eq!(stream.color, deserialized.color);
        assert_eq!(stream.topics_policy, deserialized.topics_policy);
        assert_eq!(deserialized.folder_id, Some(3));
        assert!(deserialized.is_pinned && deserialized.is_announcements);
        assert_eq!(deserialized.notifies_all, Some(true));
        assert_eq!(deserialized.notifies_mentions_of_all, None);
    }

    #[test]
    fn a_saved_channel_with_an_unreadable_color_still_loads() {
        for (saved, expected) in [
            (r##""#76ce90""##, Color::from_hex("#76ce90")),
            (r#""teal""#, None),
            ("null", None),
        ] {
            let json = format!(r#"{{"id": 1, "name": "test", "color": {saved}}}"#);
            let stream: Stream = serde_json::from_str(&json).unwrap();
            assert_eq!(stream.color, expected, "{saved}");
        }
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"id": 1, "name": "test"}"#;
        let stream: Stream = serde_json::from_str(json).unwrap();
        assert_eq!(stream.id, 1);
        assert_eq!(stream.name, "test");
        assert_eq!(stream.description, "");
        assert!(!stream.invite_only);
        assert!(!stream.is_muted);
        assert_eq!(stream.color, None);
        assert_eq!(stream.topics_policy, None);
        assert_eq!(stream.folder_id, None);
        assert!(!stream.is_archived && !stream.is_pinned && !stream.is_announcements);
    }

    #[test]
    fn from_value_happy_path() {
        let v = serde_json::json!({
            "stream_id": 7,
            "name": "general",
            "description": "General discussion",
            "invite_only": true,
            "is_muted": true,
            "color": "#c2c2c2",
            "topics_policy": "allow_empty_topic",
            "folder_id": 4,
            "is_archived": true,
            "pin_to_top": true,
            "desktop_notifications": null,
            "wildcard_mentions_notify": false
        });
        let stream = Stream::from_value(&v).unwrap();
        assert_eq!(stream.id, 7);
        assert_eq!(stream.name, "general");
        assert_eq!(stream.description, "General discussion");
        assert!(stream.invite_only);
        assert!(stream.is_muted);
        assert_eq!(stream.color, Color::from_hex("#c2c2c2"));
        assert_eq!(stream.topics_policy, Some(topics::Policy::AllowEmptyTopic));
        assert_eq!(stream.folder_id, Some(4));
        assert!(stream.is_archived && stream.is_pinned);
        assert_eq!(stream.notifies_all, None);
        assert_eq!(stream.notifies_mentions_of_all, Some(false));
    }

    #[test]
    fn from_value_parses_disable_empty_topic() {
        let v = serde_json::json!({
            "stream_id": 9,
            "name": "forum",
            "topics_policy": "disable_empty_topic"
        });
        let stream = Stream::from_value(&v).unwrap();
        assert_eq!(
            stream.topics_policy,
            Some(topics::Policy::DisableEmptyTopic)
        );
    }

    #[test]
    fn from_value_missing_required_returns_none() {
        let without_stream_id = serde_json::json!({"name": "general"});
        assert!(Stream::from_value(&without_stream_id).is_none());

        let without_name = serde_json::json!({"stream_id": 7});
        assert!(Stream::from_value(&without_name).is_none());
    }

    #[test]
    fn from_value_missing_optionals_uses_defaults() {
        let v = serde_json::json!({"stream_id": 1, "name": "general"});
        let stream = Stream::from_value(&v).unwrap();
        assert_eq!(stream.id, 1);
        assert_eq!(stream.name, "general");
        assert_eq!(stream.description, "");
        assert!(!stream.invite_only);
        assert!(!stream.is_muted);
        assert_eq!(stream.color, None);
        assert_eq!(stream.topics_policy, None);
    }

    /// Old servers omit the field; newer/unknown variants must not break
    /// deserialization.
    #[test]
    fn from_value_tolerates_missing_and_unknown_topics_policy() {
        let missing = serde_json::json!({"stream_id": 1, "name": "general"});
        assert_eq!(Stream::from_value(&missing).unwrap().topics_policy, None);

        let unknown = serde_json::json!({
            "stream_id": 2,
            "name": "future",
            "topics_policy": "future_unknown_policy"
        });
        assert_eq!(Stream::from_value(&unknown).unwrap().topics_policy, None);
    }
}
