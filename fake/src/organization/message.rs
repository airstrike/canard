//! A message, and the changes to it.

use std::collections::BTreeSet;

use super::Emoji;

/// A message in a channel or a direct conversation.
#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub sender: i64,
    pub place: Place,
    pub content: String,
    /// The name of the app that sent it, as in the `client` field of the API.
    pub client: &'static str,
    pub timestamp: i64,
    /// When the text was last edited.
    pub edited: Option<i64>,
    /// The moves to other topics or channels, latest first.
    pub moves: Vec<Move>,
    pub reactions: Vec<Reaction>,
    /// The people who have not read it.
    pub unread: BTreeSet<i64>,
    /// The people who starred it.
    pub starred: BTreeSet<i64>,
}

/// The conversation that a message is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A topic of a channel. The name is empty for messages without a topic.
    Channel { id: i64, topic: String },
    /// A direct conversation of these people, the sender included, sorted by
    /// id.
    Direct(Vec<i64>),
}

/// A move of a message to another topic or channel.
#[derive(Debug, Clone)]
pub struct Move {
    pub timestamp: i64,
    /// The previous channel and topic.
    pub from: (i64, String),
    pub to: (i64, String),
}

/// A reaction of one person to a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub person: i64,
    pub emoji: Emoji,
}

impl Place {
    /// A direct conversation of these people, without duplicates.
    pub fn direct(people: impl IntoIterator<Item = i64>) -> Self {
        let people: BTreeSet<_> = people.into_iter().collect();
        Self::Direct(people.into_iter().collect())
    }

    /// The channel and the topic, or `None` for a direct message.
    pub fn channel(&self) -> Option<(i64, &str)> {
        match self {
            Self::Channel { id, topic } => Some((*id, topic)),
            Self::Direct(_) => None,
        }
    }

    /// Whether this is the topic of that name in that channel. Topic names are
    /// not case-sensitive.
    pub fn is_topic(&self, channel: i64, name: &str) -> bool {
        self.channel()
            .is_some_and(|(id, topic)| id == channel && topic.to_lowercase() == name.to_lowercase())
    }
}

impl Message {
    /// Whether it mentions everyone, such as with `@all`.
    pub fn mentions_everyone(&self) -> bool {
        ["all", "everyone", "channel", "topic"]
            .iter()
            .any(|word| self.content.contains(&format!("@**{word}**")))
    }

    /// Whether it mentions the person with this id and name.
    pub fn mentions(&self, id: i64, name: &str) -> bool {
        self.content.contains(&format!("@**{name}**"))
            || self.content.contains(&format!("@**{name}|{id}**"))
    }
}

/// Whether a reaction or a flag is added or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Add,
    Remove,
}

impl Change {
    /// The `op` of the API.
    pub fn op(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
        }
    }
}

/// Which messages of a topic move together with an edited one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    One,
    Later,
    All,
}

impl Reach {
    /// The variant for a `propagate_mode` of the API.
    pub fn find(mode: &str) -> Option<Self> {
        [Self::One, Self::Later, Self::All]
            .into_iter()
            .find(|reach| reach.mode() == mode)
    }

    /// The `propagate_mode` of the API.
    pub fn mode(self) -> &'static str {
        match self {
            Self::One => "change_one",
            Self::Later => "change_later",
            Self::All => "change_all",
        }
    }
}

/// A change to a message: another text, topic or channel, or several of these.
#[derive(Debug, Clone, Copy)]
pub struct Edit<'a> {
    pub content: Option<&'a str>,
    pub topic: Option<&'a str>,
    /// The channel to move it to.
    pub channel: Option<i64>,
    pub reach: Reach,
}
