//! The channels of an organization and their topics, in the sidebar.

pub mod group;
pub mod joined;
mod kind;
pub mod layouts;
mod shape;

use std::collections::{HashMap, HashSet};

use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::folder::Folder;
use canard_model::message;
use canard_model::people::People;
use canard_model::stream::Stream;
use canard_model::topic;
use ui::Element;
use ui::component::switcher::Step;
use ui::component::{context, navigation, section, window};
use ui::runtime::Task;

use crate::app::chat::{self, Base, Pane, Place, Spot, time};
use crate::app::context::Target;
use crate::app::relocation::Relocation;
use crate::org;
use crate::shortcut;

pub use kind::{allows_chat, allows_topics, kind};
pub use shape::Shape;

/// What happens in the sidebar.
#[derive(Debug, Clone)]
pub enum Message {
    Select(i64),
    /// Open the direct conversation between these people.
    Converse(People),
    /// Open or collapse a group of channels.
    Toggle(group::Key),
    /// Open a topic of any channel, in place of that.
    SelectTopic {
        stream_id: i64,
        topic: String,
    },
    /// Open a topic beside its channel.
    Split {
        stream_id: i64,
        topic: String,
    },
    TopicsLoaded {
        stream_id: i64,
        topics: Result<Vec<topic::Topic>, Error>,
    },
    /// The topics that the signed-in person is part of were asked for.
    JoinedLoaded(Joined),
    /// Open a menu.
    Context(Target),
}

/// What the parent has to do.
pub enum Instruction {
    /// Go to a channel, to one of its topics or to a direct conversation.
    Open(Spot),
    /// These messages arrived, which other panes can learn from.
    Learn(Vec<message::Message>),
    /// The topics of a channel were loaded.
    TopicsUpdated { stream_id: i64, count: usize },
    /// What the cache holds of the channels changed.
    Persist,
    /// Open a menu.
    Context(Target),
}

/// The messages that say which topics the signed-in person is part of.
#[derive(Debug, Clone)]
pub struct Joined {
    /// Their own.
    pub own: Vec<message::Message>,
    /// The recent ones by everyone.
    pub recent: Vec<message::Message>,
}

/// What is known of the topics of a channel.
#[derive(Debug, Clone, Copy)]
pub enum Listing<'a> {
    Loading,
    Known(&'a [topic::Topic]),
    Failed,
}

impl<'a> Listing<'a> {
    /// The known topics, or none.
    pub fn topics(self) -> &'a [topic::Topic] {
        match self {
            Self::Known(topics) => topics,
            Self::Loading | Self::Failed => &[],
        }
    }
}

/// What is open and collapsed in the sidebar.
pub struct State {
    /// The channel or the direct conversation that is open.
    pub selected: Option<Base>,
    pub topics: HashMap<i64, Vec<topic::Topic>>,
    topics_requested: HashSet<i64>,
    /// How many topics each channel had when it was opened, or when they were
    /// first known.
    counts: HashMap<i64, usize>,
    /// The topic that all messages in the open channel went to, before there
    /// was a second one.
    sole: Option<String>,
    /// The channels whose topics could not be loaded.
    failed: HashSet<i64>,
    /// The topics the signed-in person takes part in.
    pub joined: joined::Topics,
    pub collapsed: group::Collapsed,
    /// Whether muted channels are left out, except for the open one.
    pub hides_muted: bool,
    /// How the posts of each forum are laid out.
    pub layouts: layouts::Layouts,
}

impl State {
    /// The channel that is open, if one is.
    pub fn channel(&self) -> Option<i64> {
        self.selected.as_ref().and_then(Base::channel)
    }

    /// The people of the direct conversation that is open, if one is.
    pub fn people(&self) -> Option<&People> {
        self.selected.as_ref().and_then(Base::people)
    }

    /// Whether the sidebar has a row for this channel.
    pub fn is_shown(&self, stream: &Stream) -> bool {
        !(self.hides_muted && stream.is_muted) || self.channel() == Some(stream.id)
    }

    /// The channel at the top of the sidebar. One in a collapsed group counts
    /// only while no other is in sight, and an archived one never.
    pub fn first(&self, streams: &[Stream], folders: &[Folder]) -> Option<i64> {
        let groups: Vec<_> = group::groups(streams, folders, |stream| self.is_shown(stream))
            .into_iter()
            .filter(|group| group.key != group::Key::Archived)
            .collect();
        groups
            .iter()
            .find(|group| group.title.is_none() || !self.collapsed.contains(group.key))
            .or(groups.first())
            .and_then(|group| group.streams.first())
            .map(|stream| stream.id)
    }

    /// Start with nothing open.
    pub fn new() -> Self {
        Self {
            selected: None,
            topics: HashMap::new(),
            counts: HashMap::new(),
            sole: None,
            failed: HashSet::new(),
            topics_requested: HashSet::new(),
            joined: joined::Topics::default(),
            collapsed: group::Collapsed::default(),
            hides_muted: false,
            layouts: layouts::Layouts::default(),
        }
    }

    /// Take in a new message, which may start a topic. Returns whether the
    /// topics that the signed-in person takes part in changed.
    pub fn record(&mut self, message: &message::Message, author: joined::Author) -> bool {
        if let Some(stream_id) = message.stream_id
            && let Some(topics) = self.topics.get_mut(&stream_id)
        {
            match topics.iter_mut().find(|topic| topic.name == message.topic) {
                Some(topic) => topic.max_id = topic.max_id.max(message.id),
                None => {
                    self.remember_sole(stream_id);
                    self.topics
                        .entry(stream_id)
                        .or_default()
                        .push(topic::Topic {
                            name: message.topic.clone(),
                            max_id: message.id,
                        });
                }
            }
        }
        self.joined.record(message, author)
    }

    /// Before the topics of the open channel change, remember which one its
    /// messages went to, so that they still do.
    fn remember_sole(&mut self, stream_id: i64) {
        if self.channel() != Some(stream_id) {
            return;
        }
        match self.topics.get(&stream_id).map(Vec::as_slice) {
            Some([]) => self.sole = Some(String::new()),
            Some([only]) => self.sole = Some(only.name.clone()),
            _ => {}
        }
    }

    /// The topic that all messages in this channel went to when it was
    /// opened, if it is open and had only one.
    fn sole(&self, stream_id: i64) -> Option<&str> {
        let sole = self.sole.as_deref();
        sole.filter(|_| self.channel() == Some(stream_id))
    }

    /// What is known of the topics of a channel.
    pub fn listing(&self, stream_id: i64) -> Listing<'_> {
        match self.topics.get(&stream_id) {
            Some(topics) => Listing::Known(topics),
            None if self.failed.contains(&stream_id) => Listing::Failed,
            None => Listing::Loading,
        }
    }

    /// Whether the topics of a channel should be loaded for the sidebar: the
    /// signed-in person takes part in some, and only their number is known.
    pub fn lacks_topics(&self, stream_id: i64) -> bool {
        !self.topics.contains_key(&stream_id)
            && !self.topics_requested.contains(&stream_id)
            && self.joined.has_channel(stream_id)
    }

    /// Load the topics of a channel, also when they are known.
    pub fn reload(&mut self, stream_id: i64, client: &Client) -> Task<Message> {
        self.topics_requested.insert(stream_id);
        self.failed.remove(&stream_id);
        let topics = load_topics(client.clone(), stream_id);
        Task::perform(topics, move |topics| Message::TopicsLoaded {
            stream_id,
            topics,
        })
    }

    /// Load the topics of up to `most` of these channels, of those that were
    /// not asked for yet.
    pub fn complete(
        &mut self,
        channels: impl IntoIterator<Item = i64>,
        most: usize,
        client: &Client,
    ) -> Task<Message> {
        let unknown = channels
            .into_iter()
            .filter(|id| !self.topics.contains_key(id) && !self.topics_requested.contains(id));
        let unknown: Vec<i64> = unknown.take(most).collect();
        Task::batch(unknown.into_iter().map(|id| self.reload(id, client)))
    }

    /// Catch up after the connection was gone: load the topics of the open
    /// channel again, and of the others when they are opened.
    pub fn resume(&mut self, client: &Client) -> Task<Message> {
        self.topics_requested.clear();
        match self.channel() {
            Some(stream_id) => self.reload(stream_id, client),
            None => Task::none(),
        }
    }

    /// Follow a topic that was renamed, or went to another channel.
    pub fn relocate(&mut self, relocation: &Relocation) {
        self.joined.relocate(relocation);
        let Relocation { from, to, .. } = relocation;
        if !relocation.is_whole {
            return;
        }
        self.remember_sole(from.stream_id);
        if self.sole(from.stream_id) == Some(&from.name) {
            self.sole = relocation.stays().then(|| to.name.clone());
        }
        let mut max_id = 0;
        if let Some(topics) = self.topics.get_mut(&from.stream_id) {
            topics.retain(|topic| {
                let is_old = topic.name == from.name;
                if is_old {
                    max_id = topic.max_id;
                }
                !is_old
            });
        }
        if let Some(topics) = self.topics.get_mut(&to.stream_id) {
            match topics.iter_mut().find(|topic| topic.name == to.name) {
                Some(topic) => topic.max_id = topic.max_id.max(max_id),
                None => topics.push(topic::Topic {
                    name: to.name.clone(),
                    max_id,
                }),
            }
        }
    }

    /// How many topics a channel had when it was opened, or else was last
    /// known to have.
    fn count(&self, org: &org::Org, stream_id: i64) -> usize {
        let cached = || org.topic_counts.get(&stream_id);
        self.counts
            .get(&stream_id)
            .or_else(cached)
            .copied()
            .unwrap_or_default()
    }

    /// Ask for the topics of these channels, and for the ones that the
    /// signed-in person takes part in. A channel that is opened meanwhile does
    /// not ask again.
    pub fn prefetch(&mut self, user_id: i64, channels: Vec<i64>, client: &Client) -> Task<Message> {
        let topics: Vec<Task<Message>> = channels
            .into_iter()
            .map(|id| self.reload(id, client))
            .collect();
        let joined = load_joined(client.clone(), user_id, time::now());
        let joined =
            Task::future(joined).and_then(|joined| Task::done(Message::JoinedLoaded(joined)));
        Task::batch([joined].into_iter().chain(topics))
    }

    /// Open a channel or a direct conversation.
    pub fn select(&mut self, base: Base, client: Option<&Client>) -> Task<Message> {
        let is_open = self.selected.as_ref() == Some(&base);
        let channel = base.channel();
        self.selected = Some(base);
        if !is_open {
            self.sole = None;
        }
        let Some(id) = channel else {
            return Task::none();
        };
        if !is_open && let Some(topics) = self.topics.get(&id) {
            self.counts.insert(id, topics.len());
        }
        // Request topics if not already loaded.
        match client {
            Some(client) if !self.topics_requested.contains(&id) => self.reload(id, client),
            _ => Task::none(),
        }
    }

    /// React to a message.
    pub fn update(&mut self, message: Message) -> Option<Instruction> {
        match message {
            Message::Select(id) => Some(Instruction::Open(Place::channel(id).into())),
            Message::SelectTopic { stream_id, topic } => {
                Some(Instruction::Open(Place::topic(stream_id, &topic).into()))
            }
            Message::Split { stream_id, topic } => Some(Instruction::Open(Spot {
                place: Place::topic(stream_id, &topic),
                pane: Pane::Beside,
            })),
            Message::Converse(people) => Some(Instruction::Open(Place::Direct(people).into())),
            Message::Context(target) => Some(Instruction::Context(target)),
            Message::Toggle(key) => {
                self.collapsed.toggle(key);
                Some(Instruction::Persist)
            }
            Message::JoinedLoaded(Joined { own, recent }) => {
                self.joined.refresh(&own, &recent);
                Some(Instruction::Learn(recent))
            }
            Message::TopicsLoaded { stream_id, topics } => match topics {
                Ok(topics) => {
                    let count = topics.len();
                    if count > 1 {
                        self.remember_sole(stream_id);
                    }
                    self.failed.remove(&stream_id);
                    self.counts.entry(stream_id).or_insert(count);
                    self.topics.insert(stream_id, topics);
                    Some(Instruction::TopicsUpdated { stream_id, count })
                }
                Err(err) => {
                    tracing::error!("Failed to load topics for stream {stream_id}: {err}");
                    self.topics_requested.remove(&stream_id);
                    self.failed.insert(stream_id);
                    None
                }
            },
        }
    }
}

/// The groups of the sidebar, with the channels that have a row. A collapsed
/// group has only the one that is open and those with something unread.
fn groups<'a>(state: &State, org: &'a org::Org) -> Vec<group::Group<'a>> {
    let is_unread = |stream: &Stream| is_unread(org, stream.id);
    // A mention is told of even where nothing else is.
    let is_shown = |stream: &Stream| {
        state.is_shown(stream) || org.unread.mentions(&Place::channel(stream.id)) > 0
    };
    let mut groups = group::groups(&org.streams, &org.folders, is_shown);
    for group in &mut groups {
        if group.title.is_some() && state.collapsed.contains(group.key) {
            let streams = &mut group.streams;
            streams.retain(|stream| state.channel() == Some(stream.id) || is_unread(stream));
        }
    }
    groups
}

fn is_unread(org: &org::Org, stream_id: i64) -> bool {
    org.tally(&Place::channel(stream_id)) != org::unread::Tally::default()
}

/// The channel above or below the open one in the sidebar, or the next with
/// something unread if `only_unread`. Where that is only in its threads, it is
/// the newest of them. The person is at `open` now.
pub fn next(
    state: &State,
    org: &org::Org,
    open: Option<&Place>,
    step: Step,
    only_unread: bool,
) -> Option<Place> {
    let groups = groups(state, org).into_iter();
    let ids: Vec<i64> = groups
        .flat_map(|group| group.streams)
        .map(|stream| stream.id)
        .collect();
    let at = ids.iter().position(|id| state.channel() == Some(*id));
    let wanted = ids.iter().map(|id| !only_unread || is_unread(org, *id));
    let next = shortcut::next(&wanted.collect::<Vec<_>>(), at, step);
    // Once round, there can be more in the channel where the person is.
    let next = next
        .or(at.filter(|_| only_unread))
        .and_then(|it| ids.get(it));
    let place = Place::channel(*next?);
    let thread = only_unread
        .then(|| unread_thread(state, org, &place))
        .flatten();
    let place = thread.unwrap_or(place);
    (place.stream_id() != state.channel() || (only_unread && Some(&place) != open)).then_some(place)
}

/// The thread of a channel where the newest unread message is, if its own chat
/// has none.
fn unread_thread(state: &State, org: &org::Org, channel: &Place) -> Option<Place> {
    let id = channel.stream_id()?;
    let stream = org.streams.iter().find(|stream| stream.id == id)?;
    let home = Shape::of(state, org, stream).home()?;
    let is_unread = |place: &Place| org.tally(place) != org::unread::Tally::default();
    if is_unread(&Place::topic(id, home)) {
        return None;
    }
    let threads = org.unread.topics(id);
    let threads = threads.map(|(name, newest)| (newest, Place::topic(id, name)));
    let unread = threads.filter(|(_, place)| is_unread(place));
    unread
        .max_by_key(|(newest, _)| *newest)
        .map(|(_, place)| place)
}

/// What stands on the row of a channel: what its own chat has, and mentions in
/// threads that have no row, as it may be `listed` below.
fn mark(org: &org::Org, stream_id: i64, home: Option<&str>, listed: &[&str]) -> org::unread::Tally {
    let whole = Place::channel(stream_id);
    let Some(home) = home else {
        return org.tally(&whole);
    };
    let tally = org.tally(&Place::topic(stream_id, home));
    let rows = listed.iter().map(|name| Place::topic(stream_id, name));
    let told: usize = rows.map(|place| org.unread.mentions(&place)).sum();
    org::unread::Tally {
        mentions: org.unread.mentions(&whole).saturating_sub(told),
        ..tally
    }
}

/// The rows of the sidebar: channels, each with the topics below it that the
/// signed-in person takes part in, at the time `now`. A topic that is `open`
/// or that something is written for in the `chat` has a row in any case, but
/// only one that fills the window is selected.
pub fn rows<'a>(
    state: &'a State,
    chat: &'a chat::State,
    org: &'a org::Org,
    open: Option<(&'a str, Pane)>,
    now: i64,
) -> Vec<Element<'a, Message>> {
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for group in groups(state, org) {
        let is_open = group.title.is_none() || !state.collapsed.contains(group.key);
        rows.push(match group.title {
            Some(title) => {
                let heading = section::group(title, is_open, Message::Toggle(group.key));
                context::target(heading, Message::Context(Target::Group(group.key))).into()
            }
            None => section::top(),
        });
        for stream in group.streams {
            let is_selected = state.channel() == Some(stream.id);
            let shape = Shape::of(state, org, stream);
            let has_topics = shape.has_topics();
            let open = open.filter(|_| is_selected && has_topics);
            let is_left = open.is_some_and(|(_, pane)| pane == Pane::Main);
            let listed = if has_topics {
                listed(state, chat, org, stream, open.map(|(name, _)| name), now)
            } else {
                Vec::new()
            };
            let tally = mark(org, stream.id, shape.home(), &listed);
            let row = navigation::channel(kind(state, org, stream), &stream.name)
                .active(is_selected && !is_left)
                .muted(stream.is_muted)
                .unread(tally.is_unread)
                .mentions(tally.mentions)
                .on_press(Message::Select(stream.id));
            let target = Target::Channel(stream.id);
            let row = context::target(row, Message::Context(target)).into();
            rows.push(if is_selected {
                window::open_row(row)
            } else {
                row
            });
            rows.extend(topics(org, stream, listed, open));
        }
    }
    rows
}

/// The topics below a channel, but for its own chat: the recent ones that the
/// signed-in person takes part in, others with something unread, those that
/// something is written for and that are nowhere else, and the `open` one.
fn listed<'a>(
    state: &'a State,
    chat: &'a chat::State,
    org: &'a org::Org,
    stream: &'a Stream,
    open: Option<&'a str>,
    now: i64,
) -> Vec<&'a str> {
    let stream_id = stream.id;
    let home = Shape::of(state, org, stream).home();
    let tally = move |topic: &str| org.tally(&Place::topic(stream_id, topic));
    let mut topics = state.joined.recent(stream_id, now);
    topics.retain(|name| Some(*name) != home);
    let mut unread: Vec<(&str, i64)> = org
        .unread
        .topics(stream_id)
        .filter(|(topic, _)| Some(*topic) != home)
        .filter(|(topic, _)| tally(topic) != org::unread::Tally::default())
        .filter(|(topic, _)| {
            // It is the same topic however it is capitalized.
            let name = topic.to_lowercase();
            !topics.iter().any(|known| known.to_lowercase() == name)
        })
        .collect();
    unread.sort_by_key(|(_, newest)| std::cmp::Reverse(*newest));
    let room = joined::MAX_TOPICS.saturating_sub(topics.len());
    topics.extend(unread.into_iter().map(|(topic, _)| topic).take(room));
    let known = state.topics.get(&stream_id);
    let strays = known.map(|known| chat.strays(stream_id, known));
    for name in strays.unwrap_or_default().into_iter().chain(open) {
        if !topics.contains(&name) && Some(name) != home {
            topics.push(name);
        }
    }
    topics
}

/// The rows of these `topics` of a channel.
fn topics<'a>(
    org: &'a org::Org,
    stream: &'a Stream,
    topics: Vec<&'a str>,
    open: Option<(&'a str, Pane)>,
) -> impl Iterator<Item = Element<'a, Message>> {
    let stream_id = stream.id;
    let tally = move |topic: &str| org.tally(&Place::topic(stream_id, topic));
    let count = topics.len();
    topics.into_iter().enumerate().map(move |(index, topic)| {
        let tally = tally(topic);
        let row = navigation::topic(topic_name(topic), navigation::Place::new(index, count))
            .active(open == Some((topic, Pane::Main)))
            .open(open == Some((topic, Pane::Beside)))
            .muted(org.muting.is_topic_muted(stream_id, topic, stream.is_muted))
            .unread(tally.is_unread)
            .mentions(tally.mentions)
            .on_press(Message::SelectTopic {
                stream_id,
                topic: topic.to_owned(),
            });
        let target = Target::Topic(Place::topic(stream_id, topic));
        context::target(row, Message::Context(target)).into()
    })
}

/// What to call a post or a thread. Zulip has a topic without a name, which can
/// also be among the posts.
pub fn topic_name(name: &str) -> &str {
    if name.is_empty() {
        "general chat"
    } else {
        name
    }
}

/// Where a topic is, with a `separator` after its channel. The one without a
/// name is the channel's own chat.
pub fn path(channel: &str, separator: char, topic: &str) -> String {
    if topic.is_empty() {
        format!("#{channel}")
    } else {
        format!("#{channel} {separator} {topic}")
    }
}

/// Ask which topics this person takes part in, and which are recent at the
/// time `now`.
pub async fn load_joined(client: Client, user_id: i64, now: i64) -> Option<Joined> {
    /// How many of their own messages to look through.
    const OWN: u32 = 1000;

    let own = api::message::sent_by(&client, user_id, OWN).await;
    let recent = api::message::since(&client, now - joined::MAX_AGE).await;
    match (own, recent) {
        (Ok(own), Ok(recent)) => Some(Joined { own, recent }),
        (Err(err), _) | (_, Err(err)) => {
            tracing::warn!("Failed to load the topics that were joined: {err}");
            None
        }
    }
}

/// Load the topics of a channel.
pub async fn load_topics(client: Client, stream_id: i64) -> Result<Vec<topic::Topic>, Error> {
    api::stream::get_topics(&client, stream_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use ui::component::conversation::Channel;
    use ui::component::window;
    use ui::testing;

    fn sidebar(org: &org::Org) -> testing::View<'_, Message> {
        sidebar_at(org, None)
    }

    /// The sidebar while the topic `open` is.
    fn sidebar_at<'a>(org: &'a org::Org, open: Option<&'a str>) -> testing::View<'a, Message> {
        let app = org.app.as_ref().unwrap();
        let open = open.map(|topic| (topic, Pane::Main));
        let rows = rows(&app.streams, &app.chat, org, open, fixture::NOW);
        testing::view(window::sidebar(section::top(), rows), (264.0, 800.0))
    }

    #[test]
    fn a_topic_with_something_unread_joins_the_tree() {
        let mut org = fixture::org();
        assert!(sidebar(&org).find("Lost oars").is_err());
        for (id, topic) in [(500, "Lost oars"), (501, "NIGHT SHIFT")] {
            let message = fixture::message(id, 2, topic, fixture::NOW, "ahoy");
            org.unread.receive(&message, 1, false);
        }
        let mut ui = sidebar(&org);
        assert!(ui.find("Lost oars").is_ok());
        // This one is there already, however it is written.
        assert!(ui.find("night shift").is_ok() && ui.find("NIGHT SHIFT").is_err());
    }

    #[test]
    fn a_channel_opens_when_it_is_pressed() {
        let org = fixture::org();
        let mut ui = sidebar(&org);
        ui.click("general").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(messages[..], [Message::Select(3)]));
    }

    fn record(org: &mut org::Org, message: message::Message, author: joined::Author) {
        org.app.as_mut().unwrap().streams.record(&message, author);
    }

    /// A message to a channel that is not open.
    fn elsewhere(topic: &str) -> message::Message {
        message::Message {
            stream_id: Some(3),
            ..fixture::message(50, 1, topic, fixture::NOW, "")
        }
    }

    #[test]
    fn a_topic_one_wrote_in_shows_below_a_channel_that_is_not_open() {
        let mut org = fixture::org();
        org.topic_counts.insert(3, 2);
        record(&mut org, elsewhere("lost keys"), joined::Author::Other);
        assert!(sidebar(&org).find("lost keys").is_err());
        record(&mut org, elsewhere("lost keys"), joined::Author::Oneself);
        let mut ui = sidebar(&org);
        ui.click("lost keys").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            &messages[..],
            [Message::SelectTopic { stream_id: 3, topic }] if topic == "lost keys"
        ));
    }

    #[test]
    fn a_topic_that_is_the_only_one_or_may_be_has_no_row() {
        for topic in ["", "lost keys"] {
            let mut org = fixture::org();
            record(&mut org, elsewhere(topic), joined::Author::Oneself);
            assert!(sidebar(&org).find(topic_name(topic)).is_err());
            let loaded = Message::TopicsLoaded {
                stream_id: 3,
                topics: Ok(vec![topic::Topic {
                    name: topic.into(),
                    max_id: 50,
                }]),
            };
            org.app.as_mut().unwrap().streams.update(loaded);
            assert!(sidebar(&org).find(topic_name(topic)).is_err());
            // Somebody starts another one.
            record(&mut org, elsewhere("found keys"), joined::Author::Other);
            assert!(sidebar(&org).find(topic_name(topic)).is_ok());
        }
    }

    #[test]
    fn a_channel_does_not_become_a_forum_while_it_is_open() {
        let mut org = fixture::org();
        let app = org.app.as_mut().unwrap();
        let loaded = Message::TopicsLoaded {
            stream_id: 3,
            topics: Ok(Vec::new()),
        };
        app.streams.update(loaded);
        let _ = app.streams.select(Base::Channel(3), None);
        for topic in ["one", "two"] {
            record(&mut org, elsewhere(topic), joined::Author::Other);
        }
        let is = |org: &org::Org| kind(&org.app.as_ref().unwrap().streams, org, &org.streams[2]);
        assert_eq!(is(&org), Channel::Public);
        let app = org.app.as_mut().unwrap();
        let _ = app.streams.select(Base::Channel(3), None);
        assert_eq!(is(&org), Channel::Public);
        let app = org.app.as_mut().unwrap();
        let _ = app.streams.select(Base::Channel(1), None);
        let _ = app.streams.select(Base::Channel(3), None);
        assert_eq!(is(&org), Channel::Forum);
    }

    #[test]
    fn the_open_topic_shows_even_when_it_is_old() {
        let org = fixture::org();
        let shows = |open| sidebar_at(&org, open).find("years ago").is_ok();
        assert!(!shows(None));
        assert!(shows(Some("years ago")));
    }

    #[test]
    fn a_collapsed_group_still_shows_the_open_channel() {
        let mut org = fixture::org();
        org.streams[0].is_pinned = true;
        org.streams[2].is_pinned = true;
        assert!(sidebar(&org).find("general").is_ok());
        let mut ui = sidebar(&org);
        ui.click("Pinned").unwrap();
        let toggle = ui.into_messages().next().unwrap();
        let app = org.app.as_mut().unwrap();
        app.streams.update(toggle);
        assert!(sidebar(&org).find("announcements").is_ok());
        assert!(sidebar(&org).find("general").is_err());
    }

    #[test]
    fn a_hidden_muted_channel_shows_only_while_it_is_open() {
        let mut org = fixture::org();
        org.streams[2].is_muted = true;
        assert!(sidebar(&org).find("general").is_ok());
        org.app.as_mut().unwrap().streams.hides_muted = true;
        assert!(sidebar(&org).find("general").is_err());
        org.app.as_mut().unwrap().streams.selected = Some(Base::Channel(3));
        assert!(sidebar(&org).find("general").is_ok());
    }

    #[test]
    fn archived_channels_are_collapsed_at_first() {
        let mut org = fixture::org();
        org.streams[2].is_archived = true;
        assert!(sidebar(&org).find("Archived").is_ok());
        assert!(sidebar(&org).find("general").is_err());
    }
}
