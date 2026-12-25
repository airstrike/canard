//! The unrolled channel, which shows the messages of all topics in one list,
//! and the topic that its composer writes to.

use std::collections::HashMap;

use crate::panes::relocation::{self, Relocation};

/// The state of the open channel while it is unrolled.
#[derive(Debug, Default)]
pub struct State {
    /// The topic for messages without a topic, if the channel allows them.
    pub unnamed: Option<String>,
    /// The topic of the message that is being edited. The composer belongs to
    /// this topic until the edit ends.
    pub edited: Option<String>,
}

/// The topic that new messages go to in each unrolled channel, once the user
/// chose one or began to type.
#[derive(Debug, Default)]
pub struct Targets(HashMap<i64, String>);

impl Targets {
    /// The chosen topic of a channel.
    pub fn get(&self, stream_id: i64) -> Option<&str> {
        self.0.get(&stream_id).map(String::as_str)
    }

    /// Choose this topic for a channel.
    pub fn set(&mut self, stream_id: i64, topic: String) {
        self.0.insert(stream_id, topic);
    }

    /// Forget the chosen topic. New messages then go to the topic of the newest
    /// message.
    pub fn clear(&mut self, stream_id: i64) {
        self.0.remove(&stream_id);
    }

    /// All chosen topics, with the ids of their channels.
    pub fn iter(&self) -> impl Iterator<Item = (i64, &str)> {
        self.0.iter().map(|(id, name)| (*id, name.as_str()))
    }

    /// Apply moves of topics. If a topic moved to another channel, its draft
    /// went there too, so the choice is dropped. If only some of its messages
    /// moved, the choice stays.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        self.0.retain(|stream_id, name| {
            let moved = relocation::of_topic(moves, *stream_id, name);
            let Some(moved) = moved.filter(|it| it.follows()) else {
                return true;
            };
            name.clone_from(&moved.to.name);
            moved.stays()
        });
    }
}
