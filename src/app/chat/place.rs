//! Where something is read and written.

use canard_model::message;
use canard_model::people::People;
use canard_model::place;
use serde::{Deserialize, Serialize};

use crate::app::delivery::To;
use crate::app::relocation::{self, Relocation, Topic};

/// A channel as a whole, one of its topics, or the direct messages between
/// some people. The whole is only a conversation where the channel is unrolled.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    Channel(i64),
    Topic(Topic),
    Direct(People),
}

/// What a place is all of, or a topic of. One is open at a time, and what is
/// known of messages is kept by it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Base {
    Channel(i64),
    Direct(People),
}

impl Base {
    /// What a message is in, unless the server did not say.
    pub fn of(message: &message::Message) -> Option<Self> {
        match message.stream_id {
            Some(id) => Some(Self::Channel(id)),
            None => message.conversation().map(Self::Direct),
        }
    }

    /// The channel, if it is one.
    pub fn channel(&self) -> Option<i64> {
        match self {
            Self::Channel(id) => Some(*id),
            Self::Direct(_) => None,
        }
    }

    /// The people, if it is a direct conversation.
    pub fn people(&self) -> Option<&People> {
        match self {
            Self::Channel(_) => None,
            Self::Direct(people) => Some(people),
        }
    }

    /// All of it, or one topic. A direct conversation has none.
    pub fn narrowed(&self, topic: Option<&str>) -> Place {
        match (self, topic) {
            (Self::Channel(id), Some(name)) => Place::topic(*id, name),
            (Self::Channel(id), None) => Place::Channel(*id),
            (Self::Direct(people), _) => Place::Direct(people.clone()),
        }
    }
}

/// Which of the conversations that can be open at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Pane {
    /// The one that fills the window.
    #[default]
    Main,
    /// A thread at the right of its channel.
    Beside,
}

impl Pane {
    /// The name of its list of messages.
    pub fn list(self) -> &'static str {
        match self {
            Self::Main => "messages",
            Self::Beside => "messages beside",
        }
    }

    /// The name of the text that is written in it.
    pub fn text(self) -> &'static str {
        match self {
            Self::Main => "message",
            Self::Beside => "message beside",
        }
    }
}

/// A place, and where in the window it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub place: Place,
    pub pane: Pane,
}

impl From<place::Place> for Place {
    /// The conversation that a message is in.
    fn from(place: place::Place) -> Self {
        match place {
            place::Place::Topic { stream_id, topic } => Self::topic(stream_id, &topic),
            place::Place::Direct(people) => Self::Direct(people),
        }
    }
}

impl From<&To> for Place {
    /// The conversation that a message goes to.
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

    /// One topic of a channel.
    pub fn topic(stream_id: i64, name: &str) -> Self {
        Self::Topic(Topic::new(stream_id, name))
    }

    /// What it is all of, or a topic of.
    pub fn base(&self) -> Base {
        match self {
            Self::Channel(id) | Self::Topic(Topic { stream_id: id, .. }) => Base::Channel(*id),
            Self::Direct(people) => Base::Direct(people.clone()),
        }
    }

    /// The channel it is in, unless it is a direct conversation.
    pub fn stream_id(&self) -> Option<i64> {
        match self {
            Self::Channel(id) | Self::Topic(Topic { stream_id: id, .. }) => Some(*id),
            Self::Direct(_) => None,
        }
    }

    /// The name of the topic, if it is one.
    pub fn name(&self) -> Option<&str> {
        self.as_topic().map(|topic| topic.name.as_str())
    }

    /// The topic that this is, if it is one.
    pub fn as_topic(&self) -> Option<&Topic> {
        match self {
            Self::Topic(topic) => Some(topic),
            Self::Channel(_) | Self::Direct(_) => None,
        }
    }

    /// Follow a topic to where it is now.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        let topic = self.as_topic();
        let moved = topic.and_then(|it| relocation::of_topic(moves, it.stream_id, &it.name));
        if let Some(Relocation { to, .. }) = moved {
            *self = Self::Topic(to.clone());
        }
    }

    /// Where a message goes that is written here. In a channel as a whole it
    /// needs a topic first, so nothing goes there.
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

    /// Whether what is sent there is seen here.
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
