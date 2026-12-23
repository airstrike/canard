//! A place to talk.

use serde_json::{Value, json};

/// A channel everyone is subscribed to, unless it is private.
#[derive(Debug, Clone)]
pub struct Channel {
    pub id: i64,
    pub name: &'static str,
    pub description: &'static str,
    pub color: &'static str,
    /// Who can see it. `None` is everyone.
    pub members: Option<Vec<i64>>,
    /// Who left it. They can not see it any more either.
    pub left: Vec<i64>,
    pub muted: bool,
    pub pinned: bool,
    /// Whether every message in it is worth a notification, for everyone, if
    /// anyone chose that.
    pub notifies_all: Option<bool>,
    /// The same for messages that mention everyone at once.
    pub notifies_mentions_of_all: Option<bool>,
    pub topics: Topics,
    /// The folder it is in.
    pub folder: Option<i64>,
    /// Nothing can be written in it any more.
    pub archived: bool,
    /// Only administrators can write in it.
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

/// The groups that may write in a channel, as `realm_user_groups` lists them.
pub const EVERYONE: (i64, &str) = (71, "role:everyone");
pub const ADMINISTRATORS: (i64, &str) = (72, "role:administrators");
pub const NOBODY: (i64, &str) = (73, "role:nobody");

/// The groups that people made, with those who are in them.
pub const CREWS: [(i64, &str, &[i64]); 5] = [
    (81, "boat crew", &[8, 9, 10, 15]),
    (82, "firmware", &[8, 10, 13]),
    (83, "proofreaders", &[10, 11, 14]),
    (84, "first aid", &[9, 10, 18]),
    (85, "lunch club", &[10, 12, 13, 20]),
];

/// Which topics a channel takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topics {
    /// Whatever the organization allows.
    Inherit,
    /// A name is required, which makes the channel a forum.
    Named,
    /// Everything goes in the one unnamed topic.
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
