//! The messages that are known, and which of them were asked for.

mod reach;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::slice;
use std::sync::Arc;

use canard_client::api::message::Page;
use canard_client::error::Error;
use canard_client::event_queue::reaction;
use canard_client::link::Goal;
use canard_client::{Client, api};
use canard_model::message;
use canard_model::reaction::Reaction;

use self::reach::Verdict;
use super::content::{self, Content};
use super::passage::{self, Part, Passage};
use super::place::{Base, Place};
use super::reactions;
use crate::app::delivery::{Letter, To};
use crate::app::relocation::{Relocation, Topic};
use crate::org::emoji::catalog::Standard;

pub use self::reach::Reach;

/// How loading the messages of a place goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Loading,
    /// They are here, and with `has_oldest` also the first one ever.
    Ready {
        has_oldest: bool,
    },
    Failed,
}

/// The known messages, with how loading them went.
pub struct History {
    /// The address of the server, which tells its own pictures from others.
    server: String,
    /// The names that emoji are typed with.
    emoji: Arc<Standard>,
    /// The messages of each channel and each direct conversation, the oldest
    /// first.
    messages: HashMap<Base, Vec<message::Message>>,
    /// The parsed content of each message.
    contents: HashMap<i64, Content>,
    loads: HashMap<Place, Load>,
    /// How far back the places go that were loaded.
    reaches: HashMap<Place, Reach>,
    /// The places that messages of another topic came to, so that not all of
    /// their own may be here.
    stale: HashSet<Place>,
    /// The places that the server was asked for and did not answer about yet,
    /// each with what moved since then.
    asked: Vec<Asked>,
    /// The messages that someone went to, apart from the others as long as it
    /// is not known what is between them.
    pub passage: Option<Passage>,
    /// The one that takes its place once it is here. The conversation stays as
    /// it is up to then.
    pub sought: Option<Passage>,
}

/// A request for the messages of a place.
struct Asked {
    /// The place as it was called then.
    place: Place,
    moves: Vec<Relocation>,
}

impl Asked {
    /// The place as it is called now.
    fn current(&self) -> Place {
        let mut place = self.place.clone();
        for relocation in &self.moves {
            if relocation.stays() {
                place.relocate(slice::from_ref(relocation));
            }
        }
        place
    }
}

impl History {
    /// No messages of this server yet.
    pub fn new(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            emoji: Arc::default(),
            messages: HashMap::new(),
            contents: HashMap::new(),
            loads: HashMap::new(),
            reaches: HashMap::new(),
            stale: HashSet::new(),
            asked: Vec::new(),
            passage: None,
            sought: None,
        }
    }

    /// Read emoji by these names from now on, and in what is known already.
    pub fn spell(&mut self, emoji: &Arc<Standard>) {
        if Arc::ptr_eq(&self.emoji, emoji) {
            return;
        }
        self.emoji = Arc::clone(emoji);
        let passage = self.passage.iter().flat_map(|it| &it.messages);
        let known = self.messages.values().flatten().chain(passage);
        for message in known.filter(|it| it.content.contains(':')) {
            let content = content::read(message, &self.server, emoji);
            self.contents.insert(message.id, content);
        }
    }

    /// The address of the server that the messages are from.
    pub fn server(&self) -> &str {
        &self.server
    }

    /// The known messages of a channel or a direct conversation.
    pub fn messages(&self, base: &Base) -> &[message::Message] {
        self.messages.get(base).map_or(&[], Vec::as_slice)
    }

    /// The parsed content of a message.
    pub fn content(&self, id: i64) -> Option<&Content> {
        self.contents.get(&id)
    }

    /// How loading a place goes, or `None` if nobody asked.
    pub fn load(&self, place: &Place) -> Option<Load> {
        self.loads.get(place).copied()
    }

    /// The message with this id, in any channel.
    pub fn message(&self, id: i64) -> Option<&message::Message> {
        let passage = self.passage.iter().flat_map(|it| &it.messages);
        let mut known = self.messages.values().flatten().chain(passage);
        known.find(|it| it.id == id)
    }

    /// The message that another one answers, if it is known. Canard did not
    /// always write where it is. Then it is the last one with the same words.
    pub fn answered(&self, answer: &message::Message) -> Option<&message::Message> {
        let quote = content::Quote::parse(&answer.content)?;
        if let Some(link) = quote.link {
            return self.message(Goal::parse(&self.server, link)?.message()?);
        }
        let known = self.messages(&Base::of(answer)?).iter().rev();
        // One that is on its way has no number yet.
        let mut earlier = known.filter(|it| answer.id == 0 || it.id < answer.id);
        earlier.find(|it| quote.is_of(it))
    }

    /// Read what a message says.
    pub fn read(&self, content: &str) -> Content {
        content::parse(content, &self.server, &self.emoji)
    }

    /// The message that a letter of this `sender` becomes when it arrives. It
    /// is the last of its conversation, whatever the clock says here.
    pub fn draft(&self, letter: &Letter, sender: i64, now: i64) -> message::Message {
        let place = match &letter.to {
            To::Topic(topic) => Place::Topic(topic.clone()),
            To::Direct(people) => Place::Direct(people.clone()),
        };
        let known = self.messages(&place.base()).iter();
        let last = known.filter(|it| place.shows(it)).map(|it| it.timestamp);
        message::Message {
            id: 0,
            sender_id: sender,
            stream_id: place.stream_id(),
            people: match &letter.to {
                To::Topic(_) => Vec::new(),
                To::Direct(people) => people.ids().to_vec(),
            },
            topic: place.name().unwrap_or_default().to_owned(),
            content: letter.content.clone(),
            rendered_content: String::new(),
            timestamp: last.max().map_or(now, |last| last.max(now)),
            sender_full_name: String::new(),
            sender_email: String::new(),
            client: String::new(),
            avatar_url: None,
            reactions: Vec::new(),
            flags: Vec::new(),
        }
    }

    /// The ids of the known messages of a topic, the oldest first.
    pub fn known_in(&self, topic: &Topic) -> Vec<i64> {
        let place = Place::Topic(topic.clone());
        let passage = self.passage.iter().flat_map(|it| &it.messages);
        let known = self.messages(&place.base()).iter().chain(passage);
        let here = known.filter(|it| place.shows(it));
        let ids: BTreeSet<i64> = here.map(|it| it.id).collect();
        ids.into_iter().collect()
    }

    /// The newest known message.
    pub fn newest(&self) -> Option<i64> {
        self.messages.values().flatten().map(|it| it.id).max()
    }

    /// Note that a place is about to load. Returns whether it should: it is
    /// not loading, and not all here either.
    pub fn begin(&mut self, place: &Place) -> bool {
        let is_stale = self.stale.remove(place);
        let should = is_stale || matches!(self.load(place), None | Some(Load::Failed));
        if should {
            self.loads.insert(place.clone(), Load::Loading);
            self.asked.push(Asked {
                place: place.clone(),
                moves: Vec::new(),
            });
        }
        should
    }

    /// Ask for everything again when it is next opened, since changes were
    /// missed.
    pub fn expire(&mut self) {
        self.loads.clear();
        // What a whole channel shows stays in sight for that long.
        self.reaches
            .retain(|place, _| matches!(place, Place::Channel(_)));
        self.stale.clear();
    }

    /// Take in how loading a place went. The answer can be older than what
    /// moved since the server was asked.
    pub fn settle(&mut self, mut place: Place, page: Result<Page, Error>) {
        let position = self.asked.iter().position(|asked| asked.place == place);
        let mut moves = Vec::new();
        let mut is_renamed = false;
        if let Some(index) = position {
            let asked = self.asked.remove(index);
            let current = asked.current();
            is_renamed = current != place;
            place = current;
            moves = asked.moves;
        }
        // Its new name was asked for since then, and that answer has it all.
        let is_followed = is_renamed && self.asked.iter().any(|it| it.current() == place);
        let load = match page {
            Ok(mut page) => {
                let has_oldest = page.has_oldest;
                for message in &mut page.messages {
                    for relocation in &moves {
                        relocation.apply(message);
                    }
                }
                let (here, elsewhere): (Vec<_>, Vec<_>) =
                    page.messages.into_iter().partition(|it| place.shows(it));
                if let Some(first) = here.iter().map(|it| it.id).min()
                    && !is_followed
                {
                    let reach = Reach::new(first, has_oldest);
                    self.reaches.insert(place.clone(), reach);
                }
                if is_renamed {
                    // It says nothing about others that had that name before.
                    self.put(here);
                } else {
                    self.merge(&place, here);
                }
                self.put(elsewhere);
                Load::Ready { has_oldest }
            }
            Err(err) => {
                tracing::error!("Failed to load messages: {err}");
                Load::Failed
            }
        };
        if !is_followed {
            self.loads.insert(place, load);
        }
    }

    /// The id that the messages of a place are shown from. A channel as a whole
    /// only shows them where none are missing, as some of its topics can be
    /// known from long before.
    pub fn floor(&self, place: &Place) -> i64 {
        let Place::Channel(_) = place else {
            return 0;
        };
        match (self.reach(place), self.load(place)) {
            (Some(reach), _) if reach.older == passage::Load::Done => 0,
            (Some(reach), _) => reach.from,
            (None, Some(Load::Ready { .. })) => 0,
            (None, _) => i64::MAX,
        }
    }

    /// How far back a place goes, once it was loaded.
    pub fn reach(&self, place: &Place) -> Option<Reach> {
        self.reaches.get(place).copied()
    }

    /// Note that what came before in a place is about to load. Returns the
    /// message to ask from, unless there is nothing to ask for.
    pub fn begin_older(&mut self, place: &Place) -> Option<i64> {
        self.reaches.get_mut(place)?.begin()
    }

    /// Take in what came before the message `from` in a place. Returns whether
    /// the server has to be asked again.
    pub fn settle_older(&mut self, place: &Place, from: i64, page: Result<Page, Error>) -> bool {
        let Some(reach) = self.reaches.get_mut(place) else {
            return false;
        };
        match reach.judge(from) {
            Verdict::Good => {}
            Verdict::Outdated => return true,
            Verdict::Stray => return false,
        }
        let page = match page {
            Ok(page) => page,
            Err(err) => {
                tracing::error!("Failed to load older messages: {err}");
                reach.older = passage::Load::Failed;
                return false;
            }
        };
        let here = page.messages.into_iter().filter(|it| place.shows(it));
        let here: Vec<_> = here.collect();
        let first = here.iter().map(|it| it.id).min().unwrap_or(from);
        // Without anything older there is nothing left to ask for.
        let has_oldest = page.has_oldest || first >= from;
        *reach = Reach::new(first.min(from), has_oldest);
        self.loads.insert(place.clone(), Load::Ready { has_oldest });
        self.merge(place, here);
        false
    }

    /// Take in some of the messages of the passage with this id. Once it goes
    /// on to the newest, they are among the others. One that was sought is open
    /// from now on, unless that failed. Returns whether that is the one that is
    /// open.
    pub fn settle_passage(&mut self, id: u64, part: Part, page: Result<Page, Error>) -> bool {
        if self.sought.as_ref().is_some_and(|it| it.id == id) {
            if page.is_ok() {
                self.passage = self.sought.take();
            } else if let Some(sought) = &mut self.sought {
                sought.settle(part, page);
                return false;
            }
        }
        let Some(passage) = self.passage.as_mut().filter(|it| it.id == id) else {
            return false;
        };
        let known: HashSet<i64> = passage.messages.iter().map(|it| it.id).collect();
        passage.settle(part, page);
        // What was parsed before can be of an older text.
        for message in passage.messages.iter().filter(|it| !known.contains(&it.id)) {
            let content = content::read(message, &self.server, &self.emoji);
            self.contents.insert(message.id, content);
        }
        if passage.is_complete() {
            let place = passage.place.clone();
            let messages = std::mem::take(&mut passage.messages);
            let has_oldest = passage.load(Part::Older) == passage::Load::Done
                || self.load(&place) == Some(Load::Ready { has_oldest: true });
            if let Some(first) = messages.first() {
                let reach = Reach::new(first.id, has_oldest);
                self.reaches.insert(place.clone(), reach);
            }
            self.merge(&place, messages);
            self.loads.insert(place, Load::Ready { has_oldest });
        }
        true
    }

    /// Forget the passages that are left, whether they are open or sought.
    pub fn leave(&mut self, is_left: impl Fn(&Passage) -> bool) {
        for passage in [&mut self.passage, &mut self.sought] {
            passage.take_if(|it| is_left(it));
        }
    }

    /// Bring the messages of a place up to date with the server.
    fn merge(&mut self, place: &Place, loaded: Vec<message::Message>) {
        let known = self.messages.entry(place.base()).or_default();
        if let (Some(first), Some(last)) = (loaded.first(), loaded.last()) {
            // What should be among them and is not was moved or deleted.
            let range = first.id..=last.id;
            let ids: HashSet<i64> = loaded.iter().map(|it| it.id).collect();
            known.retain(|it| !place.shows(it) || !range.contains(&it.id) || ids.contains(&it.id));
        }
        self.put(loaded);
    }

    /// Put messages where they say they belong, each in place of what was
    /// known of it.
    fn put(&mut self, messages: Vec<message::Message>) {
        let mut changed = HashSet::new();
        for message in messages {
            let Some(base) = Base::of(&message) else {
                tracing::warn!("Message {} says not where it is", message.id);
                continue;
            };
            changed.insert(base.clone());
            let known = self.messages.entry(base).or_default();
            let old = known.iter_mut().find(|it| it.id == message.id);
            if old.as_ref().is_none_or(|it| it.content != message.content) {
                self.contents.insert(
                    message.id,
                    content::read(&message, &self.server, &self.emoji),
                );
            }
            match old {
                Some(old) => *old = message,
                None => known.push(message),
            }
        }
        for base in changed {
            if let Some(known) = self.messages.get_mut(&base) {
                known.sort_by_key(|it| (it.timestamp, it.id));
            }
        }
    }

    /// Take in a new message.
    pub fn insert(&mut self, message: message::Message) {
        let Some(base) = Base::of(&message) else {
            return;
        };
        let known = self.messages.entry(base).or_default();
        if !known.iter().any(|it| it.id == message.id) {
            let content = content::read(&message, &self.server, &self.emoji);
            self.contents.insert(message.id, content);
            known.push(message);
        }
    }

    /// Take in the new text of a message.
    pub fn edit(&mut self, id: i64, text: String) {
        self.outdate();
        for passage in self.passage.iter_mut().chain(&mut self.sought) {
            passage.edit(id, &text);
        }
        let mut edited = None;
        for message in self.every_mut().filter(|it| it.id == id) {
            message.content.clone_from(&text);
            edited = Some(message.clone());
        }
        if let Some(message) = edited {
            let content = content::read(&message, &self.server, &self.emoji);
            self.contents.insert(id, content);
        }
    }

    /// Mark messages with a star, or take it off.
    pub fn star(&mut self, ids: &[i64], is_starred: bool) {
        const STAR: &str = "starred";

        for message in self.every_mut() {
            if ids.contains(&message.id) {
                message.flags.retain(|flag| flag != STAR);
                message.flags.extend(is_starred.then(|| STAR.to_owned()));
            }
        }
    }

    /// Add a reaction to a message, or take one off.
    pub fn react(&mut self, id: i64, reaction: Reaction, op: reaction::Op) {
        for message in self.every_mut().filter(|it| it.id == id) {
            reactions::apply(message, reaction.clone(), op);
        }
    }

    /// Drop messages. Returns the topics that lost some.
    pub fn delete(&mut self, ids: &[i64]) -> HashSet<Topic> {
        self.outdate();
        for passage in self.passage.iter_mut().chain(&mut self.sought) {
            passage.delete(ids);
        }
        let mut topics = HashSet::new();
        for messages in self.messages.values_mut() {
            messages.retain(|message| {
                let is_deleted = ids.contains(&message.id);
                if is_deleted {
                    topics.extend(Topic::of(message));
                }
                !is_deleted
            });
        }
        topics
    }

    /// What the server was asked for before now can be out of date.
    fn outdate(&mut self) {
        for reach in self.reaches.values_mut() {
            reach.outdate();
        }
    }

    /// Take in where messages were found that moved while the connection was
    /// gone. What was loaded since then is up to date.
    pub fn find(&mut self, moves: &[Relocation]) {
        for relocation in moves {
            self.take(relocation);
        }
        for passage in self.passage.iter_mut().chain(&mut self.sought) {
            for message in &mut passage.messages {
                // They are in one topic, so only one of these fits.
                if let Some(relocation) = moves.iter().find(|it| it.takes(message)) {
                    relocation.apply(message);
                }
            }
            passage.place.relocate(moves);
        }
    }

    /// Move the known messages that are meant to their new topic.
    fn take(&mut self, relocation: &Relocation) {
        let Relocation { from, to, .. } = relocation;
        let channel = |topic: &Topic| Base::Channel(topic.stream_id);
        let known = self.messages.entry(channel(from)).or_default();
        let (mut moved, stayed): (Vec<message::Message>, Vec<message::Message>) =
            std::mem::take(known)
                .into_iter()
                .partition(|it| relocation.takes(it));
        *known = stayed;
        for message in &mut moved {
            relocation.apply(message);
        }
        let known = self.messages.entry(channel(to)).or_default();
        known.extend(moved);
        known.sort_by_key(|it| (it.timestamp, it.id));
        known.dedup_by_key(|it| it.id);
    }

    /// Move messages to their new topic, as the server says.
    pub fn relocate(&mut self, relocation: &Relocation) {
        for asked in &mut self.asked {
            asked.moves.push(relocation.clone());
        }
        for passage in self.passage.iter_mut().chain(&mut self.sought) {
            passage.relocate(relocation);
        }
        self.take(relocation);
        let Relocation {
            from, to, is_whole, ..
        } = relocation;
        self.outdate();
        let topic = |topic: &Topic| Place::Topic(topic.clone());
        self.reaches.remove(&topic(from));
        self.reaches.remove(&topic(to));
        let old = self.loads.remove(&topic(from));
        // What the other topic had before was not asked for.
        self.loads.remove(&topic(to));
        // Others can be between those that came to this channel.
        let whole = Place::Channel(to.stream_id);
        if !relocation.stays() && self.loads.contains_key(&whole) {
            self.stale.insert(whole);
        }
        if let Some(load) = old
            && *is_whole
            && relocation.stays()
        {
            self.loads.insert(topic(to), load);
            self.stale.insert(topic(to));
        }
    }

    fn every_mut(&mut self) -> impl Iterator<Item = &mut message::Message> {
        let passage = self.passage.iter_mut().flat_map(|it| &mut it.messages);
        self.messages.values_mut().flatten().chain(passage)
    }
}

/// Load the newest messages of a place.
pub async fn load(client: Client, place: Place) -> Result<Page, Error> {
    const COUNT: u32 = 50;

    let narrow = narrow(&client, &place);
    api::message::get(&client, api::message::Range::newest(&narrow, COUNT)).await
}

/// The narrow that keeps the messages of a place.
pub fn narrow(client: &Client, place: &Place) -> String {
    match place {
        Place::Channel(id) => api::message::channel_narrow(*id),
        Place::Topic(Topic { stream_id, name }) => {
            api::message::topic_narrow(client, *stream_id, name)
        }
        Place::Direct(people) => api::message::direct_narrow(client, people),
    }
}
