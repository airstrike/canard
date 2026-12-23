//! Where a message is.

use crate::people::People;

/// The conversation a message is in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A topic of a channel.
    Topic {
        /// The channel.
        stream_id: i64,
        /// The name of the topic, which is empty for the general chat.
        topic: String,
    },
    /// The direct messages between these people.
    Direct(People),
}
