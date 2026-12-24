//! Some messages of a conversation around one of them, which may be far from
//! the newest.

use std::collections::{HashMap, HashSet};

use canard_client::api::message::Page;
use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::message;

use super::history;
use super::place::Place;
use crate::app::relocation::Relocation;

/// Which messages of a passage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Those around the one it was opened at.
    Around,
    /// Those before the first.
    Older,
    /// Those after the last.
    Newer,
}

/// How far some of the messages are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// There are more.
    More,
    Loading,
    Failed,
    /// They are all here.
    Done,
}

/// Messages next to each other in a place, the oldest first.
#[derive(Debug, Clone)]
pub struct Passage {
    /// Tells its answers from those for another one.
    pub id: u64,
    pub place: Place,
    /// The message it was opened at.
    target: i64,
    pub messages: Vec<message::Message>,
    around: Load,
    older: Load,
    newer: Load,
    /// Messages that left the place, which an older answer can still have.
    gone: HashSet<i64>,
    /// The new texts of messages, which an older answer does not have.
    edits: HashMap<i64, String>,
}

impl Passage {
    /// The messages of `place` around `target`, none of them known yet.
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

    /// What to ask for to get this part.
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

    /// Whether it goes on to the newest message of the place.
    pub fn is_complete(&self) -> bool {
        self.newer == Load::Done
    }

    /// The message it was opened at, or one near it if that is gone.
    pub fn target(&self) -> i64 {
        self.target
    }

    /// Note that a part is about to load. Returns the message to ask from,
    /// unless there is nothing to ask for.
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

    /// Take in that a part can't be asked for.
    pub fn fail(&mut self, part: Part) {
        *self.load_mut(part) = Load::Failed;
    }

    /// Take in how loading a part went.
    pub fn settle(&mut self, part: Part, page: Result<Page, Error>) {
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
                // The topic can have another name by now.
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

    /// Take in the new text of a message, also of one that is on its way.
    pub fn edit(&mut self, id: i64, text: &str) {
        self.edits.insert(id, text.to_owned());
        for message in self.messages.iter_mut().filter(|it| it.id == id) {
            text.clone_into(&mut message.content);
        }
    }

    /// Drop messages.
    pub fn delete(&mut self, ids: &[i64]) {
        self.gone.extend(ids);
        self.messages.retain(|it| !ids.contains(&it.id));
    }

    /// Follow its topic to a new name, and let go of messages that left it.
    pub fn relocate(&mut self, relocation: &Relocation) {
        let Relocation { ids, from, to, .. } = relocation;
        if self.place == Place::Channel(from.stream_id) {
            // All of its topics are here.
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
        if relocation.is_whole && relocation.stays() {
            self.place = Place::Topic(to.clone());
            for message in &mut self.messages {
                relocation.apply(message);
            }
        } else {
            self.delete(ids);
        }
    }
}

/// Ask for a part of the messages of a place, from one of them.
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
