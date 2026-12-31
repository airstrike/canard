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
use ui::component::{navigation, section, window};
use ui::runtime::Task;

use super::activity;
use crate::org;
use crate::panes::channel;
use crate::panes::chat::{self, Base, Pane, Place, Spot, time};
use crate::panes::context::Target;
use crate::panes::relocation::Relocation;
use crate::shortcut;

pub use kind::{allows_chat, allows_topics, kind};
pub use shape::Shape;

/// What happens in the sidebar.
#[derive(Debug, Clone)]
pub enum Message {
    /// Open an organization-wide view.
    Activity(activity::View),
    /// Set whether a view is hidden in this organization.
    Hide(activity::View, bool),
    Select(i64),
    /// Open the direct conversation between these people.
    Direct(People),
    /// Open or collapse a group of channels.
    Toggle(group::Key),
    /// Open a topic of any channel in the main pane.
    SelectTopic {
        stream_id: i64,
        topic: topic::Name,
    },
    /// Open a topic beside its channel.
    Split {
        stream_id: i64,
        topic: topic::Name,
    },
    TopicsLoaded {
        stream_id: i64,
        topics: Result<Vec<topic::Topic>, Error>,
    },
    /// The messages that tell which topics the signed-in user takes part in
    /// have loaded.
    JoinedLoaded(Joined),
    /// Open a menu.
    Context(Target),
}

/// What the parent has to do.
pub enum Instruction {
    /// Open an organization-wide view instead of a conversation.
    Activity(activity::View),
    /// Change the visibility of a view, leaving it if necessary.
    Hide(activity::View, bool),
    /// Go to a channel, to one of its topics or to a direct conversation.
    Open(Spot),
    /// Messages that loaded for the sidebar. Other panes use them too, for
    /// example to show when a topic was last active.
    Learn(Vec<message::Message>),
    /// The topics of a channel were loaded.
    TopicsUpdated { stream_id: i64, count: usize },
    /// Something changed that the cache saves for the sidebar.
    Persist,
    /// Open a menu.
    Context(Target),
}

/// The state of the sidebar.
pub struct State {
    /// The open organization-wide view, if any.
    pub activity: Option<activity::View>,
    /// The channel or the direct conversation that is open.
    pub selected: Option<Base>,
    pub topics: HashMap<i64, Vec<topic::Topic>>,
    topics_requested: HashSet<i64>,
    /// How many topics each channel had when it was last opened, or when its
    /// topics first loaded.
    counts: HashMap<i64, usize>,
    /// The topic that all messages in the open channel went to, from before a
    /// second topic was created.
    sole: Option<topic::Name>,
    /// The channels whose topics could not be loaded.
    failed: HashSet<i64>,
    /// The topics the signed-in user takes part in.
    pub joined: joined::Topics,
    pub collapsed: group::Collapsed,
    /// Whether muted channels are left out, except for the open one.
    pub hides_muted: bool,
    /// The organization-wide views omitted from the sidebar.
    pub hides_recent: bool,
    pub hides_feed: bool,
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

    /// Whether this organization omits the view from its sidebar.
    pub fn hides(&self, view: activity::View) -> bool {
        match view {
            activity::View::Recent => self.hides_recent,
            activity::View::Feed => self.hides_feed,
        }
    }

    /// Whether the sidebar has a row for this channel.
    pub fn is_shown(&self, stream: &Stream) -> bool {
        !(self.hides_muted && stream.is_muted) || self.channel() == Some(stream.id)
    }

    /// The first channel in the sidebar. A channel in a collapsed group is used
    /// only if every group is collapsed, and an archived channel never.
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
            activity: None,
            selected: None,
            topics: HashMap::new(),
            counts: HashMap::new(),
            sole: None,
            failed: HashSet::new(),
            topics_requested: HashSet::new(),
            joined: joined::Topics::default(),
            collapsed: group::Collapsed::default(),
            hides_muted: false,
            hides_recent: false,
            hides_feed: false,
            layouts: layouts::Layouts::default(),
        }
    }

    /// Add a new message, which may start a topic. Returns whether the topics
    /// that the signed-in user takes part in changed.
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

    /// Call this before the topics of the open channel change. If the channel
    /// has a single topic, it is remembered as the channel's chat, so that new
    /// messages in the channel still go to it.
    fn remember_sole(&mut self, stream_id: i64) {
        if self.channel() != Some(stream_id) {
            return;
        }
        match self.topics.get(&stream_id).map(Vec::as_slice) {
            Some([]) => self.sole = Some(topic::Name::default()),
            Some([only]) => self.sole = Some(only.name.clone()),
            _ => {}
        }
    }

    /// The topic that all messages in this channel went to when it was
    /// opened, if it is open and had only one.
    fn sole(&self, stream_id: i64) -> Option<&topic::Name> {
        let sole = self.sole.as_ref();
        sole.filter(|_| self.channel() == Some(stream_id))
    }

    /// The loading state of the topics of a channel.
    pub fn listing(&self, stream_id: i64) -> Listing<'_> {
        match self.topics.get(&stream_id) {
            Some(topics) => Listing::Known(topics),
            None if self.failed.contains(&stream_id) => Listing::Failed,
            None => Listing::Loading,
        }
    }

    /// Whether the topics of a channel should be loaded for the sidebar: the
    /// signed-in user takes part in some, and the list was not requested yet.
    pub fn lacks_topics(&self, stream_id: i64) -> bool {
        !self.topics.contains_key(&stream_id)
            && !self.topics_requested.contains(&stream_id)
            && self.joined.has_channel(stream_id)
    }

    /// Load the topics of a channel, even if they are loaded already.
    pub fn reload(&mut self, stream_id: i64, client: &Client) -> Task<Message> {
        self.topics_requested.insert(stream_id);
        self.failed.remove(&stream_id);
        let topics = load_topics(client.clone(), stream_id);
        Task::perform(topics, move |topics| Message::TopicsLoaded {
            stream_id,
            topics,
        })
    }

    /// Load the topics of up to `most` of these channels, skipping those that
    /// were requested before.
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

    /// Catch up after the connection was lost: load the topics of the open
    /// channel again. The other channels load theirs when they are opened.
    pub fn resume(&mut self, client: &Client) -> Task<Message> {
        self.topics_requested.clear();
        match self.channel() {
            Some(stream_id) => self.reload(stream_id, client),
            None => Task::none(),
        }
    }

    /// Apply a rename of a topic, or its move to another channel.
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

    /// How many topics a channel had when it was last opened. If it was not
    /// opened, the number that was last known.
    fn count(&self, org: &org::Org, stream_id: i64) -> usize {
        let cached = || org.topic_counts.get(&stream_id);
        self.counts
            .get(&stream_id)
            .or_else(cached)
            .copied()
            .unwrap_or_default()
    }

    /// Load the topics of these channels and the topics that the signed-in user
    /// takes part in. A channel that is opened in the meantime does not request
    /// its topics again.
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
    pub fn select(&mut self, base: Base, client: &Client) -> Task<Message> {
        self.activity = None;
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
        if self.topics_requested.contains(&id) {
            return Task::none();
        }
        self.reload(id, client)
    }

    /// React to a message.
    pub fn update(&mut self, message: Message) -> Option<Instruction> {
        match message {
            Message::Activity(view) => (!self.hides(view)).then_some(Instruction::Activity(view)),
            Message::Hide(view, hidden) => {
                match view {
                    activity::View::Recent => self.hides_recent = hidden,
                    activity::View::Feed => self.hides_feed = hidden,
                }
                Some(Instruction::Hide(view, hidden))
            }
            Message::Select(id) => Some(Instruction::Open(Place::channel(id).into())),
            Message::SelectTopic { stream_id, topic } => {
                Some(Instruction::Open(Place::topic(stream_id, topic).into()))
            }
            Message::Split { stream_id, topic } => Some(Instruction::Open(Spot {
                place: Place::topic(stream_id, topic),
                pane: Pane::Beside,
            })),
            Message::Direct(people) => Some(Instruction::Open(Place::Direct(people).into())),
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

/// The groups of the sidebar with the channels to show. A collapsed group shows
/// only the open channel and those with unread messages.
fn groups<'a>(state: &State, org: &'a org::Org) -> Vec<group::Group<'a>> {
    let is_unread = |stream: &Stream| is_unread(org, stream.id);
    // A channel with a mention is shown even if muted channels are hidden.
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

/// The channel above or below the open one in the sidebar, or the next one with
/// unread messages if `only_unread`. If the unread messages are only in
/// threads, the thread with the newest one. `open` is the place that is open.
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
    // After going through all channels, the open channel itself can have more
    // unread threads.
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

/// The thread of a channel with the newest unread message. `None` if the
/// channel's own chat has unread messages.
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

/// The unread state and mention count on the row of a channel. The unread state
/// is that of its own chat. The mentions also include threads that have no row
/// of their own, so not the `listed` ones.
fn mark(
    org: &org::Org,
    stream_id: i64,
    home: Option<&topic::Name>,
    listed: &[&topic::Name],
) -> org::unread::Tally {
    let whole = Place::channel(stream_id);
    let Some(home) = home else {
        return org.tally(&whole);
    };
    let tally = org.tally(&Place::topic(stream_id, home));
    let rows = listed.iter().map(|name| Place::topic(stream_id, *name));
    let listed: usize = rows.map(|place| org.unread.mentions(&place)).sum();
    org::unread::Tally {
        mentions: org.unread.mentions(&whole).saturating_sub(listed),
        ..tally
    }
}

/// The organization views and channels, each with the topics below it that the
/// signed-in user takes part in, at the time `now`. The `open` topic and topics
/// with a draft in the `chat` always have a row. The row of the open topic is
/// selected only if the topic is in the main pane. `channels` is whether the
/// icons of channels have a color.
pub fn rows<'a>(
    state: &'a State,
    chat: &'a chat::State,
    org: &'a org::Org,
    open: Option<(&'a topic::Name, Pane)>,
    channels: channel::Style,
    now: i64,
) -> Vec<Element<'a, Message>> {
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for view in [activity::View::Recent, activity::View::Feed] {
        if !state.hides(view) {
            if rows.is_empty() {
                rows.push(section::top());
            }
            rows.push(activity_row(state, view));
        }
    }
    for group in groups(state, org) {
        let is_open = group.title.is_none() || !state.collapsed.contains(group.key);
        rows.push(match group.title {
            Some(title) => section::group(
                title,
                is_open,
                Message::Toggle(group.key),
                Message::Context(Target::Group(group.key)),
            ),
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
                .color(channels.color(stream))
                .active(is_selected && !is_left)
                .muted(stream.is_muted)
                .unread(tally.is_unread)
                .mentions(tally.mentions)
                .on_context(Message::Context(Target::Channel(stream.id)))
                .on_press(Message::Select(stream.id));
            let row = row.into();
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

fn activity_row<'a>(state: &State, view: activity::View) -> Element<'a, Message> {
    let active = state.activity == Some(view);
    let row = match view {
        activity::View::Recent => navigation::recent(),
        activity::View::Feed => navigation::feed(),
    };
    let row = row
        .active(active)
        .on_press(Message::Activity(view))
        .on_context(Message::Context(Target::Activity(view)))
        .into();
    if active { window::open_row(row) } else { row }
}

/// The topics to list below a channel, without its own chat: the recent ones
/// that the signed-in user takes part in, others with unread messages, those
/// with a draft that are missing in the topic list, and the `open` one.
fn listed<'a>(
    state: &'a State,
    chat: &'a chat::State,
    org: &'a org::Org,
    stream: &'a Stream,
    open: Option<&'a topic::Name>,
    now: i64,
) -> Vec<&'a topic::Name> {
    let stream_id = stream.id;
    let home = Shape::of(state, org, stream).home();
    let tally = move |topic: &topic::Name| org.tally(&Place::topic(stream_id, topic));
    let mut topics = state.joined.recent(stream_id, now);
    topics.retain(|name| Some(*name) != home);
    let mut unread: Vec<(&topic::Name, i64)> = org
        .unread
        .topics(stream_id)
        .filter(|(topic, _)| Some(*topic) != home)
        .filter(|(topic, _)| tally(topic) != org::unread::Tally::default())
        .filter(|(topic, _)| !topics.contains(topic))
        .collect();
    unread.sort_by_key(|(_, newest)| std::cmp::Reverse(*newest));
    let room = joined::MAX_TOPICS.saturating_sub(topics.len());
    topics.extend(unread.into_iter().map(|(topic, _)| topic).take(room));
    let known = state.topics.get(&stream_id);
    let unlisted = known.map(|known| chat.unlisted(stream_id, known));
    for name in unlisted.unwrap_or_default().into_iter().chain(open) {
        if !topics.contains(&name) && Some(name) != home {
            topics.push(name);
        }
    }
    let listing = state.listing(stream_id);
    let topics = topics.into_iter().map(|name| listing.spelled(name));
    topics.collect()
}

/// The rows of these `topics` of a channel.
fn topics<'a>(
    org: &'a org::Org,
    stream: &'a Stream,
    topics: Vec<&'a topic::Name>,
    open: Option<(&'a topic::Name, Pane)>,
) -> impl Iterator<Item = Element<'a, Message>> {
    let stream_id = stream.id;
    let tally = move |topic: &topic::Name| org.tally(&Place::topic(stream_id, topic));
    let count = topics.len();
    topics.into_iter().enumerate().map(move |(index, topic)| {
        let tally = tally(topic);
        let target = Target::Topic(Place::topic(stream_id, topic));
        navigation::topic(topic_name(topic), navigation::Place::new(index, count))
            .active(open == Some((topic, Pane::Main)))
            .open(open == Some((topic, Pane::Beside)))
            .muted(org.muting.is_topic_muted(stream_id, topic, stream.is_muted))
            .unread(tally.is_unread)
            .mentions(tally.mentions)
            .on_context(Message::Context(target))
            .on_press(Message::SelectTopic {
                stream_id,
                topic: topic.clone(),
            })
            .into()
    })
}

/// The title of a post or a thread. The topic with an empty name gets the name
/// "general chat".
pub fn topic_name(name: &topic::Name) -> &str {
    if name.is_empty() {
        "general chat"
    } else {
        name.as_str()
    }
}

/// The channel and the topic as text, with a `separator` between them. A topic
/// with an empty name is the channel's own chat, so only the channel is shown.
pub fn path(channel: &str, separator: char, topic: &topic::Name) -> String {
    if topic.is_empty() {
        format!("#{channel}")
    } else {
        format!("#{channel} {separator} {topic}")
    }
}

/// Load the messages that tell which topics this user takes part in, and which
/// topics are recent at the time `now`. `None` if a request failed.
pub async fn load_joined(client: Client, user_id: i64, now: i64) -> Option<Joined> {
    /// How many of the user's own messages to look through.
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

/// The messages that tell which topics the signed-in user takes part in.
#[derive(Debug, Clone)]
pub struct Joined {
    /// The messages that the user sent.
    pub own: Vec<message::Message>,
    /// The recent messages by everyone.
    pub recent: Vec<message::Message>,
}

/// The loading state of the topics of a channel.
#[derive(Debug, Clone, Copy)]
pub enum Listing<'a> {
    Loading,
    Known(&'a [topic::Topic]),
    Failed,
}

impl<'a> Listing<'a> {
    /// The loaded topics, or an empty slice.
    pub fn topics(self) -> &'a [topic::Topic] {
        match self {
            Self::Known(topics) => topics,
            Self::Loading | Self::Failed => &[],
        }
    }

    /// The name of a topic with the upper and lower case of this list. The
    /// messages in the topic can have others.
    pub fn spelled<'b>(self, name: &'b topic::Name) -> &'b topic::Name
    where
        'a: 'b,
    {
        let mut names = self.topics().iter().map(|topic| &topic.name);
        names.find(|it| *it == name).unwrap_or(name)
    }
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

    /// The sidebar while the topic `open` fills the main pane.
    fn sidebar_at<'a>(
        org: &'a org::Org,
        open: Option<&'a topic::Name>,
    ) -> testing::View<'a, Message> {
        let panes = org.panes.as_ref().unwrap();
        let open = open.map(|topic| (topic, Pane::Main));
        let plain = channel::Style::Plain;
        let rows = rows(&panes.sidebar, &panes.chat, org, open, plain, fixture::NOW);
        let background = Message::Context(Target::Sidebar);
        testing::view(
            window::sidebar(section::top(), rows, background),
            (264.0, 800.0),
        )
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
        // This topic has a row already, in another capitalization.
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
        org.panes.as_mut().unwrap().sidebar.record(&message, author);
    }

    /// A message to a channel that is not open.
    fn other_channel(topic: &str) -> message::Message {
        message::Message {
            stream_id: Some(3),
            ..fixture::message(50, 1, topic, fixture::NOW, "")
        }
    }

    #[test]
    fn a_topic_one_wrote_in_shows_below_a_channel_that_is_not_open() {
        let mut org = fixture::org();
        org.topic_counts.insert(3, 2);
        record(&mut org, other_channel("lost keys"), joined::Author::Other);
        assert!(sidebar(&org).find("lost keys").is_err());
        record(
            &mut org,
            other_channel("lost keys"),
            joined::Author::Oneself,
        );
        let mut ui = sidebar(&org);
        ui.click("lost keys").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            &messages[..],
            [Message::SelectTopic { stream_id: 3, topic }] if topic.as_str() == "lost keys"
        ));
    }

    #[test]
    fn a_topic_that_is_the_only_one_or_may_be_has_no_row() {
        for topic in ["", "lost keys"] {
            let mut org = fixture::org();
            record(&mut org, other_channel(topic), joined::Author::Oneself);
            assert!(sidebar(&org).find(topic_name(&topic.into())).is_err());
            let loaded = Message::TopicsLoaded {
                stream_id: 3,
                topics: Ok(vec![topic::Topic {
                    name: topic.into(),
                    max_id: 50,
                }]),
            };
            org.panes.as_mut().unwrap().sidebar.update(loaded);
            assert!(sidebar(&org).find(topic_name(&topic.into())).is_err());
            // Another user starts a second topic.
            record(&mut org, other_channel("found keys"), joined::Author::Other);
            assert!(sidebar(&org).find(topic_name(&topic.into())).is_ok());
        }
    }

    #[test]
    fn a_channel_does_not_become_a_forum_while_it_is_open() {
        let mut org = fixture::org();
        let panes = org.panes.as_mut().unwrap();
        let loaded = Message::TopicsLoaded {
            stream_id: 3,
            topics: Ok(Vec::new()),
        };
        panes.sidebar.update(loaded);
        let _ = panes.sidebar.select(Base::Channel(3), &fixture::nowhere());
        for topic in ["one", "two"] {
            record(&mut org, other_channel(topic), joined::Author::Other);
        }
        let is = |org: &org::Org| kind(&org.panes.as_ref().unwrap().sidebar, org, &org.streams[2]);
        assert_eq!(is(&org), Channel::Public);
        let panes = org.panes.as_mut().unwrap();
        let _ = panes.sidebar.select(Base::Channel(3), &fixture::nowhere());
        assert_eq!(is(&org), Channel::Public);
        let panes = org.panes.as_mut().unwrap();
        let _ = panes.sidebar.select(Base::Channel(1), &fixture::nowhere());
        let _ = panes.sidebar.select(Base::Channel(3), &fixture::nowhere());
        assert_eq!(is(&org), Channel::Forum);
    }

    #[test]
    fn the_open_topic_shows_even_when_it_is_old() {
        let org = fixture::org();
        let shows = |open| sidebar_at(&org, open).find("years ago").is_ok();
        assert!(!shows(None));
        assert!(shows(Some(&"years ago".into())));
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
        let panes = org.panes.as_mut().unwrap();
        panes.sidebar.update(toggle);
        assert!(sidebar(&org).find("announcements").is_ok());
        assert!(sidebar(&org).find("general").is_err());
    }

    #[test]
    fn a_hidden_muted_channel_shows_only_while_it_is_open() {
        let mut org = fixture::org();
        org.streams[2].is_muted = true;
        assert!(sidebar(&org).find("general").is_ok());
        org.panes.as_mut().unwrap().sidebar.hides_muted = true;
        assert!(sidebar(&org).find("general").is_err());
        org.panes.as_mut().unwrap().sidebar.selected = Some(Base::Channel(3));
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
