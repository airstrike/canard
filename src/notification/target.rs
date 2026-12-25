//! What a notification is about, and what a click on it opens.

use std::fmt;

use canard_model::people::People;
use canard_model::place::Place;
use canard_model::topic::Name;
use serde::{Deserialize, Serialize};

use crate::session::Account;

/// A message, a conversation or a whole organization. The system stores it with
/// the notification, so a click still works after a restart.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    server: String,
    email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    topic: Option<Name>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
}

impl Target {
    /// A whole organization.
    pub fn organization(account: &Account) -> Self {
        Self {
            server: account.server_url.clone(),
            email: account.email.clone(),
            message: None,
            channel: None,
            topic: None,
            people: None,
        }
    }

    /// A conversation in an organization.
    pub fn conversation(account: &Account, place: &Place) -> Self {
        let (channel, topic, people) = match place.clone() {
            Place::Topic { stream_id, topic } => (Some(stream_id), Some(topic), None),
            Place::Direct(people) => (None, None, Some(people)),
        };
        Self {
            channel,
            topic,
            people,
            ..Self::organization(account)
        }
    }

    /// A message in the conversation.
    pub fn message(self, id: i64) -> Self {
        Self {
            message: Some(id),
            ..self
        }
    }

    /// Whether it belongs to this account.
    pub fn is_of(&self, account: &Account) -> bool {
        self.server == account.server_url && self.email == account.email
    }

    /// The conversation. `None` if it is about a whole organization.
    pub fn place(&self) -> Option<Place> {
        match (self.channel, &self.people) {
            (Some(stream_id), _) => Some(Place::Topic {
                stream_id,
                topic: self.topic.clone().unwrap_or_default(),
            }),
            (None, people) => people.clone().map(Place::Direct),
        }
    }

    /// Convert to the text that the system stores.
    pub fn key(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Parse the text that the system stored.
    pub fn parse(key: &str) -> Option<Self> {
        serde_json::from_str(key).ok()
    }
}

/// Users and topics must not appear in logs.
impl fmt::Debug for Target {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Target")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn a_target_is_the_same_after_a_restart() {
        let account = fixture::account();
        let topic = Place::Topic {
            stream_id: 3,
            topic: "\"quoted\" \u{1F986}".into(),
        };
        let direct = Place::Direct(People::new([1, 3]));
        for place in [topic, direct] {
            let target = Target::conversation(&account, &place).message(12);
            let read = Target::parse(&target.key()).unwrap();
            assert_eq!(read, target);
            assert_eq!(read.place(), Some(place));
            assert!(read.is_of(&account));
        }
        let whole = Target::organization(&account);
        assert_eq!(Target::parse(&whole.key()).unwrap().place(), None);
        assert_eq!(Target::parse("something else"), None);
    }
}
