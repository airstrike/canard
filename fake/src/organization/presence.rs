//! Presence and typing notifications.

use serde_json::json;

use super::person::{Presence, Role};

use super::{Error, Organization, Place, now, topic};

/// Whether someone started or stopped typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Started,
    Stopped,
}

impl Organization {
    /// Tell the others in a conversation that someone started or stopped
    /// typing.
    pub fn typing(&mut self, person: i64, place: &Place, typing: Typing) -> Result<(), Error> {
        let sender = self
            .person(person)
            .map(|person| json!({"user_id": person.id, "email": person.email}))
            .ok_or_else(|| Error::bad("Invalid user ID"))?;
        let audience = self.audience(place);
        self.publish("typing", |organization, queue| {
            if queue.person == person || !audience.contains(&queue.person) {
                return Vec::new();
            }
            let mut event = json!({
                "op": match typing {
                    Typing::Started => "start",
                    Typing::Stopped => "stop",
                },
                "sender": sender,
            });
            match place {
                Place::Channel { id, topic } => {
                    if !queue.capabilities.channel_typing {
                        return Vec::new();
                    }
                    event["message_type"] = json!("stream");
                    event["stream_id"] = json!(id);
                    event["topic"] = json!(topic::shown(topic, queue.capabilities.empty_topics));
                }
                Place::Direct(people) => {
                    event["message_type"] = json!("direct");
                    event["recipients"] = people
                        .iter()
                        .filter_map(|id| organization.person(*id))
                        .map(|person| json!({"user_id": person.id, "email": person.email}))
                        .collect();
                }
            }
            vec![event]
        });
        Ok(())
    }

    /// Set the presence of a person, and tell all clients.
    pub fn arrive(&mut self, person: i64, presence: Presence) {
        let Some(found) = self.people.iter_mut().find(|other| other.id == person) else {
            return;
        };
        if found.role == Role::Bot || found.presence == presence {
            return;
        }
        found.presence = presence;
        let (email, time) = (found.email.clone(), now());
        self.publish("presence", |_, _| {
            vec![json!({
                "user_id": person,
                "email": email,
                "server_timestamp": time,
                "presence": {
                    "website": {
                        "client": "website",
                        "status": if presence == Presence::Active { "active" } else { "idle" },
                        "timestamp": time,
                        "pushable": false,
                    },
                },
            })]
        });
    }
}
