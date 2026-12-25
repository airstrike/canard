//! Messages that were moved to another topic, and topics that were renamed.

use canard_client::event_queue::Event;
use canard_model::message;
use canard_model::topic::Name;
use serde::{Deserialize, Serialize};

/// A topic of a channel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Topic {
    pub stream_id: i64,
    /// Empty for the channel's own chat.
    pub name: Name,
}

impl Topic {
    /// The topic with this name.
    pub fn new(stream_id: i64, name: impl Into<Name>) -> Self {
        Self {
            stream_id,
            name: name.into(),
        }
    }

    /// The topic of a message. `None` for a direct message.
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
    /// Whether all messages of the topic moved, so that the topic was renamed.
    pub is_whole: bool,
    /// Whether the signed-in user is not subscribed to the new channel.
    pub is_unsubscribed: bool,
}

impl Relocation {
    /// The move that an event describes. `None` if no messages moved. A change of
    /// only upper and lower case counts, see [`Self::is_respelled`].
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
        let is_moved = from != to || !from.name.is_spelled_like(&to.name);
        is_moved.then(|| Self {
            ids: message_ids.clone(),
            from,
            to,
            is_whole: *is_whole_topic,
            is_unsubscribed: false,
        })
    }

    /// Whether a message is one of these and still in the old topic. The topic
    /// is compared too, because a new topic can have the old name.
    pub fn covers(&self, message: &message::Message) -> bool {
        self.ids.contains(&message.id)
            && message.topic == self.from.name
            && message.stream_id == Some(self.from.stream_id)
    }

    /// Move a message to the new topic, if it is one of these and still in the
    /// old one.
    pub fn apply(&self, message: &mut message::Message) {
        if self.covers(message) {
            message.topic.clone_from(&self.to.name);
            message.stream_id = Some(self.to.stream_id);
        }
    }

    /// Whether the open topic and its draft move along: the whole topic moved,
    /// and the user is subscribed to the new channel. The topic with an empty
    /// name, a channel's own chat, still exists without its messages, so it
    /// does not move along.
    pub fn follows(&self) -> bool {
        self.is_whole && !self.is_unsubscribed && !self.from.name.is_empty()
    }

    /// Whether only upper and lower case of the name changed. The messages are
    /// still in the same topic then, which has a new spelling.
    pub fn is_respelled(&self) -> bool {
        self.from == self.to
    }

    /// Whether the messages stay in the same channel.
    pub fn stays(&self) -> bool {
        self.from.stream_id == self.to.stream_id
    }
}

/// The move of the whole topic with this name. The moves happened at once, so
/// one topic can have the name that another had before.
pub fn of_topic<'a>(
    moves: &'a [Relocation],
    stream_id: i64,
    name: &Name,
) -> Option<&'a Relocation> {
    let is_from = |from: &Topic| from.stream_id == stream_id && from.name == *name;
    moves.iter().find(|it| it.is_whole && is_from(&it.from))
}
