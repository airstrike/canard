//! Channels, their folders, and the user groups.

use serde_json::{Value, json};

/// A channel. Everyone is subscribed to it, unless it is private.
#[derive(Debug, Clone)]
pub struct Channel {
    pub id: i64,
    pub name: &'static str,
    pub description: &'static str,
    pub color: &'static str,
    /// The people who can see it. `None` means everyone.
    pub members: Option<Vec<i64>>,
    /// The people who unsubscribed. They can't see it any more either.
    pub left: Vec<i64>,
    pub muted: bool,
    pub pinned: bool,
    /// The setting to notify of every message, for everyone. `None` if nobody
    /// has changed it.
    pub notifies_all: Option<bool>,
    /// The same setting for messages that mention everyone, such as `@all`.
    pub notifies_mentions_of_all: Option<bool>,
    pub topics: Topics,
    /// The folder it is in.
    pub folder: Option<i64>,
    /// Whether it is archived, so nobody can send messages to it.
    pub archived: bool,
    /// Whether only administrators can send messages to it.
    pub restricted: bool,
}

/// A named group of channels.
#[derive(Debug, Clone)]
pub struct Folder {
    pub id: i64,
    pub name: &'static str,
    pub order: i64,
}

impl Folder {
    /// The channel folder object of the API.
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "order": self.order,
            "description": "",
            "rendered_description": "",
            "is_archived": false,
            "date_created": null,
            "creator_id": null,
        })
    }
}

/// The user groups that can be allowed to send messages to a channel, as
/// `realm_user_groups` lists them.
pub const EVERYONE: (i64, &str) = (71, "role:everyone");
pub const ADMINISTRATORS: (i64, &str) = (72, "role:administrators");
pub const NOBODY: (i64, &str) = (73, "role:nobody");

/// The custom user groups, with the ids of their members.
pub const GROUPS: [(i64, &str, &[i64]); 5] = [
    (81, "boat crew", &[8, 9, 10, 15]),
    (82, "firmware", &[8, 10, 13]),
    (83, "proofreaders", &[10, 11, 14]),
    (84, "first aid", &[9, 10, 18]),
    (85, "lunch club", &[10, 12, 13, 20]),
];

/// The setting for topics without a name in a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topics {
    /// The default of the organization.
    Inherit,
    /// Every topic must have a name, so Canard shows the channel as a forum.
    Named,
    /// All messages are in the one topic without a name.
    Unnamed,
}

impl Channel {
    /// Whether this person can see it.
    pub fn is_open_to(&self, person: i64) -> bool {
        let mut members = self.members.iter();
        members.all(|members| members.contains(&person)) && !self.left.contains(&person)
    }

    /// The subscription object of the API.
    pub fn to_value(&self) -> Value {
        json!({
            "stream_id": self.id,
            "name": self.name,
            "description": self.description,
            "rendered_description": format!("<p>{}</p>", self.description),
            "color": self.color,
            "invite_only": self.members.is_some(),
            "is_web_public": false,
            "is_muted": self.muted,
            "in_home_view": !self.muted,
            "pin_to_top": self.pinned,
            "is_archived": self.archived,
            "folder_id": self.folder,
            "can_send_message_group": if self.restricted { ADMINISTRATORS.0 } else { EVERYONE.0 },
            "stream_post_policy": if self.restricted { 2 } else { 1 },
            "history_public_to_subscribers": true,
            "desktop_notifications": self.notifies_all,
            "wildcard_mentions_notify": self.notifies_mentions_of_all,
            "audible_notifications": null,
            "stream_weekly_traffic": 40,
            "topics_policy": match self.topics {
                Topics::Inherit => "inherit",
                Topics::Named => "disable_empty_topic",
                Topics::Unnamed => "empty_topic_only",
            },
        })
    }
}
