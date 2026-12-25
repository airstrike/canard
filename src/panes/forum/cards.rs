//! The messages that the cards of a forum show, loaded while the cards are
//! visible.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use canard_client::error::Error;
use canard_client::{Client, api, event_queue};
use canard_model::message;
use canard_model::reaction::Reaction;
use canard_model::topic::{Name, Topic};
use ui::runtime::Task;

use crate::panes::chat::{content, reactions};
use crate::panes::relocation::Relocation;
use crate::panes::stream::layouts::Layout;

/// How many cards load at the same time.
const MAX_LOADING: usize = 4;

/// How many cards may load within a [`WINDOW`]. A card can take two requests,
/// and Zulip allows 200 requests in a minute for the whole app.
const MAX_REQUESTS: usize = 60;
const WINDOW: Duration = Duration::from_secs(60);

/// How many answers of a topic are counted at most.
const MAX_ANSWERS: u32 = 50;

/// The layout of a forum is chosen from this many of its newest posts, and only
/// if at least `MIN` of them could be loaded.
const SAMPLE: usize = 5;
const MIN: usize = 3;

/// The messages of a topic after its first one.
#[derive(Debug, Clone, Default)]
pub struct Answers {
    /// The senders of the loaded messages, by message id.
    senders: BTreeMap<i64, i64>,
    /// Whether the topic has more messages than the loaded ones.
    has_more: bool,
}

impl Answers {
    /// The number of answers as text, with a "+" if there are more.
    pub fn label(&self) -> String {
        let more = if self.has_more { "+" } else { "" };
        format!("{}{more}", self.senders.len())
    }

    /// The number of messages as text, including the first one.
    pub fn messages(&self) -> String {
        match self.senders.len() {
            0 => "1 Message".to_owned(),
            count if self.has_more => format!("{count}+ Messages"),
            count => format!("{} Messages", count + 1),
        }
    }
}

/// The first message of a topic. `None` in `Ready` if the topic has no
/// messages.
pub enum Post {
    Loading,
    Ready(Option<Box<message::Message>>),
    Failed,
}

/// The result of loading a card.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub stream_id: i64,
    pub topic: Name,
    pub result: Result<Preview, Error>,
}

/// The messages that a card shows.
#[derive(Debug, Clone)]
pub struct Preview {
    pub first: Option<Box<message::Message>>,
    /// The newest message, unless it was known before or is the first one.
    pub newest: Option<Box<message::Message>>,
    pub answers: Answers,
}

/// The loaded messages of each card, and the cards that are waiting to load.
#[derive(Default)]
pub struct Cards {
    posts: HashMap<(i64, Name), Post>,
    /// The newest known message of each topic.
    latest: HashMap<(i64, Name), Box<message::Message>>,
    /// The cards that are waiting to load.
    queue: VecDeque<(i64, Topic)>,
    /// The answers of the topics whose first message is loaded.
    answers: HashMap<(i64, Name), Answers>,
    loading: HashSet<(i64, Name)>,
    /// The start times of the most recent loads.
    requests: VecDeque<Instant>,
}

impl Cards {
    /// The first message of a topic, if it was requested.
    pub fn post(&self, stream_id: i64, topic: &Name) -> Option<&Post> {
        self.posts.get(&(stream_id, topic.clone()))
    }

    /// The message with this id, if it is the first one of a topic.
    pub fn message(&self, id: i64) -> Option<&message::Message> {
        let mut starts = self.posts.values().filter_map(|post| match post {
            Post::Ready(first) => first.as_deref(),
            Post::Loading | Post::Failed => None,
        });
        starts.find(|message| message.id == id)
    }

    /// The time of the newest known message of a topic.
    pub fn activity(&self, stream_id: i64, topic: &Name) -> Option<i64> {
        self.latest(stream_id, topic).map(|newest| newest.timestamp)
    }

    /// The newest known message of a topic.
    pub fn latest(&self, stream_id: i64, topic: &Name) -> Option<&message::Message> {
        let newest = self.latest.get(&(stream_id, topic.clone()));
        newest.map(Box::as_ref)
    }

    /// Everyone who is known to have written in a topic, starting with its
    /// author.
    pub fn people(&self, stream_id: i64, topic: &Name) -> Vec<i64> {
        let Some(Post::Ready(Some(first))) = self.post(stream_id, topic) else {
            return Vec::new();
        };
        let answers = self.answers(stream_id, topic);
        let answers = answers.into_iter().flat_map(|it| it.senders.values());
        let latest = self.latest(stream_id, topic).map(|it| &it.sender_id);
        let mut people = Vec::new();
        for id in [&first.sender_id].into_iter().chain(answers).chain(latest) {
            if !people.contains(id) {
                people.push(*id);
            }
        }
        people
    }

    /// The answers to a post, if they are loaded.
    pub fn answers(&self, stream_id: i64, topic: &Name) -> Option<&Answers> {
        self.answers.get(&(stream_id, topic.clone()))
    }

    /// The layout that suits a forum with these topics: a gallery if most of
    /// the newest posts have pictures. `None` while they are loading, or if too
    /// few could be loaded.
    pub fn fitting(&self, stream_id: i64, topics: &[Topic], server: &str) -> Option<Layout> {
        let mut newest: Vec<&Topic> = topics.iter().collect();
        newest.sort_by_key(|topic| std::cmp::Reverse(topic.max_id));
        let mut found = 0;
        let mut with_pictures = 0;
        for topic in newest.into_iter().take(SAMPLE) {
            match self.post(stream_id, &topic.name)? {
                Post::Loading => return None,
                Post::Ready(Some(first)) => {
                    found += 1;
                    with_pictures += usize::from(content::has_media(&first.content, server));
                }
                Post::Ready(None) | Post::Failed => {}
            }
        }
        (found >= MIN).then_some(if 2 * with_pictures > found {
            Layout::Gallery
        } else {
            Layout::List
        })
    }

    /// Reset the cards that are waiting or failed, so that they load when they
    /// are shown again.
    pub fn leave(&mut self) {
        for (stream_id, topic) in self.queue.drain(..) {
            self.posts.remove(&(stream_id, topic.name));
        }
        self.posts.retain(|_, post| !matches!(post, Post::Failed));
    }

    /// Load the first messages of these topics, skipping those that were
    /// requested before.
    pub fn request<'a>(
        &mut self,
        stream_id: i64,
        topics: impl IntoIterator<Item = &'a Topic>,
        client: &Client,
    ) -> Task<Loaded> {
        for topic in topics {
            if self.post(stream_id, &topic.name).is_none() {
                let key = (stream_id, topic.name.clone());
                self.posts.insert(key, Post::Loading);
                self.queue.push_back((stream_id, topic.clone()));
            }
        }
        self.load(Some(client))
    }

    /// A card scrolled into view.
    pub fn show(&mut self, stream_id: i64, topic: Topic, client: Option<&Client>) -> Task<Loaded> {
        let known = self.post(stream_id, &topic.name);
        if !matches!(known, Some(Post::Loading | Post::Ready(_))) {
            let key = (stream_id, topic.name.clone());
            self.posts.insert(key, Post::Loading);
            self.queue.push_back((stream_id, topic));
        }
        self.load(client)
    }

    /// A card left the view.
    pub fn hide(&mut self, stream_id: i64, name: &Name) {
        let before = self.queue.len();
        self.queue
            .retain(|(stream, topic)| *stream != stream_id || topic.name != *name);
        if self.queue.len() < before {
            self.posts.remove(&(stream_id, name.clone()));
        }
    }

    /// Handle the result of loading a card, and load the next ones.
    pub fn finish(&mut self, loaded: Loaded, client: Option<&Client>) -> Task<Loaded> {
        let key = (loaded.stream_id, loaded.topic);
        self.loading.remove(&key);
        let post = match loaded.result {
            Ok(preview) => {
                self.record(preview.first.iter().chain(&preview.newest).map(Box::as_ref));
                let mut answers = preview.answers;
                // A new message can have arrived while the answers were
                // loading.
                let newest = self.latest.get(&key);
                let newest = newest.map(|newest| (newest.id, newest.sender_id));
                let first = preview.first.as_ref().map(|first| first.id);
                if !answers.has_more && newest.map(|(id, _)| id) > first {
                    answers.senders.extend(newest);
                }
                self.answers.insert(key.clone(), answers);
                Post::Ready(preview.first)
            }
            Err(err) => {
                tracing::warn!("Failed to load the start of a topic: {err}");
                Post::Failed
            }
        };
        self.posts.insert(key, post);
        self.load(client)
    }

    /// Load the cards that are waiting, up to [`MAX_LOADING`] at a time.
    fn load(&mut self, client: Option<&Client>) -> Task<Loaded> {
        let Some(client) = client else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        while self.loading.len() < MAX_LOADING
            && let Some((stream_id, topic)) = self.queue.pop_front()
        {
            let key = (stream_id, topic.name.clone());
            let knows_newest = self
                .latest
                .get(&key)
                .is_some_and(|newest| newest.id >= topic.max_id);
            self.loading.insert(key);
            let client = client.clone();
            let wait = self.wait();
            tasks.push(Task::future(async move {
                tokio::time::sleep(wait).await;
                let result = preview(&client, stream_id, &topic, knows_newest).await;
                Loaded {
                    stream_id,
                    topic: topic.name,
                    result,
                }
            }));
        }
        Task::batch(tasks)
    }

    /// How long the next card has to wait to stay below the rate limit of the
    /// server.
    fn wait(&mut self) -> Duration {
        let now = Instant::now();
        while self
            .requests
            .front()
            .is_some_and(|time| now.saturating_duration_since(*time) > WINDOW)
        {
            self.requests.pop_front();
        }
        let before = self.requests.len().checked_sub(MAX_REQUESTS);
        let at = before.and_then(|index| self.requests.get(index));
        let at = at.map_or(now, |time| (*time + WINDOW).max(now));
        self.requests.push_back(at);
        at.saturating_duration_since(now)
    }

    /// Update the newest message and the answers of the topics of these
    /// messages.
    pub fn record<'a>(&mut self, messages: impl IntoIterator<Item = &'a message::Message>) {
        for message in messages {
            let Some(stream_id) = message.stream_id else {
                continue;
            };
            let key = (stream_id, message.topic.clone());
            if let Some(Post::Ready(Some(first))) = self.posts.get(&key)
                && first.id < message.id
                && let Some(answers) = self.answers.get_mut(&key)
                && !answers.has_more
            {
                answers.senders.insert(message.id, message.sender_id);
            }
            let newest = self.latest.get(&key);
            if newest.is_none_or(|newest| newest.id <= message.id) {
                self.latest.insert(key, Box::new(message.clone()));
            }
        }
    }

    /// All copies of the message with this id: as the first message of a topic,
    /// and as the newest one.
    fn shown_messages(&mut self, id: i64) -> impl Iterator<Item = &mut message::Message> {
        let starts = self.posts.values_mut().filter_map(|post| match post {
            Post::Ready(first) => first.as_mut(),
            Post::Loading | Post::Failed => None,
        });
        let messages = starts.chain(self.latest.values_mut()).map(Box::as_mut);
        messages.filter(move |message| message.id == id)
    }

    /// Apply an edit of a message.
    pub fn edit(&mut self, id: i64, content: &str) {
        for message in self.shown_messages(id) {
            content.clone_into(&mut message.content);
        }
    }

    /// Apply a rename of a topic, and reload the cards of topics that lost or
    /// gained messages. `joins` says whether the new topic existed before.
    pub fn relocate(
        &mut self,
        relocation: &Relocation,
        joins: bool,
        client: &Client,
    ) -> Task<Loaded> {
        if relocation.is_respelled() {
            return Task::none();
        }
        let Relocation { from, to, .. } = relocation;
        let old = (from.stream_id, from.name.clone());
        let new = (to.stream_id, to.name.clone());
        // If only some messages moved, only the server knows the newest one of
        // each topic.
        let latest = self.latest.remove(&old).filter(|_| relocation.is_whole);
        let known = self.latest.remove(&new).filter(|_| relocation.is_whole);
        let latest = latest.into_iter().chain(known).max_by_key(|it| it.id);
        self.latest.extend(latest.map(|it| (new.clone(), it)));
        if relocation.is_whole {
            self.queue
                .retain(|(stream_id, topic)| (*stream_id, &topic.name) != (old.0, &old.1));
            let post = self.posts.remove(&old);
            let answers = self.answers.remove(&old);
            // A card that was still loading loads again with the new name.
            if let Some(post) = post
                && !joins
                && !matches!(post, Post::Loading)
                && !self.posts.contains_key(&new)
            {
                self.answers.extend(answers.map(|it| (new.clone(), it)));
                self.posts.insert(new, post);
                return Task::none();
            }
        }
        for key in [old, new] {
            if let Some(post) = self.posts.get_mut(&key) {
                *post = Post::Loading;
                self.reload(key);
            }
        }
        self.load(Some(client))
    }

    /// Queue a card to load again. The id of its newest message is not known.
    fn reload(&mut self, (stream_id, name): (i64, Name)) {
        let max_id = i64::MAX;
        self.queue.push_back((stream_id, Topic { name, max_id }));
    }

    /// Apply an added or removed reaction.
    pub fn react(&mut self, id: i64, reaction: Reaction, op: event_queue::reaction::Op) {
        for message in self.shown_messages(id) {
            reactions::apply(message, reaction.clone(), op);
        }
    }

    /// Remove deleted messages, and reload the cards that showed them. Returns
    /// the channels of those cards, because their topics can be gone.
    pub fn delete(&mut self, ids: &[i64], client: &Client) -> (Vec<i64>, Task<Loaded>) {
        let mut lost: Vec<(i64, Name)> = Vec::new();
        self.latest.retain(|key, latest| {
            let is_there = !ids.contains(&latest.id);
            if !is_there {
                lost.push(key.clone());
            }
            is_there
        });
        for (key, post) in &mut self.posts {
            if matches!(post, Post::Ready(Some(first)) if ids.contains(&first.id)) {
                *post = Post::Loading;
                if !lost.contains(key) {
                    lost.push(key.clone());
                }
            }
        }
        for answers in self.answers.values_mut() {
            answers.senders.retain(|id, _| !ids.contains(id));
        }
        let channels = lost.iter().map(|(stream_id, _)| *stream_id).collect();
        for key in lost {
            if self.posts.contains_key(&key) {
                self.reload(key);
            }
        }
        (channels, self.load(Some(client)))
    }
}

async fn preview(
    client: &Client,
    stream_id: i64,
    topic: &Topic,
    knows_newest: bool,
) -> Result<Preview, Error> {
    let count = 1 + MAX_ANSWERS;
    let start = api::message::start_of_topic(client, stream_id, topic.name.as_str(), count).await?;
    let mut messages = start.messages.into_iter();
    let first = messages.next();
    let answers: Vec<message::Message> = messages.collect();
    let last = answers.last().filter(|_| start.has_newest).cloned();
    let answers = answers.iter();
    let answers = Answers {
        senders: answers.map(|it| (it.id, it.sender_id)).collect(),
        has_more: !start.has_newest,
    };
    let is_only = first
        .as_ref()
        .is_some_and(|message| message.id >= topic.max_id);
    let newest = if knows_newest || is_only {
        None
    } else if last.is_some() {
        last
    } else {
        api::message::newest_of_topic(client, stream_id, topic.name.as_str()).await?
    };
    Ok(Preview {
        first: first.map(Box::new),
        newest: newest.map(Box::new),
        answers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::panes::relocation;

    const FORUM: i64 = 2;

    /// A client of a server that does not answer.
    fn nowhere() -> Client {
        Client::new("http://127.0.0.1:1", "a@b.example", "none")
    }

    fn topic(index: usize) -> Topic {
        Topic {
            name: index.to_string().into(),
            max_id: 9,
        }
    }

    #[test]
    fn only_a_few_cards_load_at_a_time_and_hidden_ones_never_do() {
        let client = nowhere();
        let mut cards = Cards::default();
        for index in 0..10 {
            let _ = cards.show(FORUM, topic(index), Some(&client));
        }
        assert_eq!(cards.loading.len(), MAX_LOADING);
        cards.hide(FORUM, &"4".into());
        let failed = Loaded {
            stream_id: FORUM,
            topic: "0".into(),
            result: Err(fixture::lost()),
        };
        let _ = cards.finish(failed, Some(&client));
        assert_eq!(cards.loading.len(), MAX_LOADING);
        assert!(cards.loading.contains(&(FORUM, "5".into())));
        assert!(!cards.loading.contains(&(FORUM, "4".into())));
    }

    #[test]
    fn a_card_that_waited_when_the_forum_was_left_loads_on_return() {
        let client = nowhere();
        let mut cards = Cards::default();
        for index in 0..=MAX_LOADING {
            let _ = cards.show(FORUM, topic(index), Some(&client));
        }
        let last = topic(MAX_LOADING);
        cards.leave();
        assert!(cards.post(FORUM, &last.name).is_none());
        let _ = cards.show(FORUM, last, Some(&client));
        assert_eq!(cards.queue.len(), 1);
    }

    #[tokio::test]
    async fn answers_are_counted_and_followed() {
        const PROJECTS: i64 = 20;
        const NAME: &str = "Slipway camera, mark two";

        let (_server, client) = fixture::server().await;
        let shown = Topic {
            name: NAME.into(),
            max_id: i64::MAX,
        };
        let mut cards = Cards::default();
        let task = cards.show(PROJECTS, shown, Some(&client));
        for loaded in ui::testing::finish(task).await {
            let _ = cards.finish(loaded, Some(&client));
        }
        let label = |cards: &Cards| cards.answers(PROJECTS, &NAME.into()).unwrap().label();
        assert_eq!(label(&cards), "2");

        let mut answer = fixture::message(1_000_000, 1, NAME, fixture::NOW, "And now?");
        answer.stream_id = Some(PROJECTS);
        cards.record([&answer, &answer]);
        assert_eq!(label(&cards), "3");
        assert_eq!(cards.latest(PROJECTS, &NAME.into()).unwrap().id, answer.id);
        assert!(cards.people(PROJECTS, &NAME.into()).contains(&1));
        let (channels, task) = cards.delete(&[answer.id], &client);
        assert_eq!(channels, [PROJECTS]);
        assert_eq!(label(&cards), "2");
        assert!(cards.latest(PROJECTS, &NAME.into()).is_none());
        for loaded in ui::testing::finish(task).await {
            let _ = cards.finish(loaded, Some(&client));
        }
        assert!(
            cards.latest(PROJECTS, &NAME.into()).is_some(),
            "the one before"
        );
    }

    #[test]
    fn a_forum_is_a_gallery_when_most_of_its_newest_posts_have_pictures() {
        const SERVER: &str = "https://chat.example.com";
        const PICTURE: &str = "[a.png](/user_uploads/2/a.png)";

        let topics: Vec<Topic> = (0..7)
            .map(|index| Topic {
                name: index.to_string().into(),
                max_id: index,
            })
            .collect();
        let fitting = |contents: &[&str]| {
            let mut cards = Cards::default();
            for (topic, content) in topics.iter().rev().zip(contents) {
                let first = fixture::message(topic.max_id, 1, topic.name.as_str(), 100, content);
                let post = Post::Ready(Some(Box::new(first)));
                cards.posts.insert((FORUM, topic.name.clone()), post);
            }
            cards.fitting(FORUM, &topics, SERVER)
        };
        let video = "[a.mp4](/user_uploads/2/a.mp4)";
        assert_eq!(
            fitting(&[PICTURE, "x", video, "y", PICTURE]),
            Some(Layout::Gallery)
        );
        assert_eq!(
            fitting(&[PICTURE, "x", "z", "y", PICTURE]),
            Some(Layout::List)
        );
        assert_eq!(fitting(&[PICTURE; 4]), None, "one is still loading");
        assert_eq!(Cards::default().fitting(FORUM, &[], SERVER), None);
    }

    #[test]
    fn a_card_takes_the_new_name_of_its_topic() {
        let mut cards = Cards::default();
        let first = fixture::message(1, 1, "boats", 100, "A leak");
        let latest = Box::new(first.clone());
        cards.latest.insert((FORUM, "boats".into()), latest);
        let post = Post::Ready(Some(Box::new(first)));
        cards.posts.insert((FORUM, "boats".into()), post);
        let relocation = Relocation {
            ids: vec![1],
            from: relocation::Topic::new(FORUM, "boats"),
            to: relocation::Topic::new(FORUM, "\u{2714} boats"),
            is_whole: true,
            is_unsubscribed: false,
        };
        let _ = cards.relocate(&relocation, false, &nowhere());
        let new = "\u{2714} boats";
        assert!(matches!(
            cards.post(FORUM, &new.into()),
            Some(Post::Ready(Some(_)))
        ));
        assert_eq!(cards.activity(FORUM, &new.into()), Some(100));
        assert_eq!(cards.posts.len(), 1);
    }

    #[test]
    fn a_topic_that_joins_another_does_not_take_its_start_along() {
        let mut cards = Cards::default();
        let first = message::Message {
            stream_id: Some(FORUM),
            ..fixture::message(5, 1, "boats", 100, "A leak")
        };
        cards.record([&first]);
        let post = Post::Ready(Some(Box::new(first)));
        cards.posts.insert((FORUM, "boats".into()), post);
        let relocation = Relocation {
            ids: vec![5],
            from: relocation::Topic::new(FORUM, "boats"),
            to: relocation::Topic::new(FORUM, "ships"),
            is_whole: true,
            is_unsubscribed: false,
        };
        let _ = cards.relocate(&relocation, true, &nowhere());
        assert!(cards.post(FORUM, &"boats".into()).is_none());
        assert!(
            cards.post(FORUM, &"ships".into()).is_none(),
            "it is asked for"
        );
        assert_eq!(cards.latest(FORUM, &"ships".into()).unwrap().id, 5);
    }

    #[test]
    fn no_more_cards_load_in_a_minute_than_a_server_allows() {
        let mut cards = Cards::default();
        let waits: Vec<Duration> = (0..=2 * MAX_REQUESTS).map(|_| cards.wait()).collect();
        assert!(waits[..MAX_REQUESTS].iter().all(Duration::is_zero));
        let minute = WINDOW - Duration::from_secs(5);
        assert!(waits[MAX_REQUESTS] > minute, "{:?}", waits[MAX_REQUESTS]);
        assert!(waits[2 * MAX_REQUESTS] > 2 * minute);
    }
}
