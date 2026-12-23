//! The topics of a channel, and what they are called.

use super::*;

/// The name a topic is stored under. The unnamed topic has two stand-ins.
pub fn name(written: &str) -> String {
    match written.trim() {
        "general chat" | "(no topic)" => String::new(),
        name => name.to_string(),
    }
}

/// What a topic is called for a client, which may not know the unnamed one.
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
