//! Events waiting for one client.

use serde_json::{Value, json};

/// An event queue and what its client asked for.
#[derive(Debug, Clone)]
pub struct Queue {
    pub id: String,
    pub person: i64,
    /// The kinds of event it gets. `None` is every kind.
    pub kinds: Option<Vec<String>>,
    pub markdown: bool,
    pub capabilities: Capabilities,
    waiting: Vec<(i64, Value)>,
    next: i64,
}

/// What a client declared it can handle. Zulip sends older forms of events,
/// or none, to a client that doesn't declare them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Deletions name `message_ids`; otherwise there is one event for each
    /// message, with `message_id`.
    pub bulk_deletion: bool,
    /// Typing in channels is reported at all.
    pub channel_typing: bool,
    /// The unnamed topic is empty; otherwise it is called "general chat".
    pub empty_topics: bool,
    /// Archived channels are listed at all.
    pub archived_channels: bool,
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

    /// Get only events of these kinds, if any are named.
    pub fn kinds(mut self, kinds: Option<Vec<String>>) -> Self {
        self.kinds = kinds;
        self
    }

    /// Whether messages come as HTML in place of Markdown.
    pub fn markdown(mut self, markdown: bool) -> Self {
        self.markdown = markdown;
        self
    }

    /// Whether it gets events of this kind.
    pub fn takes(&self, kind: &str) -> bool {
        self.kinds
            .as_ref()
            .is_none_or(|kinds| kinds.iter().any(|wanted| wanted == kind))
    }

    /// Add an event of this kind, if the queue takes them.
    pub fn push(&mut self, kind: &str, mut event: Value) {
        if !self.takes(kind) {
            return;
        }
        event["type"] = json!(kind);
        self.append(event);
    }

    /// Add a sign of life, which every client gets.
    pub fn beat(&mut self) {
        self.append(json!({"type": "heartbeat"}));
    }

    /// The events after `last`. Those up to it are forgotten.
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
        queue.beat();
        assert_eq!(queue.after(-1).len(), 2);
        assert_eq!(queue.after(-1).len(), 2);
        assert_eq!(queue.after(0)[0]["type"], "heartbeat");
        assert!(queue.after(1).is_empty());
    }
}
