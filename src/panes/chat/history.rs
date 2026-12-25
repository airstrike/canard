//! The loaded messages, and which places were requested from the server.

mod reach;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::slice;
use std::sync::Arc;

use canard_client::api::message::Page;
use canard_client::error::Error;
use canard_client::event_queue::reaction;
use canard_client::link::Target;
use canard_client::{Client, api};
use canard_model::message;
use canard_model::reaction::Reaction;

use self::reach::Verdict;
use super::content::{self, Content};
use super::passage::{self, Part, Passage};
use super::place::{Base, Place};
use super::reactions;
use crate::org::emoji::catalog::Standard;
use crate::panes::delivery::{self, To};
use crate::panes::relocation::{Relocation, Topic};

pub use self::reach::Reach;

/// The load state of a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Loading,
    /// The newest messages are loaded. With `has_oldest`, the first message of
    /// the place is too.
    Ready {
        has_oldest: bool,
    },
    Failed,
}

/// The loaded messages and the load state of each place.
pub struct History {
    /// The address of the server, to tell its own pictures from others.
    server: String,
    /// The emoji catalog, for shortcodes in messages.
    emoji: Arc<Standard>,
    /// The messages of each channel and direct conversation, the oldest first.
    messages: HashMap<Base, Vec<message::Message>>,
    /// The parsed content of each message.
    contents: HashMap<i64, Content>,
    loads: HashMap<Place, Load>,
    /// How far back each loaded place reaches without a gap.
    reaches: HashMap<Place, Reach>,
    /// The places that got messages from another topic, so that some of their
    /// own messages may be missing.
    stale: HashSet<Place>,
    /// The requests that the server has not answered yet, each with the moves
    /// since then.
    requests: Vec<Request>,
    /// The messages around the one that was jumped to. They are kept apart
    /// while messages between them and the newest ones are missing.
    pub passage: Option<Passage>,
    /// The passage that is loading for a jump. It replaces `passage` once it is
    /// loaded. The conversation does not change before that.
    pub pending: Option<Passage>,
}

/// A request for the messages of a place.
struct Request {
    /// The place with its name at the time of the request.
    place: Place,
    moves: Vec<Relocation>,
}

impl Request {
    /// The place with its current name.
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
    /// An empty history for this server.
    pub fn new(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            emoji: Arc::default(),
            messages: HashMap::new(),
            contents: HashMap::new(),
            loads: HashMap::new(),
            reaches: HashMap::new(),
            stale: HashSet::new(),
            requests: Vec::new(),
            passage: None,
            pending: None,
        }
    }

    /// Use this emoji catalog, and parse loaded messages again that may have
    /// shortcodes.
    pub fn emojify(&mut self, emoji: &Arc<Standard>) {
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

    /// The address of the server.
    pub fn server(&self) -> &str {
        &self.server
    }

    /// The loaded messages of a channel or a direct conversation.
    pub fn messages(&self, base: &Base) -> &[message::Message] {
        self.messages.get(base).map_or(&[], Vec::as_slice)
    }

    /// The parsed content of a message.
    pub fn content(&self, id: i64) -> Option<&Content> {
        self.contents.get(&id)
    }

    /// The load state of a place. `None` if it was never requested.
    pub fn load(&self, place: &Place) -> Option<Load> {
        self.loads.get(place).copied()
    }

    /// The loaded message with this id, in any conversation.
    pub fn message(&self, id: i64) -> Option<&message::Message> {
        let passage = self.passage.iter().flat_map(|it| &it.messages);
        let mut known = self.messages.values().flatten().chain(passage);
        known.find(|it| it.id == id)
    }

    /// The message that another one replies to, if it is loaded. Older versions
    /// of Canard did not always add a link to it. Then this is the last message
    /// with the same text.
    pub fn answered(&self, answer: &message::Message) -> Option<&message::Message> {
        let quote = content::Quote::parse(&answer.content)?;
        if let Some(link) = quote.link {
            return self.message(Target::parse(&self.server, link)?.message()?);
        }
        let known = self.messages(&Base::of(answer)?).iter().rev();
        // A message in the outbox has id 0.
        let mut earlier = known.filter(|it| answer.id == 0 || it.id < answer.id);
        earlier.find(|it| quote.is_of(it))
    }

    /// Parse the content of a message.
    pub fn read(&self, content: &str) -> Content {
        content::parse(content, &self.server, &self.emoji)
    }

    /// The message that a request from this `sender` becomes when it arrives.
    /// Its time is never before the last message of the conversation, even if
    /// the local clock is behind.
    pub fn draft(&self, request: &delivery::Message, sender: i64, now: i64) -> message::Message {
        let place = match &request.to {
            To::Topic(topic) => Place::Topic(topic.clone()),
            To::Direct(people) => Place::Direct(people.clone()),
        };
        let known = self.messages(&place.base()).iter();
        let last = known.filter(|it| place.shows(it)).map(|it| it.timestamp);
        message::Message {
            id: 0,
            sender_id: sender,
            stream_id: place.stream_id(),
            people: match &request.to {
                To::Topic(_) => Vec::new(),
                To::Direct(people) => people.ids().to_vec(),
            },
            topic: place.name().cloned().unwrap_or_default(),
            content: request.content.clone(),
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

    /// The ids of the loaded messages of a topic, the oldest first.
    pub fn known_in(&self, topic: &Topic) -> Vec<i64> {
        let place = Place::Topic(topic.clone());
        let passage = self.passage.iter().flat_map(|it| &it.messages);
        let known = self.messages(&place.base()).iter().chain(passage);
        let here = known.filter(|it| place.shows(it));
        let ids: BTreeSet<i64> = here.map(|it| it.id).collect();
        ids.into_iter().collect()
    }

    /// The id of the newest loaded message.
    pub fn newest(&self) -> Option<i64> {
        self.messages.values().flatten().map(|it| it.id).max()
    }

    /// Mark a place as loading. Returns false if it is loading or loaded
    /// already.
    pub fn begin(&mut self, place: &Place) -> bool {
        let is_stale = self.stale.remove(place);
        let should = is_stale || matches!(self.load(place), None | Some(Load::Failed));
        if should {
            self.loads.insert(place.clone(), Load::Loading);
            self.requests.push(Request {
                place: place.clone(),
                moves: Vec::new(),
            });
        }
        should
    }

    /// Forget the load states, so that every place is loaded again when it is
    /// opened. Events were missed while the connection was lost.
    pub fn expire(&mut self) {
        self.loads.clear();
        // An unrolled channel keeps showing its messages while it loads again.
        self.reaches
            .retain(|place, _| matches!(place, Place::Channel(_)));
        self.stale.clear();
    }

    /// Apply the server's answer for a place. Messages can have moved since the
    /// request.
    pub fn finish(&mut self, mut place: Place, page: Result<Page, Error>) {
        let position = self
            .requests
            .iter()
            .position(|request| request.place == place);
        let mut moves = Vec::new();
        let mut is_renamed = false;
        if let Some(index) = position {
            let request = self.requests.remove(index);
            let current = request.current();
            is_renamed = current != place;
            place = current;
            moves = request.moves;
        }
        // The place was requested again under its new name. That answer is
        // complete, so this one must not set the load state.
        let is_followed = is_renamed && self.requests.iter().any(|it| it.current() == place);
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
                    // The answer has none of the messages that were in the
                    // topic with the new name before, so don't remove those.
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

    /// The lowest message id to show in a place. A channel as a whole only
    /// shows the part without gaps, as much older messages of some topics can
    /// be loaded.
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

    /// How far back a place reaches without a gap, once it was loaded.
    pub fn reach(&self, place: &Place) -> Option<Reach> {
        self.reaches.get(place).copied()
    }

    /// Mark the older messages of a place as loading. Returns the message id to
    /// load from. `None` if there is nothing to load or it is loading already.
    pub fn begin_older(&mut self, place: &Place) -> Option<i64> {
        self.reaches.get_mut(place)?.begin()
    }

    /// Apply the server's answer with the messages before `from`. Returns
    /// whether the request has to be repeated.
    pub fn finish_older(&mut self, place: &Place, from: i64, page: Result<Page, Error>) -> bool {
        let Some(reach) = self.reaches.get_mut(place) else {
            return false;
        };
        match reach.judge(from) {
            Verdict::Good => {}
            Verdict::Outdated => return true,
            Verdict::Unknown => return false,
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
        // If the answer has nothing older, there is nothing left to load.
        let has_oldest = page.has_oldest || first >= from;
        *reach = Reach::new(first.min(from), has_oldest);
        self.loads.insert(place.clone(), Load::Ready { has_oldest });
        self.merge(place, here);
        false
    }

    /// Apply the server's answer for a part of the passage with this id. If it
    /// was the passage of a pending jump, it becomes the open one, unless
    /// loading failed. Once a passage reaches the newest message, its messages
    /// join the others. Returns whether this passage is the open one.
    pub fn finish_passage(&mut self, id: u64, part: Part, page: Result<Page, Error>) -> bool {
        if self.pending.as_ref().is_some_and(|it| it.id == id) {
            if page.is_ok() {
                self.passage = self.pending.take();
            } else if let Some(pending) = &mut self.pending {
                pending.finish(part, page);
                return false;
            }
        }
        let Some(passage) = self.passage.as_mut().filter(|it| it.id == id) else {
            return false;
        };
        let known: HashSet<i64> = passage.messages.iter().map(|it| it.id).collect();
        passage.finish(part, page);
        // The content parsed before can be from an older text.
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

    /// Drop the open passage and the pending jump, each if `is_left` returns
    /// true for it.
    pub fn leave(&mut self, is_left: impl Fn(&Passage) -> bool) {
        for passage in [&mut self.passage, &mut self.pending] {
            passage.take_if(|it| is_left(it));
        }
    }

    /// Replace the messages of a place with those the server sent for the same
    /// range.
    fn merge(&mut self, place: &Place, loaded: Vec<message::Message>) {
        let known = self.messages.entry(place.base()).or_default();
        if let (Some(first), Some(last)) = (loaded.first(), loaded.last()) {
            // Messages in this range that the server did not send were moved or
            // deleted.
            let range = first.id..=last.id;
            let ids: HashSet<i64> = loaded.iter().map(|it| it.id).collect();
            known.retain(|it| !place.shows(it) || !range.contains(&it.id) || ids.contains(&it.id));
        }
        self.put(loaded);
    }

    /// Add messages to the conversations they belong to. Each replaces the
    /// loaded one with the same id.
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

    /// Add a new message.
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

    /// Apply the edited text of a message.
    pub fn edit(&mut self, id: i64, text: String) {
        self.outdate();
        for passage in self.passage.iter_mut().chain(&mut self.pending) {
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

    /// Star messages, or remove their star.
    pub fn star(&mut self, ids: &[i64], is_starred: bool) {
        const STAR: &str = "starred";

        for message in self.every_mut() {
            if ids.contains(&message.id) {
                message.flags.retain(|flag| flag != STAR);
                message.flags.extend(is_starred.then(|| STAR.to_owned()));
            }
        }
    }

    /// Add a reaction to a message, or remove one.
    pub fn react(&mut self, id: i64, reaction: Reaction, op: reaction::Op) {
        for message in self.every_mut().filter(|it| it.id == id) {
            reactions::apply(message, reaction.clone(), op);
        }
    }

    /// Remove messages. Returns the topics they were in.
    pub fn delete(&mut self, ids: &[i64]) -> HashSet<Topic> {
        self.outdate();
        for passage in self.passage.iter_mut().chain(&mut self.pending) {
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

    /// Mark pending requests for older messages as outdated.
    fn outdate(&mut self) {
        for reach in self.reaches.values_mut() {
            reach.outdate();
        }
    }

    /// Apply the moves that were found after the connection was lost. Messages
    /// loaded since then are already up to date.
    pub fn find(&mut self, moves: &[Relocation]) {
        for relocation in moves {
            self.take(relocation);
        }
        for passage in self.passage.iter_mut().chain(&mut self.pending) {
            for message in &mut passage.messages {
                // A message is in one topic, so at most one of these moves
                // applies to it.
                if let Some(relocation) = moves.iter().find(|it| it.covers(message)) {
                    relocation.apply(message);
                }
            }
            passage.place.relocate(moves);
        }
    }

    /// Move the loaded messages that a relocation applies to into their new
    /// topic.
    fn take(&mut self, relocation: &Relocation) {
        let Relocation { from, to, .. } = relocation;
        let channel = |topic: &Topic| Base::Channel(topic.stream_id);
        let known = self.messages.entry(channel(from)).or_default();
        let (mut moved, stayed): (Vec<message::Message>, Vec<message::Message>) =
            std::mem::take(known)
                .into_iter()
                .partition(|it| relocation.covers(it));
        *known = stayed;
        for message in &mut moved {
            relocation.apply(message);
        }
        let known = self.messages.entry(channel(to)).or_default();
        known.extend(moved);
        known.sort_by_key(|it| (it.timestamp, it.id));
        known.dedup_by_key(|it| it.id);
    }

    /// Apply a move of messages that the server sent as an event.
    pub fn relocate(&mut self, relocation: &Relocation) {
        for request in &mut self.requests {
            request.moves.push(relocation.clone());
        }
        for passage in self.passage.iter_mut().chain(&mut self.pending) {
            passage.relocate(relocation);
        }
        self.take(relocation);
        let Relocation {
            from, to, is_whole, ..
        } = relocation;
        self.outdate();
        if relocation.is_respelled() {
            return;
        }
        let topic = |topic: &Topic| Place::Topic(topic.clone());
        self.reaches.remove(&topic(from));
        self.reaches.remove(&topic(to));
        let old = self.loads.remove(&topic(from));
        // The topic with the new name can have had messages before, which may
        // not be loaded.
        self.loads.remove(&topic(to));
        // In the new channel, messages between the moved ones may be missing.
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

/// The narrow for the messages of a place, as JSON.
pub fn narrow(client: &Client, place: &Place) -> String {
    match place {
        Place::Channel(id) => api::message::channel_narrow(*id),
        Place::Topic(Topic { stream_id, name }) => {
            api::message::topic_narrow(client, *stream_id, name.as_str())
        }
        Place::Direct(people) => api::message::direct_narrow(client, people),
    }
}
