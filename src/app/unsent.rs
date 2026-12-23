//! What a person wrote and did not send, while the app starts again.

use serde::{Deserialize, Serialize};

use super::App;
use super::chat::composer::unsent::{Changed, Written};
use super::forum;

/// All of it for one account, in the form that it has on disk.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Unsent {
    /// The messages that did not arrive, then the drafts.
    written: Vec<Written>,
    changed: Vec<Changed>,
    posts: Vec<forum::Unsent>,
}

impl Unsent {
    /// Whether nothing is lost without it.
    pub fn is_empty(&self) -> bool {
        self.written.is_empty() && self.changed.is_empty() && self.posts.is_empty()
    }
}

impl App {
    /// Whether something that a person wrote is on its way to the server.
    pub fn is_sending(&self) -> bool {
        self.chat.is_sending() || self.chat.composer.is_sending() || self.forum.is_sending()
    }

    /// What is written and not sent.
    pub fn unsent(&self) -> Unsent {
        Unsent {
            written: self
                .chat
                .failed()
                .chain(self.chat.composer.written())
                .collect(),
            changed: self.chat.composer.changed().collect(),
            posts: self.forum.unsent().collect(),
        }
    }

    /// Go on with what was written before.
    pub fn take_up(&mut self, unsent: Unsent) {
        self.chat.composer.take_up(unsent.written, unsent.changed);
        self.forum.take_up(unsent.posts);
    }
}
