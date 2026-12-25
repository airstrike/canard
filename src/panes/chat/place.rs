//! The conversations that messages are read in and written to.

use canard_model::message;
use canard_model::people::People;
use canard_model::place;
use canard_model::topic::Name;
use serde::{Deserialize, Serialize};

use crate::panes::delivery::To;
use crate::panes::relocation::{self, Relocation, Topic};

/// A channel as a whole, one of its topics, or a direct conversation. A channel
/// as a whole is only a conversation if it is unrolled.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    Channel(i64),
    Topic(Topic),
    Direct(People),
}

/// A channel or a direct conversation, without a topic. One is open at a time,
/// and loaded messages are stored by it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Base {
    Channel(i64),
    Direct(People),
}

impl Base {
    /// The channel or direct conversation of a message. `None` if the server
    /// did not send it.
    pub fn of(message: &message::Message) -> Option<Self> {
        match message.stream_id {
            Some(id) => Some(Self::Channel(id)),
            None => message.conversation().map(Self::Direct),
        }
    }

    /// The id of the channel. `None` for a direct conversation.
    pub fn channel(&self) -> Option<i64> {
        match self {
            Self::Channel(id) => Some(*id),
            Self::Direct(_) => None,
        }
    }

    /// The people of a direct conversation. `None` for a channel.
    pub fn people(&self) -> Option<&People> {
        match self {
            Self::Channel(_) => None,
            Self::Direct(people) => Some(people),
        }
    }

    /// The channel with this topic, or as a whole. A direct conversation has no
    /// topics.
    pub fn narrowed(&self, topic: Option<&Name>) -> Place {
        match (self, topic) {
            (Self::Channel(id), Some(name)) => Place::topic(*id, name),
            (Self::Channel(id), None) => Place::Channel(*id),
            (Self::Direct(people), _) => Place::Direct(people.clone()),
        }
    }
}

/// The panes that can show a conversation at the same time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Pane {
    /// The main pane.
    #[default]
    Main,
    /// A thread to the right of its channel.
    Beside,
}

impl Pane {
    /// The widget id of the pane's message list.
    pub fn list(self) -> &'static str {
        match self {
            Self::Main => "messages",
            Self::Beside => "messages beside",
        }
    }

    /// The widget id of the pane's text editor.
    pub fn text(self) -> &'static str {
        match self {
            Self::Main => "message",
            Self::Beside => "message beside",
        }
    }
}

/// A place, and the pane it is open in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub place: Place,
    pub pane: Pane,
}

impl From<place::Place> for Place {
    /// The conversation that an unread message is in.
    fn from(place: place::Place) -> Self {
        match place {
            place::Place::Topic { stream_id, topic } => Self::topic(stream_id, topic),
            place::Place::Direct(people) => Self::Direct(people),
        }
    }
}

impl From<&To> for Place {
    /// The conversation that a message is sent to.
    fn from(to: &To) -> Self {
        match to {
            To::Topic(topic) => Self::Topic(topic.clone()),
            To::Direct(people) => Self::Direct(people.clone()),
        }
    }
}

impl From<Place> for Spot {
    fn from(place: Place) -> Self {
        Self {
            place,
            pane: Pane::Main,
        }
    }
}

impl Place {
    /// A channel as a whole.
    pub fn channel(stream_id: i64) -> Self {
        Self::Channel(stream_id)
    }

    /// A topic of a channel.
    pub fn topic(stream_id: i64, name: impl Into<Name>) -> Self {
        Self::Topic(Topic::new(stream_id, name))
    }

    /// The channel or direct conversation, without the topic.
    pub fn base(&self) -> Base {
        match self {
            Self::Channel(id) | Self::Topic(Topic { stream_id: id, .. }) => Base::Channel(*id),
            Self::Direct(people) => Base::Direct(people.clone()),
        }
    }

    /// The id of the channel. `None` for a direct conversation.
    pub fn stream_id(&self) -> Option<i64> {
        match self {
            Self::Channel(id) | Self::Topic(Topic { stream_id: id, .. }) => Some(*id),
            Self::Direct(_) => None,
        }
    }

    /// The name of the topic. `None` if this is not a topic.
    pub fn name(&self) -> Option<&Name> {
        self.as_topic().map(|topic| &topic.name)
    }

    /// The topic. `None` if this is not a topic.
    pub fn as_topic(&self) -> Option<&Topic> {
        match self {
            Self::Topic(topic) => Some(topic),
            Self::Channel(_) | Self::Direct(_) => None,
        }
    }

    /// Apply moves of topics.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        let topic = self.as_topic();
        let moved = topic.and_then(|it| relocation::of_topic(moves, it.stream_id, &it.name));
        if let Some(Relocation { to, .. }) = moved {
            *self = Self::Topic(to.clone());
        }
    }

    /// The address for messages written here. `None` for a channel as a whole,
    /// as a message needs a topic.
    pub fn address(&self) -> Option<To> {
        match self {
            Self::Channel(_) => None,
            Self::Topic(topic) => Some(To::Topic(topic.clone())),
            Self::Direct(people) => Some(To::Direct(people.clone())),
        }
    }

    /// Whether a message is in this conversation.
    pub fn shows(&self, message: &message::Message) -> bool {
        match self {
            Self::Channel(id) => message.stream_id == Some(*id),
            Self::Topic(topic) => {
                message.stream_id == Some(topic.stream_id) && message.topic == topic.name
            }
            Self::Direct(people) => message.conversation().as_ref() == Some(people),
        }
    }

    /// Whether a message sent to this address shows here.
    pub fn has(&self, to: &To) -> bool {
        match (self, to) {
            (Self::Channel(id), To::Topic(topic)) => topic.stream_id == *id,
            _ => self.address().as_ref() == Some(to),
        }
    }

    /// Whether another place is this one, or a topic of this channel.
    pub fn holds(&self, other: &Self) -> bool {
        self == other || matches!(self, Self::Channel(id) if other.stream_id() == Some(*id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn a_place_shows_only_what_is_in_it() {
        let direct = |ids: &[i64]| People::new(ids.iter().copied());
        let message = fixture::direct(1, 2, &[1, 2], 0, "Hi");
        let places = [
            (Place::Direct(direct(&[2, 1])), true),
            (Place::Direct(direct(&[1, 2, 3])), false),
            (Place::Direct(direct(&[1])), false),
            (Place::channel(fixture::OPEN), false),
            (Place::topic(fixture::OPEN, ""), false),
        ];
        for (place, shows) in &places {
            assert_eq!(place.shows(&message), *shows, "{place:?}");
        }
        assert_eq!(Base::of(&message), Some(places[0].0.base()));

        let message = fixture::message(1, 2, "Ferries", 0, "Hi");
        assert!(Place::channel(fixture::OPEN).shows(&message));
        assert!(!Place::channel(fixture::FORUM).shows(&message));
        assert!(Place::topic(fixture::OPEN, "Ferries").shows(&message));
        assert!(!Place::topic(fixture::FORUM, "Ferries").shows(&message));
        assert!(!places[0].0.shows(&message));

        let to = To::Direct(direct(&[1, 2]));
        assert!(places[0].0.has(&to));
        assert!(places[1..].iter().all(|(place, _)| !place.has(&to)));
    }
}
