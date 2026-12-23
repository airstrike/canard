//! Everything the server knows, and what can happen to it.

pub mod channel;
pub mod direct;
mod emoji;
mod flags;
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

/// An organization and the events its clients are waiting for.
#[derive(Debug, Clone)]
pub struct Organization {
    pub name: &'static str,
    pub description: &'static str,
    /// The address clients reach it at, without a slash at the end.
    pub url: String,
    pub topics: Topics,
    pub people: Vec<Person>,
    pub channels: Vec<Channel>,
    pub folders: Vec<channel::Folder>,
    pub messages: BTreeMap<i64, message::Message>,
    /// Uploaded files, by the part of their address after `/user_uploads/`.
    pub files: HashMap<String, Vec<u8>>,
    /// The files that were asked for by an address without credentials. The
    /// address names the position in here.
    pub links: Vec<String>,
    /// How much is heard of single topics, for everyone: the channel, the name
    /// and the number of the policy.
    pub topic_policies: Vec<(i64, String, i64)>,
    /// The ids of the own emoji that can no longer be chosen.
    pub retired_emoji: Vec<&'static str>,
    /// Who may write direct messages.
    pub direct: direct::Policy,
    /// The settings that are not as they were at first: whose, and which.
    pub switched: BTreeSet<(i64, String)>,
    pub queues: Vec<Queue>,
    pub opened: i64,
}

impl Organization {
    /// Tell every client whose version of the event `describe` makes.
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

/// Seconds since the epoch.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}
