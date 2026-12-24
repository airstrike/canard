//! Finding people, channels and messages, and checking who can see them.

use super::*;

impl Organization {
    /// The person with this id.
    pub fn person(&self, id: i64) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    /// Find someone by id, email or first name.
    pub fn person_like(&self, value: &Value) -> Option<i64> {
        let id = value.as_i64().or_else(|| value.as_str()?.parse().ok());
        self.people
            .iter()
            .find(|person| match (id, value.as_str()) {
                (Some(id), _) => person.id == id,
                (None, Some(text)) => {
                    person.email.eq_ignore_ascii_case(text) || person.handle() == text
                }
                (None, None) => false,
            })
            .map(|person| person.id)
    }

    /// Find a channel by id or name.
    pub fn channel_like(&self, value: &Value) -> Option<&Channel> {
        let id = value.as_i64().or_else(|| value.as_str()?.parse().ok());
        self.channels.iter().find(|channel| match id {
            Some(id) => channel.id == id,
            None => value.as_str() == Some(channel.name),
        })
    }

    /// A channel this person can see.
    pub fn open_channel(&self, value: &Value, person: i64) -> Result<&Channel, Error> {
        self.channel_like(value)
            .filter(|channel| channel.is_open_to(person))
            .ok_or_else(|| Error::bad("Invalid channel ID"))
    }

    /// A message this person can see.
    pub fn message(&self, id: i64, person: i64) -> Result<&message::Message, Error> {
        self.messages
            .get(&id)
            .filter(|message| self.is_visible(message, person))
            .ok_or_else(|| Error::bad("Invalid message(s)"))
    }

    /// A message this person can see, to be changed.
    pub(super) fn message_mut(
        &mut self,
        id: i64,
        person: i64,
    ) -> Result<&mut message::Message, Error> {
        self.message(id, person)?;
        self.messages
            .get_mut(&id)
            .ok_or_else(|| Error::bad("Invalid message(s)"))
    }

    /// Whether this person can see a message.
    pub(super) fn is_visible(&self, message: &message::Message, person: i64) -> bool {
        match &message.place {
            Place::Direct(people) => people.contains(&person),
            Place::Channel { id, .. } => self
                .channels
                .iter()
                .any(|channel| channel.id == *id && channel.is_open_to(person)),
        }
    }

    /// The ids of everyone who receives a message at this place.
    pub(super) fn audience(&self, place: &Place) -> Vec<i64> {
        self.people
            .iter()
            .filter(|person| person.is_active())
            .map(|person| person.id)
            .filter(|person| match place {
                Place::Direct(people) => people.contains(person),
                Place::Channel { id, .. } => self
                    .channels
                    .iter()
                    .any(|channel| channel.id == *id && channel.is_open_to(*person)),
            })
            .collect()
    }
}
