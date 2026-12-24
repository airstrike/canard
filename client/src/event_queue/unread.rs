//! The unread messages of the signed-in user.

use std::collections::HashSet;

use canard_model::people::People;
pub use canard_model::place::Place;
use serde_json::Value;

/// The direct conversation between these people and the signed-in user, whose
/// id is `me`. The server sometimes leaves out that id, so it is added.
fn direct(people: impl IntoIterator<Item = i64>, me: i64) -> Place {
    Place::Direct(People::new(people.into_iter().chain([me])))
}

/// An unread message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: i64,
    pub place: Place,
    /// Whether it mentions the signed-in person.
    pub is_mention: bool,
}

/// Messages were marked as read or unread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Read(Vec<i64>),
    /// All messages in the organization were marked as read.
    AllRead,
    Unread(Vec<Message>),
}

impl Change {
    /// Read an `update_message_flags` event for the `read` flag. `me` is the id
    /// of the signed-in user.
    pub(super) fn from_event(event: &Value, me: i64) -> Option<Self> {
        let op = event.get("op").or_else(|| event.get("operation"))?;
        match op.as_str()? {
            "add" if event.get("all").and_then(Value::as_bool) == Some(true) => Some(Self::AllRead),
            "add" => Some(Self::Read(ids(event.get("messages")))),
            "remove" => {
                let details = event.get("message_details")?.as_object()?;
                let messages = details.iter().filter_map(|(id, detail)| {
                    let place = match detail.get("type")?.as_str()? {
                        "stream" => Place::Topic {
                            stream_id: detail.get("stream_id")?.as_i64()?,
                            topic: detail.get("topic")?.as_str()?.to_owned(),
                        },
                        _ => direct(ids(detail.get("user_ids")), me),
                    };
                    Some(Message {
                        id: id.parse().ok()?,
                        place,
                        is_mention: detail.get("mentioned").and_then(Value::as_bool) == Some(true),
                    })
                });
                Some(Self::Unread(messages.collect()))
            }
            _ => None,
        }
    }
}

/// Whether the `/api/v1/register` response body leaves out the oldest unread
/// messages. The server sends at most 50,000.
pub(super) fn is_cut(body: &Value) -> bool {
    body["unread_msgs"]["old_unreads_missing"] == true
}

/// Read the `unread_msgs` of the `/api/v1/register` response body. `me` is the
/// id of the signed-in user.
pub(super) fn from_register(body: &Value, me: i64) -> Vec<Message> {
    let Some(unread) = body.get("unread_msgs") else {
        return Vec::new();
    };
    let mentions: HashSet<i64> = ids(unread.get("mentions")).into_iter().collect();
    let list = |name: &str| unread.get(name).and_then(Value::as_array);
    let topics = list("streams").into_iter().flatten().filter_map(|it| {
        let place = Place::Topic {
            stream_id: it.get("stream_id")?.as_i64()?,
            topic: it.get("topic")?.as_str()?.to_owned(),
        };
        Some((place, it))
    });
    let people = list("pms").into_iter().flatten().filter_map(|it| {
        // Before feature level 119, only `sender_id` is sent.
        let other = it.get("other_user_id").or_else(|| it.get("sender_id"))?;
        Some((direct(other.as_i64(), me), it))
    });
    let groups = list("huddles").into_iter().flatten().filter_map(|it| {
        let people = it.get("user_ids_string")?.as_str()?.split(',');
        let people = people.filter_map(|id| id.trim().parse().ok());
        Some((direct(people, me), it))
    });
    topics
        .chain(people)
        .chain(groups)
        .flat_map(|(place, it)| {
            let ids = ids(it.get("unread_message_ids"));
            ids.into_iter().map(move |id| (id, place.clone()))
        })
        .map(|(id, place)| Message {
            id,
            place,
            is_mention: mentions.contains(&id),
        })
        .collect()
}

fn ids(value: Option<&Value>) -> Vec<i64> {
    let ids = value.and_then(Value::as_array).into_iter().flatten();
    ids.filter_map(Value::as_i64).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn topic(stream_id: i64, topic: &str) -> Place {
        Place::Topic {
            stream_id,
            topic: topic.into(),
        }
    }

    #[test]
    fn a_registration_names_all_that_is_unread_and_where_it_is() {
        let body = json!({"unread_msgs": {
            "count": 7,
            "streams": [
                {"stream_id": 4, "topic": "Boats", "unread_message_ids": [10, 12]},
                {"stream_id": 5, "topic": "", "unread_message_ids": [11]},
            ],
            "pms": [
                {"other_user_id": 7, "sender_id": 7, "unread_message_ids": [13]},
                {"sender_id": 8, "unread_message_ids": [14]},
                {"other_user_id": 1, "unread_message_ids": [15]},
            ],
            "huddles": [{"user_ids_string": "1,7,8", "unread_message_ids": [16]}],
            "mentions": [12, 16],
            "old_unreads_missing": false,
        }});
        let unread = from_register(&body, 1);
        let found: Vec<_> = unread
            .into_iter()
            .map(|it| (it.id, it.place, it.is_mention))
            .collect();
        assert_eq!(
            found,
            [
                (10, topic(4, "Boats"), false),
                (12, topic(4, "Boats"), true),
                (11, topic(5, ""), false),
                (13, direct([7], 1), false),
                (14, direct([8], 1), false),
                (15, direct([], 1), false),
                (16, direct([7, 8], 1), true),
            ]
        );
        assert!(from_register(&json!({}), 1).is_empty());
        assert!(!is_cut(&body) && !is_cut(&json!({})));
        assert!(is_cut(
            &json!({"unread_msgs": {"old_unreads_missing": true}})
        ));
    }

    #[test]
    fn messages_are_read_one_by_one_or_all_at_once() {
        let read = json!({"op": "add", "flag": "read", "messages": [3, 4], "all": false});
        assert_eq!(Change::from_event(&read, 1), Some(Change::Read(vec![3, 4])));
        let all = json!({"op": "add", "flag": "read", "messages": [], "all": true});
        assert_eq!(Change::from_event(&all, 1), Some(Change::AllRead));
    }

    #[test]
    fn a_message_that_is_unread_again_says_where_it_is() {
        let event = json!({
            "op": "remove",
            "flag": "read",
            "messages": [3, 4, 5],
            "all": false,
            "message_details": {
                "3": {"type": "stream", "stream_id": 4, "topic": "Boats", "mentioned": true},
                "4": {"type": "private", "user_ids": [9, 7]},
                "5": {"type": "private", "user_ids": []},
            },
        });
        let Some(Change::Unread(messages)) = Change::from_event(&event, 1) else {
            panic!("expected unread messages");
        };
        let found: Vec<_> = messages
            .into_iter()
            .map(|it| (it.id, it.place, it.is_mention))
            .collect();
        assert_eq!(
            found,
            [
                (3, topic(4, "Boats"), true),
                (4, direct([7, 9], 1), false),
                (5, direct([], 1), false),
            ]
        );
    }
}
