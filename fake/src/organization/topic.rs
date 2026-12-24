//! The topics of a channel, and their names.

use super::*;

/// The name that a topic is stored under. Clients can use two other names for
/// the topic without a name, which is stored as an empty string.
pub fn name(written: &str) -> String {
    match written.trim() {
        "general chat" | "(no topic)" => String::new(),
        name => name.to_string(),
    }
}

/// The name of a topic for a client. Without the `empty_topic_name` capability,
/// a client gets "general chat" for the topic without a name.
pub(super) fn shown(topic: &str, empty_topics: bool) -> &str {
    if topic.is_empty() && !empty_topics {
        "general chat"
    } else {
        topic
    }
}

impl Organization {
    /// The topics of a channel, latest first.
    pub fn topics(&self, channel: i64, empty_topics: bool) -> Value {
        let mut latest: Vec<(i64, &str)> = Vec::new();
        let newest_first = self.messages.values().rev();
        for message in newest_first {
            if let Some((id, topic)) = message.place.channel()
                && id == channel
                && !latest
                    .iter()
                    .any(|(_, seen)| seen.to_lowercase() == topic.to_lowercase())
            {
                latest.push((message.id, topic));
            }
        }
        latest
            .into_iter()
            .map(|(id, topic)| json!({"name": shown(topic, empty_topics), "max_id": id}))
            .collect()
    }
}
