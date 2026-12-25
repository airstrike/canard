//! The messages that were already unread when the account was added to Canard.
//!
//! Messages in channels are hidden from the unread messages then, except
//! mentions of the user. An account from before this feature is treated as if
//! it was added at the next start. The hidden messages are still unread on the
//! server. They are only marked as read there when the user reads that far in
//! Canard.

use std::collections::{BTreeMap, BTreeSet};

use canard_client::event_queue::unread;
use canard_model::message;
use serde::{Deserialize, Serialize};

use crate::panes::chat::Place;
use crate::panes::relocation::Relocation;

/// The state that is saved for an account. It is a list of messages, not a
/// point in time. So a message shows as unread if it is read and then marked as
/// unread, even if that happens in another client while Canard is closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// When the account was added, in seconds since 1970.
    added: Option<i64>,
    /// Whether the unread messages of the next connection will be hidden.
    is_due: bool,
    hidden: BTreeSet<i64>,
    /// Mentions that may be mentions of everyone. The server is asked about
    /// them.
    unsure: BTreeSet<i64>,
    /// The oldest message in the server's first list, if the list was too long
    /// to be complete. Older messages appear in later lists after others were
    /// read, and are hidden too.
    oldest: Option<i64>,
}

impl Start {
    /// The state for an account that is added at the time `added`.
    pub fn due(added: i64) -> Self {
        Self {
            added: Some(added),
            is_due: true,
            ..Self::default()
        }
    }
}

/// The hidden messages.
#[derive(Default)]
pub struct State {
    start: Start,
    /// The hidden messages that are still unread on the server.
    messages: BTreeMap<i64, unread::Message>,
}

impl State {
    /// Restore the saved state.
    pub fn restore(&mut self, start: Start) {
        self.start = start;
    }

    /// The state to save.
    pub fn start(&self) -> &Start {
        &self.start
    }

    /// Whether a message is hidden.
    pub fn is_hidden(&self, id: i64) -> bool {
        self.messages.contains_key(&id)
    }

    /// Whether the server needs to be asked which mentions are mentions of
    /// everyone.
    pub(super) fn is_unsure(&self) -> bool {
        !self.start.unsure.is_empty()
    }

    /// Remove the messages to hide from the server's list, and return the rest.
    /// If `is_cut`, the list only contains the newest messages.
    pub(super) fn sort(
        &mut self,
        messages: Vec<unread::Message>,
        is_cut: bool,
    ) -> Vec<unread::Message> {
        let start = &mut self.start;
        let is_first = std::mem::take(&mut start.is_due);
        if is_first && is_cut {
            start.oldest = messages.iter().map(|message| message.id).min();
        }
        let is_channel =
            |message: &unread::Message| matches!(message.place, unread::Place::Topic { .. });
        let (hidden, shown): (Vec<_>, Vec<_>) = messages.into_iter().partition(|message| {
            let is_old = is_first || start.oldest.is_some_and(|oldest| message.id < oldest);
            start.hidden.contains(&message.id)
                || (is_old && is_channel(message) && !message.is_mention)
        });
        let unsure = shown.iter().filter(|message| {
            is_channel(message)
                && message.is_mention
                && (is_first || start.unsure.contains(&message.id))
        });
        start.unsure = unsure.map(|message| message.id).collect();
        // Hidden messages that are missing here were read in another client.
        // They are removed, so that they show if they are marked as unread
        // again.
        start.hidden = hidden.iter().map(|message| message.id).collect();
        self.messages = hidden.into_iter().map(|it| (it.id, it)).collect();
        shown
    }

    /// Check the messages in question against the flags from the server.
    /// Returns the ids of those that mention everyone, which are to be hidden.
    pub(super) fn resolve(&mut self, mentions: &[message::Message]) -> Vec<i64> {
        let unsure = std::mem::take(&mut self.start.unsure);
        let wild = mentions.iter().filter(|message| {
            unsure.contains(&message.id) && !message.flags.iter().any(|flag| flag == "mentioned")
        });
        wild.map(|message| message.id).collect()
    }

    /// Hide a message.
    pub(super) fn hide(&mut self, message: unread::Message) {
        self.start.hidden.insert(message.id);
        self.messages.insert(message.id, message);
    }

    /// The hidden messages of a channel or topic, in order.
    pub(super) fn within(&self, place: &Place) -> impl Iterator<Item = i64> {
        let topic = place.name().map(str::to_lowercase);
        let is_here = move |message: &&unread::Message| match &message.place {
            unread::Place::Topic {
                stream_id,
                topic: name,
            } => {
                Some(*stream_id) == place.stream_id()
                    && topic.as_ref().is_none_or(|it| *it == name.to_lowercase())
            }
            unread::Place::Direct(_) => false,
        };
        self.messages
            .values()
            .filter(is_here)
            .map(|message| message.id)
    }

    /// Remove a message that was deleted, read or marked as unread.
    pub(super) fn forget(&mut self, id: i64) {
        self.messages.remove(&id);
        self.start.hidden.remove(&id);
        self.start.unsure.remove(&id);
    }

    /// Remove all hidden messages.
    pub(super) fn clear(&mut self) {
        self.messages.clear();
        self.start.hidden.clear();
        self.start.unsure.clear();
        self.start.oldest = None;
    }

    /// Remove the messages of a channel that the user unsubscribed from.
    pub(super) fn leave(&mut self, stream_id: i64) {
        let removed: Vec<i64> = self.within(&Place::channel(stream_id)).collect();
        for id in removed {
            self.forget(id);
        }
    }

    /// Handle messages that were moved to another topic.
    pub(super) fn relocate(&mut self, relocation: &Relocation) {
        for id in &relocation.ids {
            if let Some(message) = self.messages.get_mut(id) {
                message.place = unread::Place::Topic {
                    stream_id: relocation.to.stream_id,
                    topic: relocation.to.name.clone(),
                };
            }
        }
    }
}
