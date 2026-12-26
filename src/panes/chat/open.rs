//! The open conversation: a channel or a direct conversation.

use canard_model::people::People;
use canard_model::stream::Stream;
use canard_model::topic::{Name, Topic};
use ui::component::conversation;

use super::place::{Base, Place};
use crate::org::Org;
use crate::panes::sidebar::{self, Listing, Shape};

/// The open channel or direct conversation, with what is needed to draw it.
#[derive(Clone, Copy)]
pub enum Open<'a> {
    Channel(Channel<'a>),
    Direct(Direct<'a>),
}

impl<'a> Open<'a> {
    /// The [`Base`] of what is open.
    pub fn base(&self) -> Base {
        match self {
            Self::Channel(open) => Base::Channel(open.stream.id),
            Self::Direct(open) => Base::Direct(open.people.clone()),
        }
    }

    /// The channel. `None` for a direct conversation.
    pub fn channel(self) -> Option<Channel<'a>> {
        match self {
            Self::Channel(open) => Some(open),
            Self::Direct(_) => None,
        }
    }

    /// Why the user can't write here. `None` if they can.
    pub fn is_read_only(&self) -> Option<&'static str> {
        match self {
            Self::Channel(open) => open.is_read_only(),
            Self::Direct(open) => open.org.refusal(open.people),
        }
    }

    /// Whether the channel is archived, so its messages can't be changed.
    pub fn is_archived(&self) -> bool {
        self.channel().is_some_and(|open| open.stream.is_archived)
    }
}

/// The open direct conversation.
#[derive(Clone, Copy)]
pub struct Direct<'a> {
    pub people: &'a People,
    pub org: &'a Org,
}

impl Direct<'_> {
    /// The recipient for the composer's placeholder, such as "@Ada". It names
    /// the organization if there are `several`.
    pub fn address(&self, several: bool) -> String {
        let title = self.org.title(self.people);
        let title = if self.org.is_alone(self.people) {
            "yourself".to_owned()
        } else if self.people.is_group() {
            title
        } else {
            format!("@{title}")
        };
        match self.org.distinction(self.people, several) {
            Some(distinction) => format!("{title} \u{b7} {distinction}"),
            None => title,
        }
    }
}

/// The open channel.
#[derive(Clone, Copy)]
pub struct Channel<'a> {
    pub stream: &'a Stream,
    pub kind: conversation::Channel,
    pub shape: Shape<'a>,
    /// The loaded topics.
    pub topics: &'a [Topic],
}

impl<'a> Channel<'a> {
    /// The name of the thread or post at `place`. `None` for the channel's own
    /// chat.
    pub fn thread<'b>(&self, place: &'b Place) -> Option<&'b str>
    where
        'a: 'b,
    {
        let name = place.name().filter(|name| self.shape.home() != Some(name));
        name.map(|name| self.title(name))
    }

    /// The title of a topic, with the upper and lower case of the topic list.
    pub fn title<'b>(&self, name: &'b Name) -> &'b str
    where
        'a: 'b,
    {
        sidebar::topic_name(Listing::Known(self.topics).spelled(name))
    }

    /// Why the user can't write here. `None` if they can.
    pub fn is_read_only(&self) -> Option<&'static str> {
        if self.stream.is_archived {
            Some("This channel is archived.")
        } else if self.stream.is_closed {
            Some("You do not have permission to send messages in this channel.")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn the_general_chat_of_a_channel_is_not_a_thread() {
        let stream = fixture::channel(9, "watercooler", "");
        let thread = |home: &str, name: &str| {
            let home = Name::from(home);
            let open = Channel {
                stream: &stream,
                kind: conversation::Channel::Public,
                shape: Shape::Chat {
                    home: &home,
                    has_threads: true,
                },
                topics: &[],
            };
            open.thread(&Place::topic(9, name)).map(str::to_owned)
        };
        assert_eq!(thread("", ""), None);
        assert_eq!(thread("", "boats").as_deref(), Some("boats"));
        // The channel's own chat is its only topic, so it is not a thread.
        assert_eq!(thread("lunch", "lunch"), None);
        assert_eq!(thread("lunch", "boats").as_deref(), Some("boats"));
    }
}
