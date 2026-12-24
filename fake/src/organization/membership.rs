//! The roles of people, and their channel settings.

use serde_json::json;

use super::channel::ADMINISTRATORS;
use super::person::Role;
use super::{Error, Organization, topic};

/// A change to one of a person's settings for a channel.
#[derive(Debug, Clone, Copy)]
pub struct Setting<'a> {
    pub channel: i64,
    pub property: &'a str,
    pub value: bool,
}

impl Organization {
    /// Change the role of a person, and tell all clients.
    pub fn promote(&mut self, person: i64, role: Role) -> Result<(), Error> {
        let found = self
            .people
            .iter_mut()
            .find(|other| other.id == person)
            .ok_or_else(|| Error::bad("No such user"))?;
        if matches!(found.role, Role::Bot | Role::Deactivated) {
            return Err(Error::bad("bots and closed accounts keep their role"));
        }
        let runs_it = |role| matches!(role, Role::Owner | Role::Admin);
        let (did, does) = (runs_it(found.role), runs_it(role));
        found.role = role;
        let number = found.to_value()["role"].clone();
        self.publish("realm_user", |_, _| {
            vec![json!({"op": "update", "person": {"user_id": person, "role": number}})]
        });
        if did != does {
            let op = if does {
                "add_members"
            } else {
                "remove_members"
            };
            self.publish("user_group", |_, _| {
                vec![json!({"op": op, "group_id": ADMINISTRATORS.0, "user_ids": [person]})]
            });
        }
        Ok(())
    }

    /// Set the visibility policy of a topic. It applies to everyone.
    pub fn set_topic(
        &mut self,
        person: i64,
        channel: i64,
        topic: &str,
        policy: i64,
    ) -> Result<(), Error> {
        self.open_channel(&json!(channel), person)?;
        if !(0..=3).contains(&policy) {
            return Err(Error::bad("Invalid visibility_policy"));
        }
        let topic = topic::name(topic);
        let same = |(id, name, _): &(i64, String, i64)| {
            *id == channel && name.to_lowercase() == topic.to_lowercase()
        };
        self.topic_policies.retain(|known| !same(known));
        if policy != 0 {
            self.topic_policies.push((channel, topic.clone(), policy));
        }
        self.publish("user_topic", |organization, queue| {
            vec![json!({
                "stream_id": channel,
                "topic_name": topic::shown(&topic, queue.capabilities.empty_topics),
                "last_updated": organization.opened,
                "visibility_policy": policy,
            })]
        });
        Ok(())
    }

    /// Change one of a person's settings for a channel.
    pub fn set_subscription(&mut self, person: i64, setting: Setting<'_>) -> Result<(), Error> {
        let Setting {
            channel: id,
            property,
            value,
        } = setting;
        self.open_channel(&json!(id), person)?;
        let channel = self
            .channels
            .iter_mut()
            .find(|channel| channel.id == id)
            .ok_or_else(|| Error::bad("Invalid channel ID"))?;
        match property {
            "is_muted" => channel.muted = value,
            "pin_to_top" => channel.pinned = value,
            "desktop_notifications" => channel.notifies_all = Some(value),
            "wildcard_mentions_notify" => channel.notifies_mentions_of_all = Some(value),
            _ => {
                return Err(Error::bad(format!(
                    "Unknown subscription property: {property}"
                )));
            }
        }
        self.publish("subscription", |_, queue| {
            if queue.person != person {
                return Vec::new();
            }
            vec![json!({
                "op": "update",
                "stream_id": id,
                "property": property,
                "value": value,
            })]
        });
        Ok(())
    }

    /// Rename a channel.
    pub fn rename_channel(&mut self, person: i64, id: i64, name: String) -> Result<(), Error> {
        self.open_channel(&json!(id), person)?;
        if self.channels.iter().any(|channel| channel.name == name) {
            return Err(Error::bad(format!(
                "Channel name '{name}' is already taken."
            )));
        }
        for channel in self.channels.iter_mut().filter(|it| it.id == id) {
            // Leaks the name. Renames are rare, and the process doesn't run for
            // long.
            channel.name = name.clone().leak();
        }
        self.publish("stream", |organization, queue| {
            if organization.open_channel(&json!(id), queue.person).is_err() {
                return Vec::new();
            }
            vec![json!({
                "op": "update",
                "stream_id": id,
                "property": "name",
                "value": name,
            })]
        });
        Ok(())
    }

    /// Unsubscribe someone from channels, by their names. Returns the channels
    /// they were subscribed to.
    pub fn leave(&mut self, person: i64, names: &[String]) -> Result<Vec<String>, Error> {
        let mut left = Vec::new();
        for name in names {
            let channel = self
                .channels
                .iter_mut()
                .find(|channel| channel.name == name && channel.is_open_to(person))
                .ok_or_else(|| Error::bad(format!("Channel(s) ({name}) do not exist")))?;
            channel.left.push(person);
            left.push(json!({"stream_id": channel.id, "name": channel.name}));
        }
        self.publish("subscription", |_, queue| {
            if queue.person != person {
                return Vec::new();
            }
            vec![json!({"op": "remove", "subscriptions": left})]
        });
        Ok(names.to_vec())
    }
}
