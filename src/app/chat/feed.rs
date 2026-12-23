//! A channel whose topics are unrolled into one conversation, and the topic that
//! is written to from there.

use std::collections::HashMap;

use crate::app::relocation::{self, Relocation};

/// The open channel, while it is unrolled.
#[derive(Debug, Default)]
pub struct Feed {
    /// The topic for messages without one, where the channel allows them.
    pub unnamed: Option<String>,
    /// The topic of a message that is edited, which has the composer for as
    /// long as that takes.
    pub edited: Option<String>,
}

/// Where the person writes to in each unrolled channel, once they chose that or
/// began to write.
#[derive(Debug, Default)]
pub struct Aims(HashMap<i64, String>);

impl Aims {
    /// The topic that is written to in a channel.
    pub fn get(&self, stream_id: i64) -> Option<&str> {
        self.0.get(&stream_id).map(String::as_str)
    }

    /// Write to this topic of a channel.
    pub fn set(&mut self, stream_id: i64, topic: String) {
        self.0.insert(stream_id, topic);
    }

    /// Go by the messages of a channel again.
    pub fn clear(&mut self, stream_id: i64) {
        self.0.remove(&stream_id);
    }

    /// All of them, with their channels.
    pub fn iter(&self) -> impl Iterator<Item = (i64, &str)> {
        self.0.iter().map(|(id, name)| (*id, name.as_str()))
    }

    /// Follow topics that moved. What is written for one that went to another
    /// channel is there now, and one that lost some messages is still here.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        self.0.retain(|stream_id, name| {
            let moved = relocation::of_topic(moves, *stream_id, name);
            let Some(moved) = moved.filter(|it| it.brings_along()) else {
                return true;
            };
            name.clone_from(&moved.to.name);
            moved.stays()
        });
    }
}
