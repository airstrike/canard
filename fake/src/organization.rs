//! The state of the server, and the changes to it.

pub mod channel;
pub mod direct;
mod emoji;
mod flags;
mod linkifier;
mod lookup;
pub mod markup;
mod membership;
pub mod message;
mod narrow;
pub mod person;
mod posting;
mod presence;
pub mod queue;
mod reacting;
pub mod topic;
mod view;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub use channel::Channel;
pub use emoji::{Emoji, unicode_names};
pub use linkifier::Linkifier;
pub use markup::hash_encode;
pub use membership::Setting;
pub use message::{Change, Edit, Place, Reach, Reaction};
pub use narrow::Narrow;
pub use person::Person;
pub use presence::Typing;
pub use queue::Queue;
pub use view::View;

use crate::Error;
use channel::Topics;
use person::Role;

/// An organization and the event queues of its clients.
#[derive(Debug, Clone)]
pub struct Organization {
    pub name: &'static str,
    pub description: &'static str,
    /// The address of the server, without a slash at the end.
    pub url: String,
    pub topics: Topics,
    pub people: Vec<Person>,
    pub channels: Vec<Channel>,
    pub folders: Vec<channel::Folder>,
    pub messages: BTreeMap<i64, message::Message>,
    /// Uploaded files, by the part of their address after `/user_uploads/`.
    pub files: HashMap<String, Vec<u8>>,
    /// The files that have a temporary address. The number in the address is
    /// the position in this list.
    pub links: Vec<String>,
    /// The visibility policies of topics: the channel, the topic and the number
    /// of the policy. They apply to everyone.
    pub topic_policies: Vec<(i64, String, i64)>,
    /// The ids of the custom emoji that are deactivated.
    pub retired_emoji: Vec<&'static str>,
    /// The first one applies first.
    pub linkifiers: Vec<Linkifier>,
    /// Who may send direct messages.
    pub direct: direct::Policy,
    /// The settings that differ from their default, as the id of the person and
    /// the name of the setting.
    pub switched: BTreeSet<(i64, String)>,
    pub queues: Vec<Queue>,
    pub opened: i64,
}

impl Organization {
    /// Add an event to the queues of all clients. `describe` returns the events
    /// for one queue, which can be none.
    fn publish(&mut self, kind: &str, describe: impl Fn(&Self, &Queue) -> Vec<Value>) {
        let mut queues = std::mem::take(&mut self.queues);
        for queue in &mut queues {
            for event in describe(self, queue) {
                queue.push(kind, event);
            }
        }
        self.queues = queues;
    }
}

/// The current time, in seconds since the Unix epoch.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}
