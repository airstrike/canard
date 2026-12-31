//! The event queue of a client.

use serde_json::{Value, json};

/// An event queue, and what its client asked for.
#[derive(Debug, Clone)]
pub struct Queue {
    pub id: String,
    pub person: i64,
    /// The event types that it receives. `None` means all.
    pub kinds: Option<Vec<String>>,
    pub markdown: bool,
    pub capabilities: Capabilities,
    waiting: Vec<(i64, Value)>,
    next: i64,
}

/// The `client_capabilities` of a client. For a capability that a client
/// doesn't declare, Zulip sends an older form of the events, or none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Deletions have a list of `message_ids`. Without this, there is one event
    /// for each message, with a `message_id`.
    pub bulk_deletion: bool,
    /// The client receives typing notifications in channels.
    pub channel_typing: bool,
    /// A topic without a name has an empty name. Without this, it is called
    /// "general chat".
    pub empty_topics: bool,
    /// The client receives archived channels.
    pub archived_channels: bool,
    /// The client fills in the address templates of linkifiers. Without this,
    /// it receives no linkifiers.
    pub url_templates: bool,
}

impl Capabilities {
    /// Read the `client_capabilities` parameter.
    pub fn from_value(value: Option<&Value>) -> Self {
        let has = |name: &str| {
            value
                .and_then(|value| value.get(name))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            bulk_deletion: has("bulk_message_deletion"),
            channel_typing: has("stream_typing_notifications"),
            empty_topics: has("empty_topic_name"),
            archived_channels: has("archived_channels"),
            url_templates: has("linkifier_url_template"),
        }
    }
}

impl Queue {
    /// An empty queue.
    pub fn new(id: String, person: i64, capabilities: Capabilities) -> Self {
        Self {
            id,
            person,
            kinds: None,
            markdown: false,
            capabilities,
            waiting: Vec::new(),
            next: 0,
        }
    }

    /// Only receive events of these types. `None` means all.
    pub fn kinds(mut self, kinds: Option<Vec<String>>) -> Self {
        self.kinds = kinds;
        self
    }

    /// Whether messages are sent as HTML instead of Markdown.
    pub fn markdown(mut self, markdown: bool) -> Self {
        self.markdown = markdown;
        self
    }

    /// Whether it receives events of this type.
    pub fn takes(&self, kind: &str) -> bool {
        self.kinds
            .as_ref()
            .is_none_or(|kinds| kinds.iter().any(|wanted| wanted == kind))
    }

    /// Add an event, if the queue receives events of this type.
    pub fn push(&mut self, kind: &str, mut event: Value) {
        if !self.takes(kind) {
            return;
        }
        event["type"] = json!(kind);
        self.append(event);
    }

    /// Add a heartbeat, which every client receives.
    pub fn pulse(&mut self) {
        self.append(json!({"type": "heartbeat"}));
    }

    /// The events after the id `last`. The earlier ones are deleted.
    pub fn after(&mut self, last: i64) -> Vec<Value> {
        self.waiting.retain(|(id, _)| *id > last);
        self.waiting
            .iter()
            .map(|(_, event)| event.clone())
            .collect()
    }

    fn append(&mut self, mut event: Value) {
        event["id"] = json!(self.next);
        self.waiting.push((self.next, event));
        self.next += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_stay_until_they_are_acknowledged() {
        let kinds = Some(vec!["message".to_string()]);
        let mut queue = Queue::new("q".into(), 1, Capabilities::default()).kinds(kinds);
        queue.push("message", json!({}));
        queue.push("presence", json!({}));
        queue.pulse();
        assert_eq!(queue.after(-1).len(), 2);
        assert_eq!(queue.after(-1).len(), 2);
        assert_eq!(queue.after(0)[0]["type"], "heartbeat");
        assert!(queue.after(1).is_empty());
    }
}
