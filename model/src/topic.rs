//! Topics, and whether a user muted or follows them.

mod name;

use serde::{Deserialize, Serialize};

pub use name::Name;

/// A topic within a Zulip stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Topic {
    /// The topic name.
    pub name: Name,
    /// The message ID of the most recent message in this topic.
    #[serde(default)]
    pub max_id: i64,
}

/// The visibility of a topic for a user. It overrides the setting of the
/// channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    /// The same as the channel.
    #[default]
    Inherit,
    Muted,
    /// Not muted, even if the channel is.
    Unmuted,
    Followed,
}

impl Visibility {
    /// Read a `visibility_policy` of the Zulip API. An unknown number counts as
    /// [`Inherit`](Self::Inherit).
    pub fn from_policy(policy: i64) -> Self {
        match policy {
            1 => Self::Muted,
            2 => Self::Unmuted,
            3 => Self::Followed,
            _ => Self::Inherit,
        }
    }

    /// The number for this policy in the Zulip API.
    pub fn policy(self) -> i64 {
        match self {
            Self::Inherit => 0,
            Self::Muted => 1,
            Self::Unmuted => 2,
            Self::Followed => 3,
        }
    }

    /// Whether a topic is muted, given whether its channel is.
    pub fn is_muted(self, is_channel_muted: bool) -> bool {
        match self {
            Self::Inherit => is_channel_muted,
            Self::Muted => true,
            Self::Unmuted | Self::Followed => false,
        }
    }

    /// The visibility that mutes or unmutes a topic, given whether its channel
    /// is muted. This is [`Inherit`](Self::Inherit) if the channel already has
    /// the same state.
    pub fn muting(is_muted: bool, is_channel_muted: bool) -> Self {
        match (is_muted, is_channel_muted) {
            (true, false) => Self::Muted,
            (false, true) => Self::Unmuted,
            _ => Self::Inherit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_serialization() {
        let topic = Topic {
            name: "design discussion".into(),
            max_id: 99999,
        };
        let json = serde_json::to_string(&topic).unwrap();
        let deserialized: Topic = serde_json::from_str(&json).unwrap();
        assert_eq!(topic.name, deserialized.name);
        assert_eq!(topic.max_id, deserialized.max_id);
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"name": "some topic"}"#;
        let topic: Topic = serde_json::from_str(json).unwrap();
        assert_eq!(topic.name.as_str(), "some topic");
        assert_eq!(topic.max_id, 0);
    }

    #[test]
    fn a_topic_can_be_muted_and_unmuted_in_any_channel() {
        for is_channel_muted in [false, true] {
            for is_muted in [false, true] {
                let chosen = Visibility::muting(is_muted, is_channel_muted);
                assert_eq!(chosen.is_muted(is_channel_muted), is_muted);
                assert_eq!(Visibility::from_policy(chosen.policy()), chosen);
            }
        }
    }
}
