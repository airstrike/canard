//! Index the same messages by id (Feed) and by conversation (Recent).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use canard_client::event_queue::Event;
use canard_model::message::Message;

use crate::org::emoji::catalog::Standard;
use crate::panes::chat::{Place, content};
use crate::panes::relocation::Relocation;

#[derive(Default)]
pub(super) struct State {
    pub server: String,
    emoji: Option<Arc<Standard>>,
    pub messages: BTreeMap<i64, Entry>,
    pub recent: Vec<Conversation>,
}

impl State {
    pub fn clear(&mut self) {
        self.messages.clear();
        self.recent.clear();
    }

    pub fn emojify(&mut self, emoji: &Arc<Standard>) {
        if self
            .emoji
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, emoji))
        {
            return;
        }
        self.emoji = Some(emoji.clone());
        for entry in self.messages.values_mut() {
            entry.text = Text::read(&entry.raw, &self.server, emoji);
        }
    }

    /// Return the first channel message on the page, for the next request.
    pub fn extend(&mut self, messages: Vec<Message>, pending: &[Event]) -> Option<i64> {
        // Replay a move only on the incoming page. The live history already
        // saw it, and a newer message can have reused the old topic name.
        let mut live = if pending.is_empty() {
            BTreeMap::new()
        } else {
            std::mem::take(&mut self.messages)
        };
        let mut first = None;
        for message in messages {
            let Some(stream_id) = message.stream_id else {
                continue;
            };
            first.get_or_insert(message.id);
            if !live.contains_key(&message.id) {
                self.insert(stream_id, message);
            }
        }
        for event in pending {
            self.apply(event);
        }
        self.messages.append(&mut live);
        self.index();
        first
    }

    /// Cap unsolicited growth while allowing the user to fetch older pages.
    /// If the oldest message was evicted, resume pagination at its successor.
    pub fn follow(&mut self, event: &Event, loading: bool) -> Option<i64> {
        const LIMIT: usize = 500;
        if !self.apply(event) {
            return None;
        }
        let evicted = !loading && matches!(event, Event::Message(_)) && self.messages.len() > LIMIT;
        if evicted {
            self.messages.pop_first();
        }
        self.index();
        if evicted {
            self.messages.keys().next().copied()
        } else {
            None
        }
    }

    fn insert(&mut self, stream_id: i64, message: Message) -> bool {
        let std::collections::btree_map::Entry::Vacant(slot) = self.messages.entry(message.id)
        else {
            return false;
        };
        let emoji = self.emoji.get_or_insert_with(Arc::default);
        slot.insert(Entry {
            place: Place::topic(stream_id, message.topic.clone()),
            text: Text::read(&message, &self.server, emoji),
            raw: message,
        });
        true
    }

    fn apply(&mut self, event: &Event) -> bool {
        match event {
            Event::Message(message) => message
                .stream_id
                .is_some_and(|id| self.insert(id, message.clone())),
            Event::DeleteMessage { message_ids } => {
                let before = self.messages.len();
                for id in message_ids {
                    self.messages.remove(id);
                }
                before != self.messages.len()
            }
            Event::UpdateMessage {
                message_id,
                content,
                rendered_content,
                topic,
                new_stream_id,
                message_ids,
                ..
            } => {
                let mut changed = false;
                if let Some(entry) = self.messages.get_mut(message_id) {
                    if let Some(html) = rendered_content {
                        entry.raw.rendered_content.clone_from(html);
                    }
                    if let Some(text) = content {
                        entry.raw.content.clone_from(text);
                        let emoji = self.emoji.get_or_insert_with(Arc::default);
                        entry.text = Text::read(&entry.raw, &self.server, emoji);
                        changed = true;
                    }
                }
                if topic.is_some() || new_stream_id.is_some() {
                    let whole = Relocation::from_event(event).filter(|it| it.is_whole);
                    for entry in self.messages.values_mut() {
                        let Place::Topic(current) = &mut entry.place else {
                            continue;
                        };
                        if entry.raw.id != *message_id
                            && !message_ids.contains(&entry.raw.id)
                            && !whole.as_ref().is_some_and(|it| it.from == *current)
                        {
                            continue;
                        }
                        if let Some(topic) = topic {
                            current.name.clone_from(topic);
                        }
                        if let Some(id) = new_stream_id {
                            current.stream_id = *id;
                        }
                        entry.raw.topic.clone_from(&current.name);
                        entry.raw.stream_id = Some(current.stream_id);
                        changed = true;
                    }
                }
                changed
            }
            _ => false,
        }
    }

    fn index(&mut self) {
        self.recent.clear();
        let mut positions = HashMap::new();
        for entry in self.messages.values().rev() {
            let index = positions.entry(&entry.place).or_insert_with(|| {
                self.recent.push(Conversation {
                    last: entry.raw.id,
                    authors: Vec::new(),
                });
                self.recent.len() - 1
            });
            let authors = &mut self.recent[*index].authors;
            if authors.len() < 3 && !authors.contains(&entry.raw.sender_id) {
                authors.push(entry.raw.sender_id);
            }
        }
    }
}

pub(super) struct Entry {
    pub raw: Message,
    pub place: Place,
    pub text: Text,
}

/// Parse both representations once when a message arrives or changes.
pub(super) struct Text {
    pub body: content::Content,
    pub reply: Option<content::Reply>,
    pub summary: String,
    pub words: String,
}

impl Text {
    fn read(raw: &Message, server: &str, emoji: &Standard) -> Self {
        let mut summary = content::summary(&raw.content, server, emoji);
        if let Some((at, _)) = summary.char_indices().nth(220) {
            summary.truncate(at);
            summary.push('…');
        }
        Self {
            body: content::read(raw, server, emoji),
            reply: content::Reply::parse(&raw.content, emoji),
            summary,
            words: raw.content.to_lowercase(),
        }
    }
}

pub(super) struct Conversation {
    pub last: i64,
    pub authors: Vec<i64>,
}
