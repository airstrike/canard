//! What the user wrote and did not send, kept on disk while the app restarts.

use serde::{Deserialize, Serialize};

use super::Panes;
use super::chat::composer::unsent::{Changed, Written};
use super::forum;

/// The unsent text of one account, as it is saved on disk.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Unsent {
    /// The messages that could not be sent, then the drafts.
    written: Vec<Written>,
    changed: Vec<Changed>,
    posts: Vec<forum::Unsent>,
}

impl Unsent {
    /// Whether there is nothing to save.
    pub fn is_empty(&self) -> bool {
        self.written.is_empty() && self.changed.is_empty() && self.posts.is_empty()
    }
}

impl Panes {
    /// Whether a message, an edit or a post is being sent.
    pub fn is_sending(&self) -> bool {
        self.chat.is_sending() || self.chat.composer.is_sending() || self.forum.is_sending()
    }

    /// The text that is written and not sent.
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

    /// Restore the unsent text from before the restart.
    pub fn take_up(&mut self, unsent: Unsent) {
        self.chat.composer.restore(unsent.written, unsent.changed);
        self.forum.restore(unsent.posts);
    }
}
