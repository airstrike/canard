//! Something said.

use std::collections::BTreeSet;

use super::Emoji;

/// A message in a channel or between people.
#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub sender: i64,
    pub place: Place,
    pub content: String,
    /// The app that sent it, as the API names it.
    pub client: &'static str,
    pub timestamp: i64,
    /// When the words last changed.
    pub edited: Option<i64>,
    /// Where it was before, the latest first.
    pub moves: Vec<Move>,
    pub reactions: Vec<Reaction>,
    /// The people who have yet to read it.
    pub unread: BTreeSet<i64>,
    /// The people who starred it.
    pub starred: BTreeSet<i64>,
}

/// Where a message is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// In a topic of a channel. The unnamed topic is empty.
    Channel { id: i64, topic: String },
    /// Between these people, the sender included, in order of id.
    Direct(Vec<i64>),
}

/// A message went from one topic to another.
#[derive(Debug, Clone)]
pub struct Move {
    pub timestamp: i64,
    /// The channel and topic that it was in.
    pub from: (i64, String),
    pub to: (i64, String),
}

/// One person's emoji on a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub person: i64,
    pub emoji: Emoji,
}

impl Place {
    /// A conversation between these people, each counted once.
    pub fn direct(people: impl IntoIterator<Item = i64>) -> Self {
        let people: BTreeSet<_> = people.into_iter().collect();
        Self::Direct(people.into_iter().collect())
    }

    /// The channel and topic, for a message that has them.
    pub fn channel(&self) -> Option<(i64, &str)> {
        match self {
            Self::Channel { id, topic } => Some((*id, topic)),
            Self::Direct(_) => None,
        }
    }

    /// Whether this is the topic of that name in that channel. Topics
    /// compare without regard to case.
    pub fn is_topic(&self, channel: i64, name: &str) -> bool {
        self.channel()
            .is_some_and(|(id, topic)| id == channel && topic.to_lowercase() == name.to_lowercase())
    }
}

impl Message {
    /// Whether it calls for everyone's attention.
    pub fn mentions_everyone(&self) -> bool {
        ["all", "everyone", "channel", "topic"]
            .iter()
            .any(|word| self.content.contains(&format!("@**{word}**")))
    }

    /// Whether it calls for the attention of the person with this name.
    pub fn mentions(&self, id: i64, name: &str) -> bool {
        self.content.contains(&format!("@**{name}**"))
            || self.content.contains(&format!("@**{name}|{id}**"))
    }
}

/// Whether something is put on a message or taken off.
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

/// Which messages of a topic move with the one that is given another topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    One,
    Later,
    All,
}

impl Reach {
    /// The one with this `propagate_mode` of the API.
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

/// New words for a message, another topic or channel, or all of these.
#[derive(Debug, Clone, Copy)]
pub struct Edit<'a> {
    pub content: Option<&'a str>,
    pub topic: Option<&'a str>,
    /// Another channel for it.
    pub channel: Option<i64>,
    pub reach: Reach,
}
