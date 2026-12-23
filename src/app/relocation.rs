//! Messages that went to another topic, or all of a topic that was renamed.

use canard_client::event_queue::Event;
use canard_model::message;
use serde::{Deserialize, Serialize};

/// A topic of a channel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Topic {
    pub stream_id: i64,
    /// Empty for the channel's own chat.
    pub name: String,
}

impl Topic {
    /// The topic with this name.
    pub fn new(stream_id: i64, name: impl Into<String>) -> Self {
        Self {
            stream_id,
            name: name.into(),
        }
    }

    /// The topic of a message, unless it is a direct one.
    pub fn of(message: &message::Message) -> Option<Self> {
        let stream_id = message.stream_id?;
        Some(Self::new(stream_id, &message.topic))
    }
}

/// Messages that moved from one topic to another.
#[derive(Debug, Clone)]
pub struct Relocation {
    pub ids: Vec<i64>,
    pub from: Topic,
    pub to: Topic,
    /// Whether nothing is left behind, so that the topic has another name now.
    pub is_whole: bool,
    /// Whether the person is not in the channel where they went.
    pub is_lost: bool,
}

impl Relocation {
    /// What an event says about messages that moved, if any did.
    pub fn from_event(event: &Event) -> Option<Self> {
        let Event::UpdateMessage {
            message_ids,
            topic,
            new_stream_id,
            stream_id: Some(stream_id),
            old_topic: Some(old_topic),
            is_whole_topic,
            ..
        } = event
        else {
            return None;
        };
        let from = Topic::new(*stream_id, old_topic);
        let to = Topic::new(
            new_stream_id.unwrap_or(*stream_id),
            topic.as_ref().unwrap_or(old_topic),
        );
        (from != to).then(|| Self {
            ids: message_ids.clone(),
            from,
            to,
            is_whole: *is_whole_topic,
            is_lost: false,
        })
    }

    /// Whether a message is one of these, and still where they were. A new
    /// topic can have the old name.
    pub fn takes(&self, message: &message::Message) -> bool {
        self.ids.contains(&message.id)
            && message.topic == self.from.name
            && message.stream_id == Some(self.from.stream_id)
    }

    /// Move a message that the server described before this, if it is one of
    /// these.
    pub fn apply(&self, message: &mut message::Message) {
        if self.takes(message) {
            message.topic.clone_from(&self.to.name);
            message.stream_id = Some(self.to.stream_id);
        }
    }

    /// Whether what is open and written goes along: all of a thread moved to
    /// where the person can follow. A channel's own chat, which has no name,
    /// is still there without its messages.
    pub fn brings_along(&self) -> bool {
        self.is_whole && !self.is_lost && !self.from.name.is_empty()
    }

    /// Whether the messages stay in their channel.
    pub fn stays(&self) -> bool {
        self.from.stream_id == self.to.stream_id
    }
}

/// Which of these moved all of a topic. They happened at once, so that one
/// can have the name that another had before.
pub fn of_topic<'a>(moves: &'a [Relocation], stream_id: i64, name: &str) -> Option<&'a Relocation> {
    let is_from = |from: &Topic| from.stream_id == stream_id && from.name == name;
    moves.iter().find(|it| it.is_whole && is_from(&it.from))
}
