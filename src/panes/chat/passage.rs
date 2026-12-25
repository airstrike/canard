//! Loaded messages around one that was jumped to, which can be far from the
//! newest messages.

use std::collections::{HashMap, HashSet};

use canard_client::api::message::Page;
use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::message;

use super::history;
use super::place::Place;
use crate::panes::relocation::Relocation;

/// A part of a passage to load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The messages around the target.
    Around,
    /// The messages before the first loaded one.
    Older,
    /// The messages after the last loaded one.
    Newer,
}

/// Whether a part of the messages is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// There are more to load.
    More,
    Loading,
    Failed,
    /// All are loaded.
    Done,
}

/// Messages of a place without a gap between them, the oldest first.
#[derive(Debug, Clone)]
pub struct Passage {
    /// Tells the server's answers for this passage from those for another one.
    pub id: u64,
    pub place: Place,
    /// The message that was jumped to.
    target: i64,
    pub messages: Vec<message::Message>,
    around: Load,
    older: Load,
    newer: Load,
    /// Messages that were deleted or moved away. An answer from before that can
    /// still contain them.
    gone: HashSet<i64>,
    /// The new texts of edited messages. An answer from before the edit does
    /// not have them.
    edits: HashMap<i64, String>,
}

impl Passage {
    /// A passage of `place` around `target`, with nothing loaded.
    pub fn new(id: u64, place: Place, target: i64) -> Self {
        Self {
            id,
            place,
            target,
            messages: Vec::new(),
            around: Load::More,
            older: Load::More,
            newer: Load::More,
            gone: HashSet::new(),
            edits: HashMap::new(),
        }
    }

    /// Whether this part is loaded.
    pub fn load(&self, part: Part) -> Load {
        match part {
            Part::Around => self.around,
            Part::Older => self.older,
            Part::Newer => self.newer,
        }
    }

    fn load_mut(&mut self, part: Part) -> &mut Load {
        match part {
            Part::Around => &mut self.around,
            Part::Older => &mut self.older,
            Part::Newer => &mut self.newer,
        }
    }

    /// Whether the passage reaches the newest message of the place.
    pub fn is_complete(&self) -> bool {
        self.newer == Load::Done
    }

    /// The message that was jumped to, or one near it if that was deleted.
    pub fn target(&self) -> i64 {
        self.target
    }

    /// Mark a part as loading. Returns the message id to load from. `None` if
    /// there is nothing to load or it is loading already.
    pub fn begin(&mut self, part: Part) -> Option<i64> {
        let anchor = match part {
            Part::Around => self.target,
            Part::Older => self.messages.first()?.id,
            Part::Newer => self.messages.last()?.id,
        };
        let load = self.load_mut(part);
        let should = matches!(load, Load::More | Load::Failed);
        should.then(|| {
            *load = Load::Loading;
            anchor
        })
    }

    /// Mark a part as failed.
    pub fn fail(&mut self, part: Part) {
        *self.load_mut(part) = Load::Failed;
    }

    /// Apply the server's answer for a part.
    pub fn finish(&mut self, part: Part, page: Result<Page, Error>) {
        let page = match page {
            Ok(page) => page,
            Err(err) => {
                tracing::error!("Failed to load messages around another: {err}");
                *self.load_mut(part) = Load::Failed;
                return;
            }
        };
        let end = |is_there| if is_there { Load::Done } else { Load::More };
        if part != Part::Newer {
            self.older = end(page.has_oldest);
        }
        if part != Part::Older {
            self.newer = end(page.has_newest);
        }
        self.around = Load::Done;
        for mut message in page.messages {
            let is_known = self.messages.iter().any(|it| it.id == message.id);
            if !is_known && !self.gone.contains(&message.id) {
                // The topic can have been renamed since the request.
                if let Some(topic) = self.place.as_topic() {
                    message.topic.clone_from(&topic.name);
                }
                if !self.place.shows(&message) {
                    continue;
                }
                if let Some(text) = self.edits.get(&message.id) {
                    message.content.clone_from(text);
                }
                self.messages.push(message);
            }
        }
        self.messages.sort_by_key(|it| it.id);
        if part == Part::Around {
            let mut messages = self.messages.iter();
            let found = messages.find(|it| it.id >= self.target);
            if let Some(near) = found.or(self.messages.last()) {
                self.target = near.id;
            }
        }
    }

    /// Apply the edited text of a message, also if the message is still
    /// loading.
    pub fn edit(&mut self, id: i64, text: &str) {
        self.edits.insert(id, text.to_owned());
        for message in self.messages.iter_mut().filter(|it| it.id == id) {
            text.clone_into(&mut message.content);
        }
    }

    /// Remove messages.
    pub fn delete(&mut self, ids: &[i64]) {
        self.gone.extend(ids);
        self.messages.retain(|it| !ids.contains(&it.id));
    }

    /// Apply a rename of the topic, and remove messages that moved away.
    pub fn relocate(&mut self, relocation: &Relocation) {
        let Relocation { ids, from, to, .. } = relocation;
        if self.place == Place::Channel(from.stream_id) {
            // This passage has messages of all topics of the channel.
            if relocation.stays() {
                for message in &mut self.messages {
                    relocation.apply(message);
                }
            } else {
                self.delete(ids);
            }
            return;
        }
        if self.place.as_topic() != Some(from) {
            return;
        }
        if relocation.is_respelled() || (relocation.is_whole && relocation.stays()) {
            self.place = Place::Topic(to.clone());
            for message in &mut self.messages {
                relocation.apply(message);
            }
        } else {
            self.delete(ids);
        }
    }
}

/// Load a part of a passage from the server, starting at the message `from`.
pub async fn load(client: Client, place: Place, part: Part, from: i64) -> Result<Page, Error> {
    const COUNT: u32 = 50;

    let (before, after) = match part {
        Part::Around => (COUNT / 2, COUNT / 2),
        Part::Older => (COUNT, 0),
        Part::Newer => (0, COUNT),
    };
    let narrow = history::narrow(&client, &place);
    let range = api::message::Range {
        narrow: &narrow,
        anchor: api::message::Anchor::Message(from),
        before,
        after,
    };
    api::message::get(&client, range).await
}
