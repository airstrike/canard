//! Who may send direct messages to whom, and whose typing notifications are
//! sent.

use serde_json::json;

use super::channel::{ADMINISTRATORS, EVERYONE, NOBODY};
use super::person::Role;
use super::{Error, Organization, Place};

/// The user groups that restrict direct messages, by their ids.
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// The group whose members may start a direct conversation.
    pub start: i64,
    /// The group that must have a member in each direct conversation.
    pub with: i64,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            start: EVERYONE.0,
            with: EVERYONE.0,
        }
    }
}

/// The setting that controls typing notifications in a channel or a direct
/// conversation.
fn typing_setting(place: &Place) -> &'static str {
    match place {
        Place::Direct(_) => "send_private_typing_notifications",
        Place::Channel { .. } => "send_stream_typing_notifications",
    }
}

impl Organization {
    /// Whether someone is in one of the system groups.
    pub fn is_in(&self, person: i64, group: i64) -> bool {
        let person = self.person(person);
        person.is_some_and(|person| match group {
            id if id == NOBODY.0 => false,
            id if id == ADMINISTRATORS.0 => matches!(person.role, Role::Owner | Role::Admin),
            _ => true,
        })
    }

    /// Return an error if `sender` may not send a direct message to these
    /// people.
    pub(super) fn check_direct(&self, sender: i64, people: &[i64]) -> Result<(), Error> {
        let others = people.iter().filter(|id| **id != sender);
        let others: Vec<_> = others.filter_map(|id| self.person(*id)).collect();
        if let Some(gone) = others.iter().find(|person| !person.is_active()) {
            return Err(Error::bad(format!(
                "'{}' is no longer using Zulip.",
                gone.email
            )));
        }
        if others.iter().all(|person| person.role == Role::Bot) {
            return Ok(());
        }
        if self.direct.with == NOBODY.0 {
            return Err(Error::bad(
                "Direct messages are disabled in this organization.",
            ));
        }
        if !people.iter().any(|id| self.is_in(*id, self.direct.with)) {
            return Err(Error::bad(
                "This conversation does not include any users who can authorize it.",
            ));
        }
        let place = Place::Direct(people.to_vec());
        let is_new = !self.messages.values().any(|message| message.place == place);
        if is_new && !self.is_in(sender, self.direct.start) {
            return Err(Error::bad(
                "You do not have permission to initiate direct message conversations.",
            ));
        }
        Ok(())
    }

    /// Set who may send direct messages, and tell all clients.
    pub fn set_direct(&mut self, policy: Policy) {
        self.direct = policy;
        self.publish("realm", |_, _| {
            vec![json!({"op": "update_dict", "property": "default", "data": {
                "direct_message_initiator_group": policy.start,
                "direct_message_permission_group": policy.with,
            }})]
        });
    }

    /// Whether a setting of a person is on.
    pub fn setting(&self, person: i64, name: &str) -> bool {
        /// The settings that are off by default, as on a new server.
        const OFF: [&str; 1] = ["enable_stream_desktop_notifications"];

        OFF.contains(&name) == self.switched.contains(&(person, name.to_owned()))
    }

    /// Change a setting of a person, and tell their clients.
    pub fn set(&mut self, person: i64, name: &str, value: bool) {
        if self.setting(person, name) != value {
            let key = (person, name.to_owned());
            if !self.switched.remove(&key) {
                self.switched.insert(key);
            }
        }
        self.publish("user_settings", |_, queue| {
            if queue.person != person {
                return Vec::new();
            }
            vec![json!({"op": "update", "property": name, "value": value})]
        });
    }

    /// Return an error if this person has typing notifications turned off.
    pub fn check_typing(&self, person: i64, place: &Place) -> Result<(), Error> {
        if self.setting(person, typing_setting(place)) {
            Ok(())
        } else {
            Err(Error::bad("User has disabled typing notifications"))
        }
    }

    /// Deactivate an account, and tell all clients.
    pub fn deactivate(&mut self, person: i64) -> Result<(), Error> {
        let found = self.people.iter_mut().find(|other| other.id == person);
        found.ok_or_else(|| Error::bad("No such user"))?.role = Role::Deactivated;
        self.publish("realm_user", |_, _| {
            vec![json!({"op": "update", "person": {"user_id": person, "is_active": false}})]
        });
        Ok(())
    }
}
