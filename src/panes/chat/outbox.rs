//! Messages that were sent but are not in the conversation yet.

use std::collections::HashSet;

use canard_model::message;
use canard_model::people::People;

use super::composer::Draft;
use super::composer::unsent::Written;
use super::content::Content;
use super::place::Place;
use crate::panes::delivery::{self, Failure, To};
use crate::panes::relocation::{self, Relocation, Topic};

/// The state of a message in the outbox.
#[derive(Debug)]
pub enum Progress {
    Sending,
    /// The server gave it this id. It will also arrive as an event.
    Arrived(i64),
    /// It may not have arrived. The text is the reason to show.
    Failed(String),
}

/// A message in the outbox, with the draft it was sent from.
pub struct Outgoing {
    pub id: u64,
    pub draft: Draft,
    pub request: delivery::Message,
    pub progress: Progress,
    /// The message as it will be in the conversation, but without an id.
    pub message: message::Message,
    /// Its parsed content.
    pub content: Content,
    /// When the last attempt to send it began, in Unix seconds.
    pub since: i64,
}

impl Outgoing {
    /// Whether sending takes so long that the user should be told.
    pub fn is_late(&self, now: i64) -> bool {
        /// Most messages arrive within this many seconds.
        const LIMIT: i64 = 10;

        self.is_sending() && now.saturating_sub(self.since) >= LIMIT
    }

    fn is_sending(&self) -> bool {
        matches!(self.progress, Progress::Sending)
    }

    /// Whether this message of the conversation can be the one that was sent.
    fn matches(&self, message: &message::Message) -> bool {
        let is_possible = self.is_sending() || self.is_failed() && self.request.is_uncertain;
        let is_there = match &self.request.to {
            To::Topic(topic) => {
                let mut topics = self.request.others.iter().chain([topic]);
                topics.any(|it| message.stream_id == Some(it.stream_id) && message.topic == it.name)
            }
            To::Direct(people) => message.conversation().as_ref() == Some(people),
        };
        is_possible
            && is_there
            && message.sender_id == self.message.sender_id
            && message.content.trim_end() == self.request.content.trim_end()
    }

    /// Whether sending failed.
    pub fn is_failed(&self) -> bool {
        matches!(self.progress, Progress::Failed(_))
    }
}

/// All messages in the outbox, the oldest first.
#[derive(Default)]
pub struct Outbox {
    outgoing: Vec<Outgoing>,
    next_id: u64,
    /// The ids of messages known to be sent from here, so that none of them is
    /// matched to another outgoing message with the same text.
    arrived: HashSet<i64>,
    /// Those that arrived as events before the server answered the request.
    /// They were matched by their text only.
    matched: HashSet<i64>,
}

impl Outbox {
    /// Add a message. Returns its id in the outbox.
    pub fn push(
        &mut self,
        draft: Draft,
        request: delivery::Message,
        message: message::Message,
        content: Content,
        now: i64,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.outgoing.push(Outgoing {
            id,
            draft,
            request,
            progress: Progress::Sending,
            message,
            content,
            since: now,
        });
        id
    }

    /// The message with this id in the outbox.
    pub fn get(&self, id: u64) -> Option<&Outgoing> {
        self.outgoing.iter().find(|it| it.id == id)
    }

    /// The ids of messages known to be sent from here.
    pub fn arrived(&self) -> &HashSet<i64> {
        &self.arrived
    }

    /// Whether a message is still waiting for the server's answer.
    pub fn is_busy(&self) -> bool {
        self.outgoing.iter().any(Outgoing::is_sending)
    }

    /// Parse all messages again with `read`.
    pub fn read(&mut self, read: impl Fn(&str) -> Content) {
        for outgoing in &mut self.outgoing {
            outgoing.content = read(&outgoing.request.content);
        }
    }

    /// The messages in the outbox that a place shows.
    pub fn shown_in(&self, place: &Place) -> impl Iterator<Item = &Outgoing> {
        self.outgoing
            .iter()
            .filter(move |outgoing| place.has(&outgoing.request.to))
    }

    /// The topics of all messages in the outbox.
    pub fn topics(&self) -> impl Iterator<Item = Topic> {
        let requests = self.outgoing.iter().map(|it| &it.request);
        requests.filter_map(|it| it.to.topic().cloned())
    }

    /// The topics that have a failed message.
    pub fn failed(&self) -> impl Iterator<Item = &Topic> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.filter_map(|it| it.request.to.topic())
    }

    /// The failed messages, as drafts for the places they were written to.
    pub fn written(&self) -> impl Iterator<Item = Written> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.map(|it| Written {
            place: Place::from(&it.request.to),
            text: it.request.content.clone(),
            reply: None,
            pictures: Vec::new(),
        })
    }

    /// The direct conversations that have a failed message.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        let failed = self.outgoing.iter().filter(|it| it.is_failed());
        failed.filter_map(|it| match &it.request.to {
            To::Direct(people) => Some(people),
            To::Topic(_) => None,
        })
    }

    /// Mark a failed message as sending again. Returns its request.
    pub fn retry(&mut self, id: u64, now: i64) -> Option<delivery::Message> {
        let outgoing = self
            .outgoing
            .iter_mut()
            .find(|it| it.id == id && it.is_failed())?;
        outgoing.progress = Progress::Sending;
        outgoing.since = now;
        outgoing.message.timestamp = outgoing.message.timestamp.max(now);
        Some(outgoing.request.clone())
    }

    /// The failed messages that may have arrived after all.
    pub fn uncertain(&self) -> impl Iterator<Item = (u64, delivery::Message)> {
        self.outgoing
            .iter()
            .filter(|it| matches!(it.progress, Progress::Failed(_)) && it.request.is_uncertain)
            .map(|it| (it.id, it.request.clone()))
    }

    /// Remove a failed message and return it.
    pub fn take(&mut self, id: u64) -> Option<Outgoing> {
        let index = self
            .outgoing
            .iter()
            .position(|it| it.id == id && matches!(it.progress, Progress::Failed(_)))?;
        Some(self.outgoing.remove(index))
    }

    /// Apply the result of an attempt to send. `is_known` tells whether the
    /// conversation has a message already.
    pub fn finish(
        &mut self,
        id: u64,
        result: Result<i64, Box<Failure>>,
        is_known: impl Fn(i64) -> bool,
    ) {
        // The message already arrived as an event and was matched by its text,
        // maybe to another outgoing message. This was the last answer about it,
        // so this entry is done.
        if let Ok(message_id) = &result
            && self.matched.remove(message_id)
        {
            self.outgoing.retain(|it| it.id != id);
            return;
        }
        // Two requests can look for the same message. The first answer counts.
        let is_open = |it: &Outgoing| !matches!(it.progress, Progress::Arrived(_));
        let position = self.outgoing.iter().position(|it| it.id == id);
        let Some(index) = position.filter(|index| is_open(&self.outgoing[*index])) else {
            return;
        };
        match result {
            // Another attempt with the same text was matched to this message
            // first.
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
                outgoing.request.learn(failure.request);
                outgoing.progress = Progress::Failed(reason);
            }
        }
    }

    /// Set the error for a failed message when the server could not say whether
    /// it arrived.
    pub fn suspect(&mut self, id: u64) {
        let outgoing = self.outgoing.iter_mut().find(|it| it.id == id);
        if let Some(outgoing) = outgoing.filter(|it| it.is_failed()) {
            outgoing.progress =
                Progress::Failed("Couldn't check if this was sent. Check your connection.".into());
        }
    }

    /// Remove outgoing messages that these messages of the conversation match.
    /// Events often arrive before the server answers the request. `is_new`
    /// means that they were just sent. Otherwise they can be from any time.
    pub fn receive(&mut self, messages: &[message::Message], is_new: bool) {
        for message in messages {
            self.forget(&[message.id]);
            if self.arrived.contains(&message.id) {
                continue;
            }
            let is_later = |it: &Outgoing| {
                let after = it.request.after;
                after.map_or(is_new, |after| message.id > after)
            };
            let mut own = self.outgoing.iter();
            let position = own.position(|it| it.matches(message) && is_later(it));
            if let Some(index) = position {
                self.outgoing.remove(index);
                self.arrived.insert(message.id);
                self.matched.insert(message.id);
            }
        }
    }

    /// Remove the sent messages with these ids, which were deleted or show in
    /// the conversation.
    pub fn forget(&mut self, ids: &[i64]) {
        self.outgoing
            .retain(|it| !matches!(it.progress, Progress::Arrived(id) if ids.contains(&id)));
    }

    /// Apply moves of topics. If a topic moved out of the user's reach, its
    /// messages keep the old name. Messages for a channel's own chat stay
    /// there.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        for outgoing in &mut self.outgoing {
            let delivery::Message { to, others, .. } = &mut outgoing.request;
            let To::Topic(topic) = to else {
                continue;
            };
            outgoing.draft.relocate(moves);
            let Some(moved) = relocation::of_topic(moves, topic.stream_id, &topic.name) else {
                continue;
            };
            if moved.follows() {
                others.push(moved.from.clone());
                topic.clone_from(&moved.to);
            } else {
                others.push(moved.to.clone());
            }
        }
    }
}
