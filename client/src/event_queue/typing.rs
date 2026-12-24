//! Typing notifications: who is typing, and the settings for sending them.

use std::time::Duration;

use canard_model::people::People;
use canard_model::place::Place;
use serde_json::Value;

/// The operation conveyed by a `typing` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Op {
    /// The sender started typing.
    Start,
    /// The sender stopped typing.
    Stop,
}

impl Op {
    /// Parse the wire value of a typing op.
    pub(crate) fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "start" => Some(Self::Start),
            "stop" => Some(Self::Stop),
            _ => None,
        }
    }

    /// The wire value.
    pub(crate) fn to_wire(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
        }
    }
}

/// A typing notification: someone started or stopped typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// The user who is typing.
    pub sender_id: i64,
    /// The conversation they are typing in.
    pub place: Place,
    /// Whether they started or stopped.
    pub op: Op,
}

impl Notice {
    /// Read a `typing` event.
    pub(super) fn from_event(event: &Value) -> Option<Self> {
        let sender_id = event.get("sender")?.get("user_id")?.as_i64()?;
        let place = match event.get("message_type").and_then(Value::as_str) {
            Some("stream" | "channel") => Place::Topic {
                stream_id: event.get("stream_id")?.as_i64()?,
                topic: event.get("topic")?.as_str()?.to_owned(),
            },
            // Servers before feature level 58 don't send a `message_type`, and
            // only have typing notifications in direct messages.
            _ => {
                let people = event.get("recipients")?.as_array()?.iter();
                let people = people.filter_map(|person| person.get("user_id")?.as_i64());
                Place::Direct(People::new(people.chain([sender_id])))
            }
        };
        Some(Self {
            sender_id,
            place,
            op: Op::from_wire(event.get("op")?.as_str()?)?,
        })
    }
}

/// The timing of typing notifications, and where the signed-in user wants to
/// send them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Policy {
    /// Whether the user sends typing notifications in direct messages.
    pub is_sent_direct: bool,
    /// Whether the user sends typing notifications in channels.
    pub is_sent_in_channels: bool,
    /// How long someone is shown as typing if no new notification arrives.
    pub expiry: Duration,
    /// The time between notifications while the user keeps typing.
    pub interval: Duration,
    /// How long after the last keystroke the user counts as no longer typing.
    pub pause: Duration,
}

impl Default for Policy {
    /// The times for servers that don't send them. Nothing is sent before the
    /// server says that the user wants to send typing notifications.
    fn default() -> Self {
        Self {
            is_sent_direct: false,
            is_sent_in_channels: false,
            expiry: Duration::from_secs(15),
            interval: Duration::from_secs(10),
            pause: Duration::from_secs(5),
        }
    }
}

const DIRECT: &str = "send_private_typing_notifications";
const CHANNELS: &str = "send_stream_typing_notifications";

impl Policy {
    /// Read the settings from the `/api/v1/register` response body.
    pub(super) fn from_register(body: &Value) -> Self {
        let mut policy = Self::default();
        let settings = body.get("user_settings");
        for name in [DIRECT, CHANNELS] {
            if let Some(value) = settings.and_then(|settings| settings.get(name)) {
                policy.set(name, value);
            }
        }
        let time = |name: &str| {
            let name = format!("server_typing_{name}_period_milliseconds");
            let time = body.get(name)?.as_u64().filter(|time| *time > 0)?;
            Some(Duration::from_millis(time))
        };
        policy.expiry = time("started_expiry").unwrap_or(policy.expiry);
        policy.interval = time("started_wait").unwrap_or(policy.interval);
        policy.pause = time("stopped_wait").unwrap_or(policy.pause);
        policy
    }

    /// Apply a `user_settings` event. Returns whether it changed anything.
    pub(super) fn follow(&mut self, event: &Value) -> bool {
        let before = *self;
        if event.get("type").and_then(Value::as_str) == Some("user_settings")
            && let Some(name) = event.get("property").and_then(Value::as_str)
            && let Some(value) = event.get("value")
        {
            self.set(name, value);
        }
        before != *self
    }

    fn set(&mut self, name: &str, value: &Value) {
        let Some(value) = value.as_bool() else {
            return;
        };
        match name {
            DIRECT => self.is_sent_direct = value,
            CHANNELS => self.is_sent_in_channels = value,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_notice_names_the_conversation_it_is_about() {
        let direct = json!({
            "type": "typing", "op": "start", "message_type": "direct",
            "sender": {"user_id": 7}, "recipients": [{"user_id": 9}, {"user_id": 7}],
        });
        let notice = Notice::from_event(&direct).unwrap();
        assert_eq!((notice.sender_id, notice.op), (7, Op::Start));
        assert_eq!(notice.place, Place::Direct(People::new([7, 9])));
        let channel = json!({
            "type": "typing", "op": "stop", "message_type": "stream",
            "sender": {"user_id": 7}, "stream_id": 4, "topic": "Boats",
        });
        let notice = Notice::from_event(&channel).unwrap();
        let topic = Place::Topic {
            stream_id: 4,
            topic: "Boats".into(),
        };
        assert_eq!((notice.place, notice.op), (topic, Op::Stop));
        // A notification without a conversation is ignored, because it isn't
        // clear where to show it.
        assert_eq!(
            Notice::from_event(&json!({"op": "start", "sender": {"user_id": 7}})),
            None
        );
    }

    #[test]
    fn no_typing_notices_are_sent_before_the_setting_is_known() {
        let is_silent = |policy: Policy| !policy.is_sent_direct && !policy.is_sent_in_channels;
        assert!(is_silent(Policy::default()));
        assert!(is_silent(Policy::from_register(
            &json!({"user_settings": {}})
        )));
        let body = json!({"user_settings": {DIRECT: true}});
        let policy = Policy::from_register(&body);
        assert!(policy.is_sent_direct && !policy.is_sent_in_channels);
    }

    #[test]
    fn the_server_sets_the_times_and_the_user_allows_the_notices() {
        let body = json!({
            "server_typing_started_expiry_period_milliseconds": 4000,
            "server_typing_started_wait_period_milliseconds": 3000,
            "server_typing_stopped_wait_period_milliseconds": 2000,
            "user_settings": {DIRECT: false, CHANNELS: true},
        });
        let mut policy = Policy::from_register(&body);
        assert!(!policy.is_sent_direct && policy.is_sent_in_channels);
        assert_eq!(policy.expiry, Duration::from_secs(4));
        assert_eq!(policy.interval, Duration::from_secs(3));
        assert_eq!(policy.pause, Duration::from_secs(2));
        let event = |name: &str| {
            json!({"type": "user_settings", "op": "update",
            "property": name, "value": false})
        };
        assert!(policy.follow(&event(CHANNELS)) && !policy.is_sent_in_channels);
        assert!(!policy.follow(&event("enter_sends")));
        assert_eq!(Policy::from_register(&json!({})), Policy::default());
    }
}
