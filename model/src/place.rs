//! The conversation that a message is in.

use crate::people::People;

/// A conversation: a topic or a group of people.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A topic of a channel.
    Topic {
        /// The channel.
        stream_id: i64,
        /// The name of the topic, which is empty for "general chat".
        topic: String,
    },
    /// The direct conversation between these people.
    Direct(People),
}
