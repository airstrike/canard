//! What was unread already when the account was added to Canard.
//!
//! An organization starts with everything in its channels read, except what
//! mentions the person. One that was there before this was written down counts
//! as added at the next start. The server hears of the rest only once they read that
//! far, like of any other message.

use std::collections::{BTreeMap, BTreeSet};

use canard_client::event_queue::unread;
use canard_model::message;
use serde::{Deserialize, Serialize};

use crate::app::chat::Place;
use crate::app::relocation::Relocation;

/// What is known since the account was added. It is a list of messages, so that
/// one that is read and then marked as unread shows, even if that happens
/// elsewhere while Canard is closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// When the account was added, in seconds since 1970.
    added: Option<i64>,
    /// Whether what is unread at the next connection is to be hidden.
    is_due: bool,
    hidden: BTreeSet<i64>,
    /// The mentions that may be of everyone, which the server is asked about.
    unsure: BTreeSet<i64>,
    /// The oldest message that the server named, if it left out older ones. It
    /// names those once others are read.
    oldest: Option<i64>,
}

impl Start {
    /// The start of an account that is added at this time.
    pub fn due(added: i64) -> Self {
        Self {
            added: Some(added),
            is_due: true,
            ..Self::default()
        }
    }
}

/// What is hidden.
#[derive(Default)]
pub struct State {
    start: Start,
    /// The hidden messages, for as long as the server has them as unread.
    held: BTreeMap<i64, unread::Message>,
}

impl State {
    /// Go on with what was known at the last start.
    pub fn restore(&mut self, start: Start) {
        self.start = start;
    }

    /// What to keep for the next start.
    pub fn start(&self) -> &Start {
        &self.start
    }

    /// Whether a message is hidden.
    pub fn is_hidden(&self, id: i64) -> bool {
        self.held.contains_key(&id)
    }

    /// Whether the server is to be asked which mentions are of everyone.
    pub(super) fn is_unsure(&self) -> bool {
        !self.start.unsure.is_empty()
    }

    /// Hide what is to be hidden of all that is unread, and return the rest.
    /// The server named only the newest messages if it `is_cut`.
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
        // The others were read elsewhere, and can be marked as unread again.
        start.hidden = hidden.iter().map(|message| message.id).collect();
        self.held = hidden.into_iter().map(|it| (it.id, it)).collect();
        shown
    }

    /// Take in the unread mentions with their flags. Returns those that are of
    /// everyone, which are to be hidden.
    pub(super) fn settle(&mut self, mentions: &[message::Message]) -> Vec<i64> {
        let unsure = std::mem::take(&mut self.start.unsure);
        let wild = mentions.iter().filter(|message| {
            unsure.contains(&message.id) && !message.flags.iter().any(|flag| flag == "mentioned")
        });
        wild.map(|message| message.id).collect()
    }

    /// Hide a message.
    pub(super) fn hide(&mut self, message: unread::Message) {
        self.start.hidden.insert(message.id);
        self.held.insert(message.id, message);
    }

    /// The hidden messages of a place, in order.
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
        self.held.values().filter(is_here).map(|message| message.id)
    }

    /// Drop a message that was read or marked as unread, or is gone.
    pub(super) fn forget(&mut self, id: i64) {
        self.held.remove(&id);
        self.start.hidden.remove(&id);
        self.start.unsure.remove(&id);
    }

    /// Drop all of them.
    pub(super) fn clear(&mut self) {
        self.held.clear();
        self.start.hidden.clear();
        self.start.unsure.clear();
        self.start.oldest = None;
    }

    /// Drop everything in a channel that the person left.
    pub(super) fn leave(&mut self, stream_id: i64) {
        let gone: Vec<i64> = self.within(&Place::channel(stream_id)).collect();
        for id in gone {
            self.forget(id);
        }
    }

    /// Follow messages to another topic.
    pub(super) fn relocate(&mut self, relocation: &Relocation) {
        for id in &relocation.ids {
            if let Some(message) = self.held.get_mut(id) {
                message.place = unread::Place::Topic {
                    stream_id: relocation.to.stream_id,
                    topic: relocation.to.name.clone(),
                };
            }
        }
    }
}
