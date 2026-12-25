//! Messages that the signed-in user sent, with the topics they were moved
//! between.

use std::cmp::Reverse;

use canard_model::people::People;
use canard_model::topic::Name;
use serde::Deserialize;

/// A message that the signed-in user sent.
#[derive(Debug, Clone)]
pub struct Sent {
    pub id: i64,
    /// Everyone in the conversation of a direct message, which can't be moved.
    /// `None` for a message in a channel.
    people: Option<People>,
    /// The channel and topic it is in, followed by the ones it was in before,
    /// newest first, as far as the server says. Empty for a direct message.
    places: Vec<(i64, Name)>,
    /// Whether it was edited or moved, but the server doesn't say where it was
    /// before.
    is_uncertain: bool,
}

impl Sent {
    /// Whether it is in this direct conversation.
    pub fn is_with(&self, people: &People) -> bool {
        self.people.as_ref() == Some(people)
    }

    /// Whether it is in this topic.
    pub fn is_in(&self, stream_id: i64, topic: &Name) -> bool {
        self.places
            .first()
            .is_some_and(|place| is_same(place, stream_id, topic))
    }

    /// Whether it was in this topic at some point, or may have been because the
    /// server doesn't say.
    pub fn was_in(&self, stream_id: i64, topic: &Name) -> bool {
        let mut places = self.places.iter();
        self.is_uncertain || places.any(|place| is_same(place, stream_id, topic))
    }
}

/// Whether a server treats this name as the empty topic, "general chat".
pub fn is_unnamed(topic: &str) -> bool {
    let name = topic.trim().to_lowercase();
    ["", "(no topic)", "general chat"].contains(&name.as_str())
}

/// Whether a topic is the same as this one. "(no topic)" from older servers is
/// the same as an empty name.
fn is_same((channel, name): &(i64, Name), stream_id: i64, topic: &Name) -> bool {
    let plain = |name: &Name| {
        if is_unnamed(name.as_str()) {
            Name::default()
        } else {
            Name::from(name.as_str().trim())
        }
    };
    *channel == stream_id && plain(name) == plain(topic)
}

/// A message as the server sends it.
#[derive(Debug, Deserialize)]
pub(super) struct Raw {
    pub id: i64,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    stream_id: Option<i64>,
    #[serde(default)]
    display_recipient: serde_json::Value,
    #[serde(default)]
    subject: Name,
    /// Missing if the message was never edited or moved, or if the organization
    /// hides the history.
    #[serde(default)]
    edit_history: Option<Vec<Change>>,
    /// When it was last edited. Older servers also set this when it was moved.
    #[serde(default)]
    last_edit_timestamp: Option<i64>,
    #[serde(default)]
    last_moved_timestamp: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct Change {
    #[serde(default)]
    timestamp: i64,
    #[serde(default, alias = "prev_subject")]
    prev_topic: Option<Name>,
    #[serde(default)]
    prev_stream: Option<i64>,
}

impl Raw {
    /// Convert to a [`Sent`]. `None` if the server doesn't say which
    /// conversation it is in.
    pub fn read(self) -> Option<Sent> {
        let Some(stream_id) = self.stream_id else {
            let people = self.display_recipient.as_array()?.iter();
            let people = people.map(|person| person.get("id")?.as_i64());
            return Some(Sent {
                id: self.id,
                people: Some(People::new(people.collect::<Option<Vec<_>>>()?)),
                places: Vec::new(),
                is_uncertain: false,
            });
        };
        let mut place = (stream_id, self.subject);
        let has_changed = self.last_edit_timestamp.or(self.last_moved_timestamp);
        let is_uncertain = self.edit_history.is_none() && has_changed.is_some();
        let mut changes = self.edit_history.unwrap_or_default();
        changes.sort_by_key(|change| Reverse(change.timestamp));
        let mut places = vec![place.clone()];
        for change in changes {
            place.0 = change.prev_stream.unwrap_or(place.0);
            place.1 = change.prev_topic.unwrap_or(place.1);
            places.push(place.clone());
        }
        Some(Sent {
            id: self.id,
            people: None,
            places,
            is_uncertain,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(changes: &Value) -> Sent {
        let mut message = json!({"id": 7, "stream_id": 2, "subject": "ships", "content": "ahoy"});
        let changes = changes.as_object().unwrap().clone();
        message.as_object_mut().unwrap().extend(changes);
        serde_json::from_value::<Raw>(message)
            .unwrap()
            .read()
            .unwrap()
    }

    #[test]
    fn the_earlier_topics_of_a_moved_message_are_known() {
        let sent = read(&json!({"last_moved_timestamp": 30, "edit_history": [
            {"timestamp": 30, "prev_topic": "rafts", "topic": "ships"},
            {"timestamp": 20, "prev_content": "ahoi"},
            {"timestamp": 10, "prev_subject": "Boats", "prev_stream": 6, "stream": 2},
        ]}));
        assert!(sent.is_in(2, &"ships".into()) && sent.was_in(2, &"ships".into()));
        assert!(sent.was_in(2, &"rafts".into()) && sent.was_in(6, &"boats".into()));
        assert!(!sent.is_in(2, &"rafts".into()));
        assert!(!sent.was_in(6, &"rafts".into()) && !sent.was_in(2, &"boats".into()));
    }

    #[test]
    fn a_message_without_a_visible_history_can_be_from_any_topic() {
        for time in ["last_moved_timestamp", "last_edit_timestamp"] {
            assert!(read(&json!({time: 30})).was_in(6, &"boats".into()));
        }
        assert!(!read(&json!({})).was_in(6, &"boats".into()));
        let edited = json!({"last_edit_timestamp": 30, "edit_history": [{"timestamp": 30}]});
        assert!(!read(&edited).was_in(6, &"boats".into()));
    }

    #[test]
    fn a_direct_message_is_only_in_its_own_conversation() {
        let direct = json!({"id": 7, "content": "ahoy", "last_edit_timestamp": 30,
            "display_recipient": [{"id": 9}, {"id": 2}]});
        let sent = serde_json::from_value::<Raw>(direct).unwrap();
        let sent = sent.read().unwrap();
        assert!(sent.is_with(&People::new([2, 9])));
        assert!(!sent.is_with(&People::new([2])) && !sent.is_with(&People::new([2, 3, 9])));
        assert!(!sent.is_in(2, &"".into()) && !sent.was_in(2, &"".into()));
        assert!(!read(&json!({"subject": ""})).is_with(&People::new([2])));
    }

    #[test]
    fn the_topic_without_a_name_is_the_same_on_every_server() {
        for name in ["", "(no topic)", "general chat"] {
            assert!(read(&json!({"subject": name})).is_in(2, &"".into()));
        }
    }
}
