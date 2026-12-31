//! Converts the JSON of events to [`Event`]s.

use canard_model::topic::Name;

use super::registration::parse_subscriptions;
use super::{
    Event, channel, emoji, folder, linkifier, reaction, setting, subscription, topic, typing,
    unread, user,
};
use crate::presence;

/// The events in the response to one poll.
pub(super) struct Batch {
    /// The id of the newest event, even if Canard doesn't use that event.
    pub last_event_id: Option<i64>,
    /// The events that Canard uses.
    pub events: Vec<Event>,
}

/// Read the events that are newer than the id `last` from the `/api/v1/events`
/// response body, and apply them to the `policy`.
pub(super) fn batch(body: &serde_json::Value, last: i64, policy: &mut channel::Policy) -> Batch {
    let mut batch = Batch {
        last_event_id: None,
        events: Vec::new(),
    };
    for event in body
        .get("events")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        // The server sends an event again as long as no poll confirms its id,
        // so the id counts even if Canard doesn't use the event.
        let Some(id) = event.get("id").and_then(|v| v.as_i64()) else {
            tracing::warn!("event without an id");
            continue;
        };
        if id <= batch.last_event_id.unwrap_or(last) {
            continue;
        }
        batch.last_event_id = Some(id);
        batch.events.extend(parse_event(event, policy));
        let changes = policy.follow(event).into_iter();
        batch
            .events
            .extend(changes.map(|(stream_id, is_closed)| Event::Channel {
                stream_id,
                change: channel::Change::Closed(is_closed),
            }));
        batch
            .events
            .extend(policy.new_rights(event).map(Event::Rights));
        batch
            .events
            .extend(policy.new_direct(event).map(Event::Direct));
        batch
            .events
            .extend(policy.new_typing(event).map(Event::TypingPolicy));
    }
    batch
}

/// The ids of the messages in an event, from `message_ids`, or from
/// `message_id` if that is missing.
fn message_ids(event: &serde_json::Value) -> Vec<i64> {
    match event.get("message_ids").and_then(|v| v.as_array()) {
        Some(ids) => ids.iter().filter_map(|v| v.as_i64()).collect(),
        None => event
            .get("message_id")
            .and_then(|v| v.as_i64())
            .into_iter()
            .collect(),
    }
}

/// Parse a single Zulip event JSON object into a typed event.
///
/// Events are keyed by `"type"` with an optional `"op"` field. Per-variant
/// field-level quirks live in the relevant `from_value` / `from_wire`
/// helpers (e.g. [`Name::from_value`] reads a topic from `topic` or
/// `subject`).
fn parse_event(event: &serde_json::Value, policy: &channel::Policy) -> Option<Event> {
    let event_type = event.get("type").and_then(|v| v.as_str())?;

    match event_type {
        "message" => {
            let mut message = canard_model::message::Message::from_value(event.get("message")?)?;
            message.flags = event
                .get("flags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            Some(Event::Message(message))
        }
        "update_message" => {
            let message_id = event.get("message_id").and_then(|v| v.as_i64())?;
            let content = event
                .get("content")
                .and_then(|v| v.as_str())
                .map(String::from);
            let rendered_content = event
                .get("rendered_content")
                .and_then(|v| v.as_str())
                .map(String::from);
            Some(Event::UpdateMessage {
                message_id,
                content,
                rendered_content,
                topic: Name::from_value(event),
                message_ids: message_ids(event),
                new_stream_id: event.get("new_stream_id").and_then(|v| v.as_i64()),
                stream_id: event.get("stream_id").and_then(|v| v.as_i64()),
                old_topic: event
                    .get("orig_subject")
                    .and_then(|v| v.as_str())
                    .map(Name::from),
                is_whole_topic: event.get("propagate_mode").and_then(|v| v.as_str())
                    == Some("change_all"),
            })
        }
        "delete_message" => {
            let message_ids = message_ids(event);
            (!message_ids.is_empty()).then_some(Event::DeleteMessage { message_ids })
        }
        "reaction" => {
            let message_id = event.get("message_id").and_then(|v| v.as_i64())?;
            let reaction = serde_json::from_value(event.clone()).ok()?;
            let op = reaction::Op::from_wire(event.get("op").and_then(|v| v.as_str())?)?;
            Some(Event::Reaction {
                message_id,
                reaction,
                op,
            })
        }
        "stream" | "subscription" if event.get("property").is_some() => Some(Event::Channel {
            stream_id: event.get("stream_id").and_then(|v| v.as_i64())?,
            change: channel::Change::from_event(event)?,
        }),
        "update_message_flags" => {
            let flag = event.get("flag").and_then(|v| v.as_str());
            if flag == Some("read") {
                return unread::Change::from_event(event, policy.me()).map(Event::Unread);
            }
            let is_star = flag == Some("starred");
            let ids = event.get("messages").and_then(|v| v.as_array());
            is_star.then(|| Event::Starred {
                message_ids: ids
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_i64())
                    .collect(),
                is_starred: event.get("op").and_then(|v| v.as_str()) == Some("add"),
            })
        }
        "user_topic" => topic::Preference::from_value(event).map(Event::Topic),
        "realm_emoji" => emoji::from_value(event).map(Event::CustomEmoji),
        "realm_linkifiers" => linkifier::from_value(event).map(Event::Linkifiers),
        "channel_folder" => folder::Change::from_event(event).map(Event::Folder),
        "subscription" => {
            let op = subscription::Op::from_wire(event.get("op").and_then(|v| v.as_str())?)?;
            Some(Event::Subscription {
                op,
                subscriptions: parse_subscriptions(event, policy),
            })
        }
        "realm_user" => user::Change::from_event(event).map(Event::User),
        "presence" => {
            let user_id = event.get("user_id").and_then(|v| v.as_i64())?;
            let presence_value = event.get("presence")?;
            let info = presence::Info::from_slim(user_id, presence_value)?;
            Some(Event::Presence(info))
        }
        "user_status" => Some(Event::Status {
            user_id: event.get("user_id").and_then(|v| v.as_i64())?,
            change: canard_model::status::Change::from_value(event),
        }),
        "typing" => typing::Notice::from_event(event).map(Event::Typing),
        // Settings for typing notifications are read by `policy.new_typing`.
        "user_settings" => {
            setting::from_event(event).map(|(name, value)| Event::Setting { name, value })
        }
        "heartbeat" => Some(Event::Heartbeat),
        _ => {
            tracing::debug!("unhandled event type: {event_type}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_event(event: &serde_json::Value) -> Option<Event> {
        super::parse_event(event, &channel::Policy::default())
    }

    #[test]
    fn a_batch_counts_the_events_it_does_not_understand() {
        let body = serde_json::json!({"events": [
            {"type": "heartbeat", "id": 4},
            {"type": "heartbeat", "id": 5},
            {"type": "invented_yesterday", "id": 6},
            {"type": "heartbeat"},
        ]});
        let mut policy = channel::Policy::default();
        let batch = super::batch(&body, 4, &mut policy);
        assert_eq!(batch.last_event_id, Some(6));
        assert_eq!(batch.events.len(), 1);
        assert_eq!(super::batch(&body, 6, &mut policy).last_event_id, None);
        assert_eq!(
            super::batch(&serde_json::json!({}), 6, &mut policy).last_event_id,
            None
        );
    }

    #[test]
    fn parse_message_event() {
        let event = serde_json::json!({
            "type": "message",
            "id": 1,
            "message": {
                "id": 100,
                "sender_id": 42,
                "stream_id": 5,
                "subject": "greetings",
                "content": "hello",
                "rendered_content": "<p>hello</p>",
                "timestamp": 1700000000,
                "sender_full_name": "Test User",
                "sender_email": "test@example.com",
                "avatar_url": null
            },
            "flags": ["read"]
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Message(msg) => {
                assert_eq!(msg.id, 100);
                assert_eq!(msg.topic.as_str(), "greetings");
                assert_eq!(msg.flags, vec!["read"]);
            }
            other => panic!("expected Message, got {other:?}"),
        }
    }

    #[test]
    fn a_live_message_and_a_move_can_name_the_topic_either_way() {
        let read = |names: serde_json::Value| {
            let mut message = serde_json::json!({"id": 100, "sender_id": 42, "stream_id": 5});
            let mut update = serde_json::json!({"type": "update_message", "message_id": 100});
            for (key, name) in names.as_object().unwrap() {
                message[key] = name.clone();
                update[key] = name.clone();
            }
            let message = serde_json::json!({"type": "message", "message": message});
            match (parse_event(&message), parse_event(&update)) {
                (Some(Event::Message(message)), Some(Event::UpdateMessage { topic, .. })) => {
                    [message.topic, topic.unwrap()]
                }
                other => panic!("expected a message and an update, got {other:?}"),
            }
        };
        let boats = [Name::from("boats"), Name::from("boats")];
        assert_eq!(read(serde_json::json!({"topic": "boats"})), boats);
        assert_eq!(read(serde_json::json!({"subject": "boats"})), boats);
        let both = serde_json::json!({"topic": "boats", "subject": "ships"});
        assert_eq!(read(both), boats);
    }

    #[test]
    fn parse_heartbeat_event() {
        let event = serde_json::json!({"type": "heartbeat", "id": 5});
        let parsed = parse_event(&event).unwrap();
        assert!(matches!(parsed, Event::Heartbeat));
    }

    #[test]
    fn parse_reaction_event() {
        let event = serde_json::json!({
            "type": "reaction",
            "id": 2,
            "op": "add",
            "message_id": 100,
            "user_id": 42,
            "emoji_name": "+1",
            "emoji_code": "1f44d"
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Reaction {
                message_id,
                reaction,
                op,
            } => {
                assert_eq!(message_id, 100);
                assert_eq!(reaction.user_id, 42);
                assert_eq!(reaction.emoji_name, "+1");
                assert_eq!(reaction.emoji_code, "1f44d");
                assert_eq!(op, reaction::Op::Add);
            }
            other => panic!("expected Reaction, got {other:?}"),
        }
    }

    #[test]
    fn parse_update_message_event() {
        let event = serde_json::json!({
            "type": "update_message",
            "id": 3,
            "message_id": 100,
            "rendered_content": "<p>edited</p>",
            "subject": "new topic"
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::UpdateMessage {
                message_id,
                rendered_content,
                topic,
                ..
            } => {
                assert_eq!(message_id, 100);
                assert_eq!(rendered_content.as_deref(), Some("<p>edited</p>"));
                assert_eq!(topic.as_ref().map(Name::as_str), Some("new topic"));
            }
            other => panic!("expected UpdateMessage, got {other:?}"),
        }
    }

    #[test]
    fn an_update_names_every_message_that_moved_and_where_to() {
        let moved = |event: serde_json::Value| match parse_event(&event) {
            Some(Event::UpdateMessage {
                message_id,
                message_ids,
                new_stream_id,
                ..
            }) => (message_id, message_ids, new_stream_id),
            other => panic!("expected UpdateMessage, got {other:?}"),
        };
        assert_eq!(
            moved(serde_json::json!({
                "type": "update_message",
                "message_id": 101,
                "message_ids": [100, 101, 102],
                "stream_id": 5,
                "new_stream_id": 6,
                "propagate_mode": "change_all"
            })),
            (101, vec![100, 101, 102], Some(6))
        );
        // An edit without a move, from a server that only sends `message_id`.
        assert_eq!(
            moved(serde_json::json!({
                "type": "update_message",
                "message_id": 101,
                "stream_id": 5,
                "content": "edited"
            })),
            (101, vec![101], None)
        );
    }

    #[test]
    fn a_renamed_topic_says_what_it_was_called() {
        let event = serde_json::json!({
            "type": "update_message",
            "message_id": 101,
            "stream_id": 5,
            "orig_subject": "boats",
            "subject": "\u{2714} boats",
            "propagate_mode": "change_all"
        });
        let Some(Event::UpdateMessage {
            stream_id,
            old_topic,
            topic,
            is_whole_topic,
            ..
        }) = parse_event(&event)
        else {
            panic!("expected an update");
        };
        assert_eq!(stream_id, Some(5));
        assert_eq!(old_topic.as_ref().map(Name::as_str), Some("boats"));
        assert_eq!(topic.as_ref().map(Name::as_str), Some("\u{2714} boats"));
        assert!(is_whole_topic);
    }

    #[test]
    fn parse_delete_message_event() {
        let event = serde_json::json!({
            "type": "delete_message",
            "id": 4,
            "message_ids": [100, 101, 102]
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::DeleteMessage { message_ids } => {
                assert_eq!(message_ids, vec![100, 101, 102]);
            }
            other => panic!("expected DeleteMessage, got {other:?}"),
        }
    }

    #[test]
    fn a_deletion_may_name_one_message() {
        let deleted = |event: serde_json::Value| match parse_event(&event) {
            Some(Event::DeleteMessage { message_ids }) => Some(message_ids),
            _ => None,
        };
        assert_eq!(
            deleted(serde_json::json!({"type": "delete_message", "message_id": 100})),
            Some(vec![100])
        );
        assert_eq!(deleted(serde_json::json!({"type": "delete_message"})), None);
    }

    #[test]
    fn parse_unknown_event_returns_none() {
        let event = serde_json::json!({"type": "unknown_event", "id": 99});
        assert!(parse_event(&event).is_none());
    }

    #[test]
    fn parse_subscription_event() {
        let event = serde_json::json!({
            "type": "subscription",
            "id": 6,
            "op": "add",
            "subscriptions": [
                {
                    "stream_id": 10,
                    "name": "new-stream",
                    "description": "",
                    "invite_only": false,
                    "is_muted": false,
                    "color": "#ff0000"
                }
            ]
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Subscription { op, subscriptions } => {
                assert_eq!(op, subscription::Op::Add);
                assert_eq!(subscriptions.len(), 1);
                assert_eq!(subscriptions[0].id, 10);
                assert_eq!(subscriptions[0].name, "new-stream");
            }
            other => panic!("expected Subscription, got {other:?}"),
        }
    }

    #[test]
    fn parse_presence_event() {
        let event = serde_json::json!({
            "type": "presence",
            "id": 7,
            "user_id": 42,
            "email": "user@example.com",
            "presence": {"website": {"status": "active", "timestamp": 1700000000}}
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Presence(info) => {
                assert_eq!(info.user_id, 42);
                assert_eq!(info.status, presence::Status::Active);
                assert_eq!(info.last_active, Some(1700000000));
            }
            other => panic!("expected Presence, got {other:?}"),
        }
    }

    #[test]
    fn parse_typing_event() {
        let event = serde_json::json!({
            "type": "typing",
            "id": 8,
            "op": "start",
            "sender": {"user_id": 42, "email": "user@example.com"},
            "recipients": [{"user_id": 7}, {"user_id": 42}]
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Typing(notice) => {
                assert_eq!(notice.sender_id, 42);
                assert_eq!(notice.op, typing::Op::Start);
            }
            other => panic!("expected Typing, got {other:?}"),
        }
    }

    #[test]
    fn parse_message_without_stream_id() {
        let event = serde_json::json!({
            "type": "message",
            "id": 9,
            "message": {
                "id": 200,
                "sender_id": 42,
                "subject": "",
                "content": "direct message",
                "rendered_content": "<p>direct message</p>",
                "timestamp": 1700000000,
                "sender_full_name": "Test User",
                "sender_email": "test@example.com"
            },
            "flags": []
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Message(msg) => {
                assert_eq!(msg.id, 200);
                assert!(msg.stream_id.is_none());
            }
            other => panic!("expected Message, got {other:?}"),
        }
    }

    #[test]
    fn parse_reaction_event_with_unknown_op_returns_none() {
        let event = serde_json::json!({
            "type": "reaction",
            "id": 2,
            "op": "mystery",
            "message_id": 100,
            "user_id": 42,
            "emoji_name": "+1",
            "emoji_code": "1f44d"
        });
        assert!(parse_event(&event).is_none());
    }

    #[test]
    fn parse_subscription_event_with_unknown_op_returns_none() {
        let event = serde_json::json!({
            "type": "subscription",
            "id": 6,
            "op": "mystery",
            "subscriptions": []
        });
        assert!(parse_event(&event).is_none());
    }

    #[test]
    fn parse_typing_event_with_unknown_op_returns_none() {
        let event = serde_json::json!({
            "type": "typing",
            "id": 8,
            "op": "mystery",
            "sender": {"user_id": 42, "email": "user@example.com"},
            "recipients": [{"user_id": 7}, {"user_id": 42}]
        });
        assert!(parse_event(&event).is_none());
    }

    #[test]
    fn parse_subscription_event_update_op() {
        let event = serde_json::json!({
            "type": "subscription",
            "id": 6,
            "op": "update",
            "subscriptions": []
        });
        let parsed = parse_event(&event).unwrap();
        match parsed {
            Event::Subscription { op, .. } => {
                assert_eq!(op, subscription::Op::Update);
            }
            other => panic!("expected Subscription, got {other:?}"),
        }
    }
}
