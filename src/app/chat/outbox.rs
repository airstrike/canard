//! Messages that were sent and are not in the conversation yet.

use std::collections::HashSet;

use canard_model::message;
use canard_model::people::People;

use super::composer::Draft;
use super::composer::unsent::Written;
use super::content::Content;
use super::place::Place;
use crate::app::delivery::{Failure, Letter, To};
use crate::app::relocation::{self, Relocation, Topic};

/// How far a message got.
#[derive(Debug)]
pub enum Progress {
    Sending,
    /// It has this id on the server, and will come back as an event.
    Arrived(i64),
    /// It is not known to have arrived. The words say why.
    Failed(String),
}

/// A message on its way, with the draft that it was sent from.
pub struct Outgoing {
    pub id: u64,
    pub draft: Draft,
    pub letter: Letter,
    pub progress: Progress,
    /// The message as it will be in the conversation, though without an id.
    pub message: message::Message,
    /// The same, ready to be drawn.
    pub content: Content,
    /// When the last attempt to send it began.
    pub since: i64,
}

impl Outgoing {
    /// Whether it is on its way for so long that this has to be said.
    pub fn is_late(&self, now: i64) -> bool {
        /// The seconds in which most messages arrive.
        const PATIENCE: i64 = 10;

        self.is_sending() && now.saturating_sub(self.since) >= PATIENCE
    }

    fn is_sending(&self) -> bool {
        matches!(self.progress, Progress::Sending)
    }

    /// Whether this message of the conversation can be the one that was sent.
    fn can_be(&self, message: &message::Message) -> bool {
        let can_be = self.is_sending() || self.is_failed() && self.letter.is_uncertain;
        let is_there = match &self.letter.to {
            To::Topic(topic) => {
                let mut topics = self.letter.others.iter().chain([topic]);
                topics.any(|it| message.stream_id == Some(it.stream_id) && message.topic == it.name)
            }
            To::Direct(people) => message.conversation().as_ref() == Some(people),
        };
        can_be
            && is_there
            && message.sender_id == self.message.sender_id
            && message.content.trim_end() == self.letter.content.trim_end()
    }

    /// Whether sending it did not work.
    pub fn is_failed(&self) -> bool {
        matches!(self.progress, Progress::Failed(_))
    }
}

/// All messages on their way, the oldest first.
#[derive(Default)]
pub struct Outbox {
    outgoing: Vec<Outgoing>,
    next_id: u64,
    /// The messages known to have come from here, so that none of them is
    /// taken for another with the same words.
    arrived: HashSet<i64>,
    /// Those of them that were heard of before the server answered, so that
    /// only their words say which they are.
    heard: HashSet<i64>,
}

impl Outbox {
    /// Put a message in, and return its id here.
    pub fn push(
        &mut self,
        draft: Draft,
        letter: Letter,
        message: message::Message,
        content: Content,
        now: i64,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.outgoing.push(Outgoing {
            id,
            draft,
            letter,
            progress: Progress::Sending,
            message,
            content,
            since: now,
        });
        id
    }

    /// The message with this id here.
    pub fn get(&self, id: u64) -> Option<&Outgoing> {
        self.outgoing.iter().find(|it| it.id == id)
    }

    /// The messages known to have come from here.
    pub fn arrived(&self) -> &HashSet<i64> {
        &self.arrived
    }

    /// Whether the server has not answered about some message.
    pub fn is_busy(&self) -> bool {
        self.outgoing.iter().any(Outgoing::is_sending)
    }

    /// Read all messages again.
    pub fn read(&mut self, read: impl Fn(&str) -> Content) {
        for outgoing in &mut self.outgoing {
            outgoing.content = read(&outgoing.letter.content);
        }
    }

    /// The messages that belong to a place.
    pub fn shown_in(&self, place: &Place) -> impl Iterator<Item = &Outgoing> {
        self.outgoing
            .iter()
            .filter(move |outgoing| place.has(&outgoing.letter.to))
    }

    /// The topics that messages are on their way to.
    pub fn topics(&self) -> impl Iterator<Item = Topic> {
        let letters = self.outgoing.iter().map(|it| &it.letter);
        letters.filter_map(|it| it.to.topic().cloned())
    }

    /// The topics that a message to did not arrive in.
    pub fn failed(&self) -> impl Iterator<Item = &Topic> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.filter_map(|it| it.letter.to.topic())
    }

    /// The messages that did not arrive, as drafts of where they were to go.
    pub fn written(&self) -> impl Iterator<Item = Written> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.map(|it| Written {
            place: Place::from(&it.letter.to),
            text: it.letter.content.clone(),
            reply: None,
            pictures: Vec::new(),
        })
    }

    /// The direct conversations that a message to did not arrive in.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.filter_map(|it| match &it.letter.to {
            To::Direct(people) => Some(people),
            To::Topic(_) => None,
        })
    }

    /// Send a message that failed once more. Returns its letter.
    pub fn retry(&mut self, id: u64, now: i64) -> Option<Letter> {
        let outgoing = self
            .outgoing
            .iter_mut()
            .find(|it| it.id == id && it.is_failed())?;
        outgoing.progress = Progress::Sending;
        outgoing.since = now;
        outgoing.message.timestamp = outgoing.message.timestamp.max(now);
        Some(outgoing.letter.clone())
    }

    /// The failed messages that may have arrived after all.
    pub fn uncertain(&self) -> impl Iterator<Item = (u64, Letter)> {
        self.outgoing
            .iter()
            .filter(|it| matches!(it.progress, Progress::Failed(_)) && it.letter.is_uncertain)
            .map(|it| (it.id, it.letter.clone()))
    }

    /// Take out a message that failed.
    pub fn take(&mut self, id: u64) -> Option<Outgoing> {
        let index = self
            .outgoing
            .iter()
            .position(|it| it.id == id && matches!(it.progress, Progress::Failed(_)))?;
        Some(self.outgoing.remove(index))
    }

    /// Take in how an attempt went. `is_known` says whether the conversation
    /// has a message already.
    pub fn settle(
        &mut self,
        id: u64,
        result: Result<i64, Box<Failure>>,
        is_known: impl Fn(i64) -> bool,
    ) {
        // An event told of it before, and was taken for the first with these
        // words. It is the last answer about this message.
        if let Ok(message_id) = &result
            && self.heard.remove(message_id)
        {
            self.outgoing.retain(|it| it.id != id);
            return;
        }
        // Two can look for a message at once, and the first answer counts.
        let is_open = |it: &Outgoing| !matches!(it.progress, Progress::Arrived(_));
        let position = self.outgoing.iter().position(|it| it.id == id);
        let Some(index) = position.filter(|index| is_open(&self.outgoing[*index])) else {
            return;
        };
        match result {
            // Another attempt with the same words found this message first.
            Ok(message_id) if !self.arrived.insert(message_id) => {
                self.outgoing[index].progress =
                    Progress::Failed("This may not have been sent.".into());
            }
            Ok(message_id) => {
                if is_known(message_id) {
                    self.outgoing.remove(index);
                } else {
                    self.outgoing[index].progress = Progress::Arrived(message_id);
                }
            }
            Err(failure) => {
                let outgoing = &mut self.outgoing[index];
                let reason = failure.reason();
                outgoing.letter.learn(failure.letter);
                outgoing.progress = Progress::Failed(reason);
            }
        }
    }

    /// Nobody could say whether a message that failed did arrive.
    pub fn doubt(&mut self, id: u64) {
        let outgoing = self.outgoing.iter_mut().find(|it| it.id == id);
        if let Some(outgoing) = outgoing.filter(|it| it.is_failed()) {
            outgoing.progress =
                Progress::Failed("Couldn't check if this was sent. Check your connection.".into());
        }
    }

    /// These messages are in the conversation now. Those that came from here
    /// are often heard of before the server answers. `is_new` says that they
    /// were just sent, and otherwise they can be from any time.
    pub fn receive(&mut self, messages: &[message::Message], is_new: bool) {
        for message in messages {
            self.forget(&[message.id]);
            if self.arrived.contains(&message.id) {
                continue;
            }
            let is_later = |it: &Outgoing| {
                let after = it.letter.after;
                after.map_or(is_new, |after| message.id > after)
            };
            let mut own = self.outgoing.iter();
            let position = own.position(|it| it.can_be(message) && is_later(it));
            if let Some(index) = position {
                self.outgoing.remove(index);
                self.arrived.insert(message.id);
                self.heard.insert(message.id);
            }
        }
    }

    /// These messages were deleted, or are shown by the conversation.
    pub fn forget(&mut self, ids: &[i64]) {
        self.outgoing
            .retain(|it| !matches!(it.progress, Progress::Arrived(id) if ids.contains(&id)));
    }

    /// Follow threads to where they are now. A message for one that went out of
    /// reach stays with its old name, and one for a channel's own chat there.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        for outgoing in &mut self.outgoing {
            let Letter { to, others, .. } = &mut outgoing.letter;
            let To::Topic(topic) = to else {
                continue;
            };
            outgoing.draft.relocate(moves);
            let Some(moved) = relocation::of_topic(moves, topic.stream_id, &topic.name) else {
                continue;
            };
            if moved.brings_along() {
                others.push(moved.from.clone());
                topic.clone_from(&moved.to);
            } else {
                others.push(moved.to.clone());
            }
        }
    }
}
