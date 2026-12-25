//! The unread messages, and marking messages as read on the server.

pub mod hidden;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use canard_client::error::Error;
use canard_client::event_queue::unread::{self, Change};
use canard_client::{Client, api};
use canard_model::message;
use canard_model::people::People;
use ui::runtime::Task;

use super::{Org, disk};
use crate::panes::chat::Place;
use crate::panes::relocation::Relocation;

/// A message about the unread state.
#[derive(Debug, Clone)]
pub enum Message {
    /// The server responded to the request to mark messages as read.
    Sent(Result<(), Error>),
    /// The pause after a failure is over.
    Retry,
    /// The server responded with the unread messages that mention the user or
    /// everyone.
    Mentions(Result<Vec<message::Message>, Error>),
}

/// The unread state of a conversation, a channel or an organization.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    /// Whether there are unread messages that are not muted.
    pub is_unread: bool,
    /// The number of unread messages that mention the user, including muted
    /// ones.
    pub mentions: usize,
}

/// The unread messages of an organization.
#[derive(Default)]
pub struct State {
    conversations: BTreeMap<unread::Place, Conversation>,
    /// The conversation of each unread message.
    places: HashMap<i64, unread::Place>,
    mentions: BTreeSet<i64>,
    /// Messages that were read in this app, until the server has confirmed it.
    unconfirmed: BTreeSet<i64>,
    /// The ids in the running request.
    sent: Option<Vec<i64>>,
    /// The number of failed requests in a row.
    failures: u32,
    /// The messages that were unread when the account was added. They are not
    /// included in the fields above.
    pub hidden: hidden::State,
    /// The state of `hidden` as it is on disk.
    saved: Option<hidden::Start>,
}

#[derive(Default)]
struct Conversation {
    /// The topic with its original upper and lower case. Empty for direct
    /// conversations.
    name: String,
    ids: BTreeSet<i64>,
}

impl State {
    /// Replace the unread messages with those that the server sends when a
    /// connection starts. Messages that were read in this app stay read, even
    /// if the server doesn't know that yet.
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

    /// Hide mentions of everyone, after the server has sent the flags of these
    /// messages.
    fn hide(&mut self, mentions: &[message::Message]) {
        for id in self.hidden.resolve(mentions) {
            if let Some(place) = self.places.get(&id).cloned() {
                self.remove(id);
                self.hidden.hide(unread::Message {
                    id,
                    place,
                    is_mention: true,
                });
            }
        }
    }

    /// Handle a new message. `me` is the id of the signed-in user.
    pub fn receive(&mut self, message: &message::Message, me: i64, is_muted: bool) {
        let has = |name: &str| message.flags.iter().any(|flag| flag == name);
        if has("read") || message.sender_id == me {
            return;
        }
        let Some(place) = message.place() else {
            return;
        };
        // In a muted channel or topic, a mention of everyone doesn't count as a
        // mention.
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

    /// Handle messages that were marked as read or unread, in this app or
    /// another one.
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Read(ids) => self.forget(&ids),
            Change::AllRead => {
                self.unconfirmed.clear();
                self.hidden.clear();
                self.reset(Vec::new());
            }
            Change::Unread(messages) => {
                for message in messages {
                    self.unconfirmed.remove(&message.id);
                    self.hidden.forget(message.id);
                    self.insert(message);
                }
            }
        }
    }

    /// Remove messages that were deleted, or that the server reports as read.
    pub fn forget(&mut self, ids: &[i64]) {
        for id in ids {
            self.unconfirmed.remove(id);
            self.hidden.forget(*id);
            self.remove(*id);
        }
    }

    /// Handle messages that were moved to another topic.
    pub fn relocate(&mut self, relocation: &Relocation) {
        self.hidden.relocate(relocation);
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

    /// Remove the messages of a channel that the user unsubscribed from.
    pub fn leave(&mut self, stream_id: i64) {
        self.hidden.leave(stream_id);
        let removed = self.after(&Place::channel(stream_id), 0);
        self.forget(&removed);
    }

    /// The oldest unread message of a conversation or channel.
    pub fn first(&self, place: &Place) -> Option<i64> {
        let first = self.within(place).filter_map(|it| it.ids.first());
        first.min().copied()
    }

    /// Whether a message is unread and in this conversation or channel.
    pub fn has(&self, place: &Place, id: i64) -> bool {
        self.within(place).any(|it| it.ids.contains(&id))
    }

    /// Whether a message is unread, in any conversation.
    pub fn is_unread(&self, id: i64) -> bool {
        self.places.contains_key(&id)
    }

    /// The conversation of an unread message. If the message was moved, this is
    /// the new one.
    pub fn place_of(&self, id: i64) -> Option<&unread::Place> {
        self.places.get(&id)
    }

    /// The unread messages of a conversation or channel that are newer than
    /// this one, in order.
    pub fn after(&self, place: &Place, id: i64) -> Vec<i64> {
        let newer = self.within(place);
        let newer = newer.flat_map(|it| it.ids.range(id.saturating_add(1)..));
        let mut newer: Vec<i64> = newer.copied().collect();
        newer.sort_unstable();
        newer
    }

    /// The topics of a channel that have unread messages, with the id of the
    /// newest one.
    pub fn topics(&self, stream_id: i64) -> impl Iterator<Item = (&str, i64)> {
        let topics = self.of_channel(stream_id);
        topics.filter_map(|it| Some((it.name.as_str(), *it.ids.last()?)))
    }

    /// The number of unread messages in a conversation or channel that mention
    /// the user.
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

    /// The number of unread messages in a direct conversation.
    pub fn count(&self, people: &People) -> usize {
        let direct = unread::Place::Direct(people.clone());
        let conversation = self.conversations.get(&direct);
        conversation.map_or(0, |it| it.ids.len())
    }

    /// The number of unread messages in all direct conversations.
    pub fn direct(&self) -> usize {
        let conversations = self.conversations.iter();
        let direct = conversations.filter(|(at, _)| matches!(at, unread::Place::Direct(_)));
        direct.map(|(_, it)| it.ids.len()).sum()
    }

    /// The oldest message of a conversation or channel that is unread on the
    /// server, including hidden ones.
    pub fn oldest(&self, place: &Place) -> Option<i64> {
        let hidden = self.hidden.within(place);
        let hidden = hidden.filter(|id| !self.unconfirmed.contains(id)).min();
        self.first(place).into_iter().chain(hidden).min()
    }

    /// Mark a conversation or channel as read, up to the message `last`. This
    /// includes hidden messages. They stay in the hidden list until the server
    /// has confirmed it.
    fn read(&mut self, place: &Place, last: i64) {
        let hidden = self.hidden.within(place).filter(|id| *id <= last);
        self.unconfirmed.extend(hidden);
        let mut read = self.after(place, 0);
        read.retain(|id| *id <= last);
        for id in read {
            self.remove(id);
            self.unconfirmed.insert(id);
        }
    }

    /// The ids for the next request. `None` if a request is running or there is
    /// nothing to report.
    fn batch(&mut self) -> Option<Vec<i64>> {
        /// The most messages in one request.
        const BATCH: usize = 1000;

        if self.sent.is_some() || self.unconfirmed.is_empty() {
            return None;
        }
        let ids: Vec<i64> = self.unconfirmed.iter().take(BATCH).copied().collect();
        self.sent = Some(ids.clone());
        Some(ids)
    }

    /// Handle the result of a request. After a failure, returns the time to
    /// wait before the next one.
    fn finish(&mut self, result: &Result<(), Error>) -> Option<Duration> {
        /// The wait after the first failure and the longest wait, in seconds.
        const FIRST: u64 = 2;
        const LONGEST: u64 = 300;

        let sent = self.sent.take().unwrap_or_default();
        match result {
            Ok(()) => {
                self.failures = 0;
                for id in sent {
                    // If the user marked the message as unread in the meantime,
                    // it is not in the list any more.
                    if self.unconfirmed.remove(&id) {
                        self.hidden.forget(id);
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
                    // Zulip ignores upper and lower case in topic names.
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

    /// Returns whether the message was unread.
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
    /// The unread state of a conversation or channel. Direct messages count
    /// like mentions.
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
            is_unread: is_unread && !self.alerts.local.is_muted,
            mentions: self.unread.mentions(place),
        }
    }

    /// The number of unread direct messages and mentions, including muted ones.
    pub fn personal(&self) -> usize {
        let conversations = self.unread.conversations.iter();
        let counts = conversations.map(|(place, conversation)| match place {
            unread::Place::Direct(_) => conversation.ids.len(),
            _ => conversation.ids.intersection(&self.unread.mentions).count(),
        });
        counts.sum()
    }

    /// The unread state of all channels together.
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

    /// Replace the unread messages with those that the server sends. If
    /// `is_cut`, the list only contains the newest ones. At the first
    /// connection of an account, all messages in channels are hidden, except
    /// mentions of the user.
    pub(super) fn sort_unread(
        &mut self,
        unread: Vec<unread::Message>,
        is_cut: bool,
    ) -> Task<Message> {
        /// The most mentions to request. Nobody catches up with more than that.
        const MAX: u32 = 1000;

        let shown = self.unread.hidden.sort(unread, is_cut);
        self.unread.reset(shown);
        self.keep_unread();
        if !self.unread.hidden.is_unsure() {
            return Task::none();
        }
        // The server's list doesn't distinguish mentions of everyone from
        // mentions of the user.
        let client = self.client.clone();
        let mentions = async move {
            let narrow = r#"[{"operator": "is", "operand": "unread"},
                {"operator": "is", "operand": "mentioned"}]"#;
            let range = api::message::Range::newest(narrow, MAX);
            let page = api::message::get(&client, range).await;
            page.map(|page| page.messages)
        };
        Task::perform(mentions, Message::Mentions)
    }

    /// Save the hidden messages, if they changed.
    pub(super) fn keep_unread(&mut self) {
        if self.unread.saved.as_ref() != Some(self.unread.hidden.start()) {
            self.unread.saved = Some(self.unread.hidden.start().clone());
            disk::save(disk::UNREAD, &self.account, &self.unread.saved);
        }
    }

    /// Mark a conversation or channel as read, up to the message `last`. It is
    /// shown at once, before the server responds.
    pub fn read(&mut self, place: &Place, last: i64) -> Task<Message> {
        self.unread.read(place, last);
        self.send_read()
    }

    /// Report read messages to the server, unless a request is already running.
    pub fn send_read(&mut self) -> Task<Message> {
        // After a failure, the request is repeated after a pause anyway.
        if self.unread.failures > 0 {
            return Task::none();
        }
        self.send_read_now()
    }

    /// Like [`send_read`](Self::send_read), but without waiting for the pause
    /// after a failure.
    pub fn send_read_now(&mut self) -> Task<Message> {
        match self.unread.batch() {
            Some(ids) => Task::perform(request(self.client.clone(), ids), Message::Sent),
            None => Task::none(),
        }
    }

    /// Handle the response of the server, or repeat the request after a pause.
    pub fn update_unread(&mut self, message: Message) -> Task<Message> {
        let result = match message {
            Message::Sent(result) => result,
            Message::Retry => return self.send_read_now(),
            Message::Mentions(Ok(mentions)) => {
                self.unread.hide(&mentions);
                self.keep_unread();
                if let Some(panes) = &mut self.panes {
                    panes.chat.reading.revise(&self.unread);
                }
                return Task::none();
            }
            Message::Mentions(Err(error)) => {
                tracing::warn!("Mentions of everyone show until the next connection: {error}");
                return Task::none();
            }
        };
        let wait = self.unread.finish(&result);
        self.keep_unread();
        match (result, wait) {
            (Err(error), Some(wait)) => {
                tracing::debug!("Marking as read again in {wait:?}: {error}");
                let slept = async move { tokio::time::sleep(wait).await };
                Task::perform(slept, |()| Message::Retry)
            }
            _ => self.send_read_now(),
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
    use crate::fixture::{self, FORUM, OPEN};
    use crate::panes::relocation::Topic;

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

    fn receive(org: &mut Org, event: Event) {
        let _ = org.handle_event(event);
    }

    fn arrive(org: &mut Org, id: i64, sender: i64, flags: &[&str]) {
        let mut message = fixture::message(id, sender, "Boats", 100, "ahoy");
        message.flags = flags.iter().map(|&flag| flag.into()).collect();
        receive(org, Event::Message(message));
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
        receive(&mut org, Event::Message(message));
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
    fn muted_messages_do_not_count_but_mentions_do() {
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
        // An unmuted topic in a muted channel shows as unread.
        let _ = org.choose(topic("lunch"), Visibility::Unmuted);
        assert!(org.tally(&channel()).is_unread);
        // A mention of everyone in a muted topic doesn't count.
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
        receive(&mut org, moved(vec![50], Some(FORUM), "ships"));
        assert_eq!(org.unread.first(&topic("boats")), Some(51));
        assert_eq!(org.tally(&Place::topic(FORUM, "ships")).mentions, 1);
        receive(&mut org, moved(vec![49, 51], None, "Vessels"));
        assert_eq!(org.unread.first(&topic("boats")), None);
        let topics: Vec<_> = org.unread.topics(OPEN).collect();
        assert_eq!(topics, [("lunch", 52), ("Vessels", 51)]);

        let message_ids = vec![52];
        receive(&mut org, Event::DeleteMessage { message_ids });
        assert_eq!(org.unread.after(&channel(), 0), [51]);
        let gone = org.streams.iter().find(|it| it.id == OPEN).cloned();
        let left = Event::Subscription {
            op: subscription::Op::Remove,
            subscriptions: vec![gone.unwrap()],
        };
        receive(&mut org, left);
        assert_eq!(org.unread.after(&channel(), 0), [0_i64; 0]);
        assert_eq!(org.unread.mentions(&Place::channel(FORUM)), 1);
        // A topic with the same name in another channel is a different topic.
        let elsewhere = Relocation {
            ids: vec![50],
            from: Topic::new(FORUM, "ships"),
            to: Topic::new(OPEN, "ships"),
            is_whole: true,
            is_unsubscribed: false,
        };
        org.unread.relocate(&elsewhere);
        assert_eq!(org.unread.mentions(&channel()), 1);
    }

    #[test]
    fn what_is_read_and_unread_elsewhere_shows_here() {
        let mut org = org(vec![unread(50, OPEN, "boats"), unread(51, OPEN, "boats")]);
        receive(&mut org, Event::Unread(Change::Read(vec![50])));
        assert_eq!(org.unread.first(&channel()), Some(51));
        receive(&mut org, Event::Unread(Change::AllRead));
        assert_eq!(org.unread.first(&channel()), None);
        let again = vec![mention(50, OPEN, "boats")];
        receive(&mut org, Event::Unread(Change::Unread(again)));
        assert_eq!(org.tally(&topic("boats")).mentions, 1);
    }

    fn refused() -> Error {
        Error::Missing("a reason")
    }

    #[test]
    fn an_unconfirmed_message_stays_read_and_is_reported_again() {
        let messages = || (50..53).map(|id| unread(id, OPEN, "boats")).collect();
        let mut org = org(messages());
        let _ = org.read(&topic("boats"), 51);
        assert_eq!(org.unread.sent, Some(vec![50, 51]));
        assert_eq!(org.unread.first(&channel()), Some(52));
        // Messages that are read during a request are reported after the
        // response.
        let _ = org.read(&topic("boats"), 52);
        assert_eq!(org.unread.sent, Some(vec![50, 51]));
        let _ = org.update_unread(Message::Sent(Err(refused())));
        assert_eq!(org.unread.sent, None);

        // The server still lists them as unread after a reconnect.
        let mut initial = Initial::default();
        initial.self_user_id = 1;
        initial.unread = messages();
        let _ = org.connect(initial);
        assert_eq!(org.unread.first(&channel()), None);
        assert_eq!(org.unread.sent, Some(vec![50, 51, 52]));
        let _ = org.update_unread(Message::Sent(Ok(())));
        assert!(org.unread.unconfirmed.is_empty());
        org.unread.reset(messages());
        assert_eq!(org.unread.first(&channel()), Some(50));
    }

    #[test]
    fn older_messages_that_a_server_names_later_are_hidden_too() {
        let mut org = org(vec![]);
        org.unread.hidden.restore(hidden::Start::due(0));
        let mut connect = |ids: &[i64], is_cut| {
            let mut initial = Initial::default();
            initial.self_user_id = 1;
            initial.unread = ids.iter().map(|id| unread(*id, OPEN, "boats")).collect();
            initial.is_unread_cut = is_cut;
            let _ = org.connect(initial);
            org.unread.after(&channel(), 0)
        };
        assert_eq!(connect(&[50, 51], true), [0_i64; 0]);
        // Message 50 was read, so the server's list has room for the older
        // message 49.
        assert_eq!(connect(&[49, 51, 52], true), [52]);
        assert_eq!(connect(&[48, 49, 52], false), [52]);
    }

    #[test]
    fn a_message_marked_as_unread_is_not_reported_as_read_again() {
        let mut org = org(vec![unread(50, OPEN, "boats")]);
        let _ = org.read(&channel(), 50);
        let again = Change::Unread(vec![unread(50, OPEN, "boats")]);
        receive(&mut org, Event::Unread(again));
        let _ = org.update_unread(Message::Sent(Err(refused())));
        let _ = org.update_unread(Message::Retry);
        assert_eq!(org.unread.sent, None);
        assert_eq!(org.unread.first(&channel()), Some(50));
    }

    #[test]
    fn the_pause_between_failed_requests_gets_longer() {
        let mut state = State::default();
        let mut waits = (0..12).map(|_| state.finish(&Err(refused())).unwrap());
        assert_eq!(waits.next(), Some(Duration::from_secs(2)));
        assert_eq!(waits.next(), Some(Duration::from_secs(4)));
        assert_eq!(waits.last(), Some(Duration::from_secs(300)));
    }
}
