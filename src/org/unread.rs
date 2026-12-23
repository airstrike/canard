//! What the signed-in person has not read, and telling the server what they
//! did read.

pub mod fresh;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use canard_client::error::Error;
use canard_client::event_queue::unread::{self, Change};
use canard_client::{Client, api};
use canard_model::message;
use canard_model::people::People;
use ui::runtime::Task;

use super::{Org, kept};
use crate::app::chat::Place;
use crate::app::relocation::Relocation;

/// What comes of telling the server.
#[derive(Debug, Clone)]
pub enum Message {
    /// It took in what was read, or not.
    Told(Result<(), Error>),
    /// Some time went by since it did not.
    Retry,
    /// It said which messages mention the person, or not.
    Mentions(Result<Vec<message::Message>, Error>),
}

/// How much of something is unread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    /// Whether anything is that the person wants to hear of.
    pub is_unread: bool,
    /// How many unread messages mention them, also where it is muted.
    pub mentions: usize,
}

/// The unread messages of an organization.
#[derive(Default)]
pub struct State {
    conversations: BTreeMap<unread::Place, Conversation>,
    /// The conversation that each of them is in.
    places: HashMap<i64, unread::Place>,
    mentions: BTreeSet<i64>,
    /// What was read here, for as long as the server has not confirmed it.
    unconfirmed: BTreeSet<i64>,
    /// Those of them that it is being told of.
    told: Option<Vec<i64>>,
    /// How often in a row that failed.
    failures: u32,
    /// What was unread when the account was added. It is in nothing of the
    /// above.
    pub fresh: fresh::State,
    /// What of that is on disk.
    saved: Option<fresh::Start>,
}

#[derive(Default)]
struct Conversation {
    /// The topic as it is written, where this is one.
    name: String,
    ids: BTreeSet<i64>,
}

impl State {
    /// Start over with what the server says at the start of a connection. What
    /// it was not told of yet is still read.
    pub fn reset(&mut self, messages: Vec<unread::Message>) {
        self.conversations.clear();
        self.places.clear();
        self.mentions.clear();
        for message in messages {
            if !self.unconfirmed.contains(&message.id) {
                self.insert(message);
            }
        }
    }

    /// Hide the mentions of everyone, now that the server told which they are.
    fn hide(&mut self, mentions: &[message::Message]) {
        for id in self.fresh.settle(mentions) {
            if let Some(place) = self.places.get(&id).cloned() {
                self.remove(id);
                self.fresh.hide(unread::Message {
                    id,
                    place,
                    is_mention: true,
                });
            }
        }
    }

    /// Take in a new message. `me` is the signed-in person.
    pub fn receive(&mut self, message: &message::Message, me: i64, is_muted: bool) {
        let has = |name: &str| message.flags.iter().any(|flag| flag == name);
        if has("read") || message.sender_id == me {
            return;
        }
        let Some(place) = message.place() else {
            return;
        };
        // Everyone is mentioned at once there, which is no more than what was
        // muted.
        let is_everyone = message
            .flags
            .iter()
            .any(|it| it.ends_with("wildcard_mentioned"));
        self.insert(unread::Message {
            id: message.id,
            place,
            is_mention: has("mentioned") || (is_everyone && !is_muted),
        });
    }

    /// Take in what was read or marked as unread, here or elsewhere.
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Read(ids) => self.forget(&ids),
            Change::AllRead => {
                self.unconfirmed.clear();
                self.fresh.clear();
                self.reset(Vec::new());
            }
            Change::Unread(messages) => {
                for message in messages {
                    self.unconfirmed.remove(&message.id);
                    self.fresh.forget(message.id);
                    self.insert(message);
                }
            }
        }
    }

    /// Drop messages that are gone, or that the server knows to be read.
    pub fn forget(&mut self, ids: &[i64]) {
        for id in ids {
            self.unconfirmed.remove(id);
            self.fresh.forget(*id);
            self.remove(*id);
        }
    }

    /// Follow messages to another topic.
    pub fn relocate(&mut self, relocation: &Relocation) {
        self.fresh.relocate(relocation);
        for &id in &relocation.ids {
            let is_mention = self.mentions.contains(&id);
            if self.remove(id) {
                self.insert(unread::Message {
                    id,
                    place: unread::Place::Topic {
                        stream_id: relocation.to.stream_id,
                        topic: relocation.to.name.clone(),
                    },
                    is_mention,
                });
            }
        }
    }

    /// Drop everything in a channel that the person left.
    pub fn leave(&mut self, stream_id: i64) {
        self.fresh.leave(stream_id);
        let gone = self.after(&Place::channel(stream_id), 0);
        self.forget(&gone);
    }

    /// The oldest unread message of a place.
    pub fn first(&self, place: &Place) -> Option<i64> {
        let first = self.within(place).filter_map(|it| it.ids.first());
        first.min().copied()
    }

    /// Whether a message is unread, and in this place.
    pub fn has(&self, place: &Place, id: i64) -> bool {
        self.within(place).any(|it| it.ids.contains(&id))
    }

    /// Whether a message is unread, wherever it is.
    pub fn is_unread(&self, id: i64) -> bool {
        self.places.contains_key(&id)
    }

    /// Where an unread message is, which can be another topic than it was
    /// sent to.
    pub fn place_of(&self, id: i64) -> Option<&unread::Place> {
        self.places.get(&id)
    }

    /// The unread messages of a place that are newer than this one, in order.
    pub fn after(&self, place: &Place, id: i64) -> Vec<i64> {
        let newer = self.within(place);
        let newer = newer.flat_map(|it| it.ids.range(id.saturating_add(1)..));
        let mut newer: Vec<i64> = newer.copied().collect();
        newer.sort_unstable();
        newer
    }

    /// The topics of a channel with unread messages, each with the newest of
    /// them.
    pub fn topics(&self, stream_id: i64) -> impl Iterator<Item = (&str, i64)> {
        let topics = self.of_channel(stream_id);
        topics.filter_map(|it| Some((it.name.as_str(), *it.ids.last()?)))
    }

    /// How many unread messages of a place mention the person.
    pub fn mentions(&self, place: &Place) -> usize {
        let topic = place.name().map(str::to_lowercase);
        let is_here = |id: &&i64| match (self.places.get(id), place) {
            (Some(unread::Place::Direct(people)), Place::Direct(open)) => people == open,
            (
                Some(unread::Place::Topic {
                    stream_id,
                    topic: name,
                }),
                Place::Channel(_) | Place::Topic(_),
            ) => {
                Some(*stream_id) == place.stream_id() && topic.as_ref().is_none_or(|it| it == name)
            }
            _ => false,
        };
        self.mentions.iter().filter(is_here).count()
    }

    /// How many messages between these people are unread.
    pub fn count(&self, people: &People) -> usize {
        let direct = unread::Place::Direct(people.clone());
        let conversation = self.conversations.get(&direct);
        conversation.map_or(0, |it| it.ids.len())
    }

    /// How many direct messages are unread, in all conversations.
    pub fn direct(&self) -> usize {
        let conversations = self.conversations.iter();
        let direct = conversations.filter(|(at, _)| matches!(at, unread::Place::Direct(_)));
        direct.map(|(_, it)| it.ids.len()).sum()
    }

    /// The oldest message of a place that the server has as unread, whether it
    /// shows or not.
    pub fn oldest(&self, place: &Place) -> Option<i64> {
        let hidden = self.fresh.within(place);
        let hidden = hidden.filter(|id| !self.unconfirmed.contains(id)).min();
        self.first(place).into_iter().chain(hidden).min()
    }

    /// Mark a place as read, up to a message. What is hidden counts as
    /// well, and stays so for as long as the server has it as unread.
    fn read(&mut self, place: &Place, last: i64) {
        let hidden = self.fresh.within(place).filter(|id| *id <= last);
        self.unconfirmed.extend(hidden);
        let mut read = self.after(place, 0);
        read.retain(|id| *id <= last);
        for id in read {
            self.remove(id);
            self.unconfirmed.insert(id);
        }
    }

    /// What to tell the server now, one request at a time.
    fn tell(&mut self) -> Option<Vec<i64>> {
        /// How many messages one request names.
        const BATCH: usize = 1000;

        if self.told.is_some() || self.unconfirmed.is_empty() {
            return None;
        }
        let ids: Vec<i64> = self.unconfirmed.iter().take(BATCH).copied().collect();
        self.told = Some(ids.clone());
        Some(ids)
    }

    /// Take in how that went. After a failure, returns how long to wait.
    fn settle(&mut self, result: &Result<(), Error>) -> Option<Duration> {
        /// The wait after the first failure, and the longest one, in seconds.
        const FIRST: u64 = 2;
        const LONGEST: u64 = 300;

        let told = self.told.take().unwrap_or_default();
        match result {
            Ok(()) => {
                self.failures = 0;
                for id in told {
                    // Unless it was marked as unread meanwhile.
                    if self.unconfirmed.remove(&id) {
                        self.fresh.forget(id);
                    }
                }
                None
            }
            Err(_) => {
                let wait = FIRST.saturating_mul(1 << self.failures.min(10));
                self.failures = self.failures.saturating_add(1);
                Some(Duration::from_secs(wait.min(LONGEST)))
            }
        }
    }

    fn insert(&mut self, message: unread::Message) {
        let unread::Message {
            id,
            place,
            is_mention,
        } = message;
        self.remove(id);
        let (place, name) = match place {
            unread::Place::Topic { stream_id, topic } => {
                let place = unread::Place::Topic {
                    stream_id,
                    // It is the same topic however it is capitalized.
                    topic: topic.to_lowercase(),
                };
                (place, topic)
            }
            direct @ unread::Place::Direct(_) => (direct, String::new()),
        };
        let conversation = self.conversations.entry(place.clone()).or_default();
        conversation.name = name;
        conversation.ids.insert(id);
        self.places.insert(id, place);
        if is_mention {
            self.mentions.insert(id);
        }
    }

    /// Returns whether it was unread.
    fn remove(&mut self, id: i64) -> bool {
        let Some(place) = self.places.remove(&id) else {
            return false;
        };
        self.mentions.remove(&id);
        if let Some(conversation) = self.conversations.get_mut(&place) {
            conversation.ids.remove(&id);
            if conversation.ids.is_empty() {
                self.conversations.remove(&place);
            }
        }
        true
    }

    fn within(&self, place: &Place) -> impl Iterator<Item = &Conversation> {
        let topic = place.name().map(str::to_lowercase);
        let topics = place.stream_id().map(|id| self.of_channel(id));
        let topics = topics.into_iter().flatten().filter(move |it| {
            let topic = topic.as_ref();
            topic.is_none_or(|topic| *topic == it.name.to_lowercase())
        });
        let direct = match place {
            Place::Direct(people) => {
                let direct = unread::Place::Direct(people.clone());
                self.conversations.get(&direct)
            }
            Place::Channel(_) | Place::Topic(_) => None,
        };
        topics.chain(direct)
    }

    fn of_channel(&self, stream_id: i64) -> impl Iterator<Item = &Conversation> {
        let start = |stream_id| unread::Place::Topic {
            stream_id,
            topic: String::new(),
        };
        let topics = start(stream_id)..start(stream_id.saturating_add(1));
        self.conversations.range(topics).map(|(_, topic)| topic)
    }
}

impl Org {
    /// How much of a place is unread. Every direct message counts like one that
    /// mentions the person.
    pub fn tally(&self, place: &Place) -> Tally {
        let is_unread = match place {
            Place::Topic(_) => self.unread.first(place).is_some() && !self.is_muted(place),
            Place::Channel(id) => {
                let is_muted = self.is_muted(place);
                let is_heard = |topic: &str| !self.muting.is_topic_muted(*id, topic, is_muted);
                self.unread.topics(*id).any(|(topic, _)| is_heard(topic))
            }
            Place::Direct(people) => {
                let count = self.unread.count(people);
                return Tally {
                    is_unread: count > 0,
                    mentions: count,
                };
            }
        };
        Tally {
            is_unread: is_unread && !self.hearing.local.is_muted,
            mentions: self.unread.mentions(place),
        }
    }

    /// How many unread messages are to the person: the direct ones, and those
    /// that mention them. What is muted counts too.
    pub fn personal(&self) -> usize {
        let conversations = self.unread.conversations.iter();
        let counts = conversations.map(|(place, conversation)| match place {
            unread::Place::Direct(_) => conversation.ids.len(),
            _ => conversation.ids.intersection(&self.unread.mentions).count(),
        });
        counts.sum()
    }

    /// How much of the channels is unread.
    pub fn total(&self) -> Tally {
        let channels = self.streams.iter();
        channels.fold(Tally::default(), |total, stream| {
            let tally = self.tally(&Place::channel(stream.id));
            Tally {
                is_unread: total.is_unread || tally.is_unread,
                mentions: total.mentions + tally.mentions,
            }
        })
    }

    /// Start over with what the server says is unread. It names only the newest
    /// messages if it `is_cut`. At the first connection of an account, the
    /// channels start as read.
    pub(super) fn sort_unread(
        &mut self,
        unread: Vec<unread::Message>,
        is_cut: bool,
    ) -> Task<Message> {
        /// More mentions than anyone catches up with.
        const MOST: u32 = 1000;

        let shown = self.unread.fresh.sort(unread, is_cut);
        self.unread.reset(shown);
        self.keep_unread();
        if !self.unread.fresh.is_unsure() {
            return Task::none();
        }
        // The server listed mentions of everyone among the others.
        let client = self.client.clone();
        let mentions = async move {
            let narrow = r#"[{"operator": "is", "operand": "unread"},
                {"operator": "is", "operand": "mentioned"}]"#;
            let range = api::message::Range::newest(narrow, MOST);
            let page = api::message::get(&client, range).await;
            page.map(|page| page.messages)
        };
        Task::perform(mentions, Message::Mentions)
    }

    /// Write down what is hidden, if that changed.
    pub(super) fn keep_unread(&mut self) {
        if self.unread.saved.as_ref() != Some(self.unread.fresh.start()) {
            self.unread.saved = Some(self.unread.fresh.start().clone());
            kept::save(kept::UNREAD, &self.account, &self.unread.saved);
        }
    }

    /// Mark a place as read, up to the message `last`. It shows at once.
    pub fn read(&mut self, place: &Place, last: i64) -> Task<Message> {
        self.unread.read(place, last);
        self.tell()
    }

    /// Tell the server what was read, unless it is being told of something.
    pub fn tell(&mut self) -> Task<Message> {
        // It is tried again later in any case.
        if self.unread.failures > 0 {
            return Task::none();
        }
        self.tell_now()
    }

    /// The same, however often it failed before.
    pub fn tell_now(&mut self) -> Task<Message> {
        match self.unread.tell() {
            Some(ids) => Task::perform(request(self.client.clone(), ids), Message::Told),
            None => Task::none(),
        }
    }

    /// Go on once the server has answered, or it is time to try again.
    pub fn update_unread(&mut self, message: Message) -> Task<Message> {
        let result = match message {
            Message::Told(result) => result,
            Message::Retry => return self.tell_now(),
            Message::Mentions(Ok(mentions)) => {
                self.unread.hide(&mentions);
                self.keep_unread();
                if let Some(app) = &mut self.app {
                    app.chat.reading.revise(&self.unread);
                }
                return Task::none();
            }
            Message::Mentions(Err(error)) => {
                tracing::warn!("Mentions of everyone show until the next connection: {error}");
                return Task::none();
            }
        };
        let wait = self.unread.settle(&result);
        self.keep_unread();
        match (result, wait) {
            (Err(error), Some(wait)) => {
                tracing::debug!("Marking as read again in {wait:?}: {error}");
                let slept = async move { tokio::time::sleep(wait).await };
                Task::perform(slept, |()| Message::Retry)
            }
            _ => self.tell_now(),
        }
    }
}

async fn request(client: Client, ids: Vec<i64>) -> Result<(), Error> {
    api::flag::read_messages(&client, &ids).await
}

#[cfg(test)]
mod tests {
    use canard_client::event_queue::{Event, Initial, subscription};
    use canard_model::topic::Visibility;

    use super::*;
    use crate::app::relocation::Topic;
    use crate::fixture::{self, FORUM, OPEN};

    fn unread(id: i64, stream_id: i64, topic: &str) -> unread::Message {
        unread::Message {
            id,
            place: unread::Place::Topic {
                stream_id,
                topic: topic.into(),
            },
            is_mention: false,
        }
    }

    fn mention(id: i64, stream_id: i64, topic: &str) -> unread::Message {
        unread::Message {
            is_mention: true,
            ..unread(id, stream_id, topic)
        }
    }

    /// An organization with these unread messages.
    fn org(messages: Vec<unread::Message>) -> Org {
        let mut org = fixture::org();
        org.unread.reset(messages);
        org
    }

    fn channel() -> Place {
        Place::channel(OPEN)
    }

    fn topic(name: &str) -> Place {
        Place::topic(OPEN, name)
    }

    fn hear(org: &mut Org, event: Event) {
        let _ = org.handle_event(event);
    }

    fn arrive(org: &mut Org, id: i64, sender: i64, flags: &[&str]) {
        let mut message = fixture::message(id, sender, "Boats", 100, "ahoy");
        message.flags = flags.iter().map(|&flag| flag.into()).collect();
        hear(org, Event::Message(message));
    }

    #[test]
    fn a_new_message_is_unread_unless_it_was_read_or_is_ones_own() {
        let mut org = org(vec![]);
        arrive(&mut org, 50, 2, &["read"]);
        arrive(&mut org, 51, 1, &[]);
        assert_eq!(org.tally(&channel()), Tally::default());
        arrive(&mut org, 52, 2, &[]);
        arrive(&mut org, 53, 2, &["mentioned"]);
        let expected = Tally {
            is_unread: true,
            mentions: 1,
        };
        assert_eq!(org.tally(&channel()), expected);
        assert_eq!(org.tally(&topic("BOATS")), expected);
        assert_eq!(org.tally(&topic("ships")), Tally::default());
        assert_eq!(org.total(), expected);
    }

    #[test]
    fn every_direct_message_counts() {
        let mut org = org(vec![]);
        let mut message = fixture::message(50, 2, "", 100, "psst");
        message.stream_id = None;
        message.people = vec![2, 1];
        hear(&mut org, Event::Message(message));
        let place = unread::Place::Direct(People::new([1, 2]));
        assert_eq!(org.unread.conversations[&place].ids.len(), 1);
        let expected = Tally {
            is_unread: true,
            mentions: 1,
        };
        let place = Place::Direct(People::new([1, 2]));
        assert_eq!(org.tally(&place), expected);
        assert_eq!(org.unread.direct(), 1);
        assert_eq!(org.total(), Tally::default(), "it has a tile of its own");
        assert_eq!(org.tally(&channel()), Tally::default());
        let _ = org.read(&place, 50);
        assert_eq!(org.unread.direct(), 0);
    }

    #[test]
    fn what_is_muted_stays_dark_but_a_mention_counts() {
        let mut org = org(vec![unread(50, OPEN, "boats"), mention(51, OPEN, "lunch")]);
        let _ = org.choose(topic("Boats"), Visibility::Muted);
        assert!(!org.tally(&topic("boats")).is_unread);
        assert!(org.tally(&channel()).is_unread);
        let _ = org.choose(channel(), Visibility::Muted);
        let expected = Tally {
            is_unread: false,
            mentions: 1,
        };
        assert_eq!(org.tally(&channel()), expected);
        assert_eq!(org.total(), expected);
        // A topic can be heard of in a channel that is not.
        let _ = org.choose(topic("lunch"), Visibility::Unmuted);
        assert!(org.tally(&channel()).is_unread);
        // Everyone is mentioned, and not this person.
        let _ = org.choose(topic("lunch"), Visibility::Inherit);
        arrive(&mut org, 52, 2, &["wildcard_mentioned"]);
        assert_eq!(org.total(), expected);
    }

    #[test]
    fn unread_messages_follow_their_topic_and_go_with_them() {
        let mut org = org(vec![
            mention(50, OPEN, "boats"),
            unread(51, OPEN, "boats"),
            unread(52, OPEN, "lunch"),
        ]);
        let moved = |ids: Vec<i64>, stream: Option<i64>, name: &str| Event::UpdateMessage {
            message_id: ids[0],
            content: None,
            rendered_content: None,
            topic: Some(name.into()),
            message_ids: ids,
            new_stream_id: stream,
            stream_id: Some(OPEN),
            old_topic: Some("boats".into()),
            is_whole_topic: false,
        };
        hear(&mut org, moved(vec![50], Some(FORUM), "ships"));
        assert_eq!(org.unread.first(&topic("boats")), Some(51));
        assert_eq!(org.tally(&Place::topic(FORUM, "ships")).mentions, 1);
        hear(&mut org, moved(vec![49, 51], None, "Vessels"));
        assert_eq!(org.unread.first(&topic("boats")), None);
        let topics: Vec<_> = org.unread.topics(OPEN).collect();
        assert_eq!(topics, [("lunch", 52), ("Vessels", 51)]);

        let message_ids = vec![52];
        hear(&mut org, Event::DeleteMessage { message_ids });
        assert_eq!(org.unread.after(&channel(), 0), [51]);
        let gone = org.streams.iter().find(|it| it.id == OPEN).cloned();
        let left = Event::Subscription {
            op: subscription::Op::Remove,
            subscriptions: vec![gone.unwrap()],
        };
        hear(&mut org, left);
        assert_eq!(org.unread.after(&channel(), 0), [0_i64; 0]);
        assert_eq!(org.unread.mentions(&Place::channel(FORUM)), 1);
        // The names of topics say nothing of other channels.
        let elsewhere = Relocation {
            ids: vec![50],
            from: Topic::new(FORUM, "ships"),
            to: Topic::new(OPEN, "ships"),
            is_whole: true,
            is_lost: false,
        };
        org.unread.relocate(&elsewhere);
        assert_eq!(org.unread.mentions(&channel()), 1);
    }

    #[test]
    fn what_is_read_and_unread_elsewhere_shows_here() {
        let mut org = org(vec![unread(50, OPEN, "boats"), unread(51, OPEN, "boats")]);
        hear(&mut org, Event::Unread(Change::Read(vec![50])));
        assert_eq!(org.unread.first(&channel()), Some(51));
        hear(&mut org, Event::Unread(Change::AllRead));
        assert_eq!(org.unread.first(&channel()), None);
        let again = vec![mention(50, OPEN, "boats")];
        hear(&mut org, Event::Unread(Change::Unread(again)));
        assert_eq!(org.tally(&topic("boats")).mentions, 1);
    }

    fn refused() -> Error {
        Error::Missing("a reason")
    }

    #[test]
    fn what_the_server_did_not_hear_is_read_and_told_again() {
        let messages = || (50..53).map(|id| unread(id, OPEN, "boats")).collect();
        let mut org = org(messages());
        let _ = org.read(&topic("boats"), 51);
        assert_eq!(org.unread.told, Some(vec![50, 51]));
        assert_eq!(org.unread.first(&channel()), Some(52));
        // What is read meanwhile waits for the answer.
        let _ = org.read(&topic("boats"), 52);
        assert_eq!(org.unread.told, Some(vec![50, 51]));
        let _ = org.update_unread(Message::Told(Err(refused())));
        assert_eq!(org.unread.told, None);

        // The server still has them as unread when the connection is back.
        let mut initial = Initial::default();
        initial.self_user_id = 1;
        initial.unread = messages();
        let _ = org.connect(initial);
        assert_eq!(org.unread.first(&channel()), None);
        assert_eq!(org.unread.told, Some(vec![50, 51, 52]));
        let _ = org.update_unread(Message::Told(Ok(())));
        assert!(org.unread.unconfirmed.is_empty());
        org.unread.reset(messages());
        assert_eq!(org.unread.first(&channel()), Some(50));
    }

    #[test]
    fn older_messages_that_a_server_names_later_are_hidden_too() {
        let mut org = org(vec![]);
        org.unread.fresh.restore(fresh::Start::due(0));
        let mut connect = |ids: &[i64], is_cut| {
            let mut initial = Initial::default();
            initial.self_user_id = 1;
            initial.unread = ids.iter().map(|id| unread(*id, OPEN, "boats")).collect();
            initial.is_unread_cut = is_cut;
            let _ = org.connect(initial);
            org.unread.after(&channel(), 0)
        };
        assert_eq!(connect(&[50, 51], true), [0_i64; 0]);
        // One of them was read, so there is room for another.
        assert_eq!(connect(&[49, 51, 52], true), [52]);
        assert_eq!(connect(&[48, 49, 52], false), [52]);
    }

    #[test]
    fn a_message_marked_as_unread_is_not_told_as_read_again() {
        let mut org = org(vec![unread(50, OPEN, "boats")]);
        let _ = org.read(&channel(), 50);
        let again = Change::Unread(vec![unread(50, OPEN, "boats")]);
        hear(&mut org, Event::Unread(again));
        let _ = org.update_unread(Message::Told(Err(refused())));
        let _ = org.update_unread(Message::Retry);
        assert_eq!(org.unread.told, None);
        assert_eq!(org.unread.first(&channel()), Some(50));
    }

    #[test]
    fn a_server_that_fails_is_asked_less_and_less() {
        let mut state = State::default();
        let mut waits = (0..12).map(|_| state.settle(&Err(refused())).unwrap());
        assert_eq!(waits.next(), Some(Duration::from_secs(2)));
        assert_eq!(waits.next(), Some(Duration::from_secs(4)));
        assert_eq!(waits.last(), Some(Duration::from_secs(300)));
    }
}
