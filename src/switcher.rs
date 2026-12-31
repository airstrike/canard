//! The quick switcher: a dialog to go to a channel, topic, person or
//! organization by name.

mod finder;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use canard_model::people::People;
use canard_model::topic::Name;
use ui::component::switcher::{self, Step, Switcher};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use crate::org::{self, Org};
use crate::panes::channel;
use crate::panes::chat::{Base, Place};
use crate::panes::context::RESOLVED;
use crate::panes::direct::avatar;
use crate::panes::sidebar::{self, Listing, Shape};
use crate::visit::Visits;
use finder::{Entry, Kind, Query};

/// The most results in the list. The user finds the others by typing more.
const MAX: usize = 50;

/// A message of the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    Find(String),
    /// Select the previous or next result.
    Step(Step),
    /// Go to the selected result.
    Enter,
    Go(Target),
    Scrolled(f32),
    /// This user scrolled into view, so load the avatar.
    Seen(org::Id, i64),
    Close,
}

/// An instruction for the parent. The first two close the dialog.
pub enum Instruction {
    Go(Target),
    Close,
    /// Load the avatar of a user.
    RequestAvatar(org::Id, i64),
}

/// The state of the dialog. The entries are only created once, because there
/// can be many.
#[derive(Default)]
pub struct State {
    query: String,
    entries: Vec<Entry<Target>>,
    sources: Vec<Source>,
    /// The channels whose topics are among the entries.
    channels: HashSet<(org::Id, i64)>,
    found: Vec<Found>,
    active: usize,
    scrolled: f32,
}

impl State {
    /// Open with the unread and recent conversations. `open` is the
    /// conversation that is open, which is left out.
    pub fn new(orgs: &[Org], visits: &Visits, open: Option<&Target>) -> Self {
        let mut state = Self::default();
        state.follow(orgs, visits, open);
        state
    }

    /// The search text.
    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Handle a message.
    pub fn update(
        &mut self,
        message: Message,
        orgs: &[Org],
        visits: &Visits,
        open: Option<&Target>,
    ) -> Action<Instruction, Message> {
        match message {
            Message::Find(query) => {
                self.query = query;
                self.active = 0;
                self.search(orgs, visits, open);
                Action::task(switcher::reveal(0))
            }
            Message::Step(step) => {
                let count = self.found.len().max(1);
                self.active = match step {
                    Step::Up => (self.active + count - 1) % count,
                    Step::Down => (self.active + 1) % count,
                };
                Action::task(switcher::reveal(self.active))
            }
            Message::Enter => match self.found.get(self.active) {
                Some(found) => Action::instruction(Instruction::Go(found.target.clone())),
                None => Action::none(),
            },
            Message::Go(target) => Action::instruction(Instruction::Go(target)),
            Message::Scrolled(scrolled) => {
                self.scrolled = scrolled;
                Action::none()
            }
            Message::Seen(org, id) => Action::instruction(Instruction::RequestAvatar(org, id)),
            Message::Close => Action::instruction(Instruction::Close),
        }
    }

    /// Add what was loaded since then, such as a new connection or the topics
    /// of a channel. The selected result stays selected.
    pub fn follow(&mut self, orgs: &[Org], visits: &Visits, open: Option<&Target>) {
        let sources: Vec<Source> = orgs
            .iter()
            .map(|org| Source {
                org: org.id,
                is_known: org.self_user.is_some(),
                people: org.users.len() + org.others.len(),
                channels: org.streams.len(),
            })
            .collect();
        let is_same = sources == self.sources;
        if !is_same {
            self.sources = sources;
            self.channels.clear();
            self.entries = orgs.iter().flat_map(|org| entries(org, visits)).collect();
        }
        let before = self.entries.len();
        for org in orgs {
            let Some(panes) = &org.panes else {
                continue;
            };
            let recent = recent(org, visits);
            for channel in &org.streams {
                let Listing::Known(topics) = panes.sidebar.listing(channel.id) else {
                    continue;
                };
                if !self.channels.insert((org.id, channel.id)) {
                    continue;
                }
                let parent = format!("{} {}", channel.name, org.name());
                // The topic that is the channel's own chat is left out, because
                // the entry of the channel leads to it.
                let home = Shape::of(&panes.sidebar, org, channel).home();
                let topics = topics.iter().filter(|topic| Some(&topic.name) != home);
                self.entries.extend(topics.map(|topic| {
                    let place = Place::topic(channel.id, &topic.name);
                    let time = recent.get(&place).copied().unwrap_or_default();
                    let name = sidebar::topic_name(&topic.name);
                    let name = name.trim_start_matches(RESOLVED).trim_start();
                    let target = Target {
                        org: org.id,
                        place: Some(place),
                    };
                    Entry::new(Kind::Topic, name, target)
                        .parent(&parent)
                        .recent(time)
                        .newest(topic.max_id)
                }));
            }
        }
        if is_same && self.entries.len() == before {
            return;
        }
        let chosen = self.found.get(self.active).map(|it| it.target.clone());
        self.search(orgs, visits, open);
        // If the first result is selected, the selection stays at the top, even
        // if a better result appears there.
        let chosen = chosen.filter(|_| self.active > 0);
        let position = self
            .found
            .iter()
            .position(|it| Some(&it.target) == chosen.as_ref());
        self.active = position.unwrap_or(0);
    }

    fn search(&mut self, orgs: &[Org], visits: &Visits, open: Option<&Target>) {
        let query = Query::read(&self.query);
        let targets = if query.is_empty() {
            overview(orgs, visits, open)
        } else {
            let found = finder::find(&self.entries, &query, MAX).into_iter();
            found.map(|entry| entry.target.clone()).collect()
        };
        let found = targets.into_iter().filter_map(|target| {
            let org = orgs.iter().find(|org| org.id == target.org)?;
            describe(org, target)
        });
        self.found = found.collect();
    }
}

/// Draw the dialog. `channels` is whether the icons of channels have a color.
pub fn view<'a>(
    state: &'a State,
    orgs: &'a [Org],
    channels: channel::Style,
) -> Element<'a, Message> {
    let hint = |kind: Kind, words| (kind.prefix(), words);
    Switcher {
        query: &state.query,
        on_query: Message::Find,
        on_enter: Message::Enter,
        on_step: Message::Step,
        count: state.found.len(),
        row: Box::new(move |index| row(state, orgs, channels, index)),
        scrolled: state.scrolled,
        on_scroll: Message::Scrolled,
        nothing: if state.query.trim().is_empty() {
            "Type a name to go there."
        } else {
            "Nothing found"
        },
        hints: vec![
            hint(Kind::Channel, "Channels"),
            hint(Kind::Topic, "Threads and Posts"),
            hint(Kind::Person, "People"),
            hint(Kind::Organization, "Organizations"),
        ],
    }
    .into()
}

/// When the user was last in each conversation of an organization.
fn recent(org: &Org, visits: &Visits) -> HashMap<Place, i64> {
    let recent = visits.recent(&org.account);
    recent
        .map(|(_, place, time)| (place.clone(), time))
        .collect()
}

/// The entries for an organization, without its topics.
fn entries(org: &Org, visits: &Visits) -> Vec<Entry<Target>> {
    let recent = recent(org, visits);
    let time = |place: &Place| recent.get(place).copied().unwrap_or_default();
    let target = |place: Option<Place>| Target { org: org.id, place };
    let mut entries = vec![Entry::new(Kind::Organization, org.name(), target(None))];
    entries.extend(org.streams.iter().map(|channel| {
        let place = Place::channel(channel.id);
        let time = time(&place);
        Entry::new(Kind::Channel, &channel.name, target(Some(place)))
            .parent(org.name())
            .recent(time)
    }));
    if org.self_user.is_none() {
        return entries;
    }
    let me = org.me();
    let mut written: HashMap<People, i64> = org.direct.dated().into_iter().collect();
    let users = org.users.iter().chain(&org.others);
    entries.extend(users.filter_map(|user| {
        let people = People::new([me, user.id]);
        let last = written.remove(&people);
        let is_open = user.is_active
            && (user.id == me || user.is_bot || org.direct.refusal(&people).is_none());
        if last.is_none() && !is_open {
            return None;
        }
        let place = Place::Direct(people);
        let time = time(&place);
        let email = user.delivery_email.as_deref().unwrap_or(&user.email);
        let entry = Entry::new(Kind::Person, &user.full_name, target(Some(place)));
        let entry = entry.alias(email).parent(org.name()).recent(time);
        // `dated` returns the largest time if no time is known.
        Some(entry.recent(last.filter(|time| *time < i64::MAX).unwrap_or_default()))
    }));
    // The conversations with one person were removed above, so only groups are
    // left.
    entries.extend(written.into_iter().filter_map(|(people, last)| {
        if !people.is_group() || !org.is_in(&people) {
            return None;
        }
        let title = org.title(&people);
        let place = Place::Direct(people);
        let time = time(&place);
        let entry = Entry::new(Kind::Person, &title, target(Some(place)));
        let entry = entry.parent(org.name()).recent(time);
        Some(entry.recent(if last < i64::MAX { last } else { 0 }))
    }));
    entries
}

/// What the dialog shows without a search text: unread conversations, then
/// recent ones. Unread direct messages come first, then mentions, then other
/// unread messages. `open` is the conversation that is open, which is left out.
fn overview(orgs: &[Org], visits: &Visits, open: Option<&Target>) -> Vec<Target> {
    let mut unread = Vec::new();
    for (position, org) in orgs.iter().enumerate() {
        let target = |place| Target {
            org: org.id,
            place: Some(place),
        };
        for (people, time) in org.direct.dated() {
            if org.unread.count(&people) > 0 && org.is_in(&people) {
                unread.push(((0, Reverse(time), 0), target(Place::Direct(people))));
            }
        }
        let Some(panes) = &org.panes else {
            continue;
        };
        for channel in &org.streams {
            let whole = Place::channel(channel.id);
            if org.tally(&whole) == org::unread::Tally::default() {
                continue;
            }
            let shape = Shape::of(&panes.sidebar, org, channel);
            let has_topics = shape.has_topics();
            // For the channel's own chat, the entry is the channel.
            let place = |name: &Name| match shape.home() {
                Some(home) if home == name => whole.clone(),
                _ => Place::topic(channel.id, name),
            };
            let topics = org.unread.topics(channel.id);
            let topics: Vec<(Place, i64)> = if has_topics {
                let topics = topics.map(|(name, id)| (place(name), id));
                topics.collect()
            } else {
                let newest = topics.map(|(_, id)| id).max();
                vec![(whole.clone(), newest.unwrap_or_default())]
            };
            for (place, id) in topics {
                let tally = org.tally(&place);
                let rank = match tally.mentions {
                    0 if !tally.is_unread => continue,
                    0 => 2,
                    _ => 1,
                };
                // Message ids are only ordered within an organization.
                unread.push(((rank, Reverse(-(position as i64)), -id), target(place)));
            }
        }
    }
    unread.sort_by_key(|(order, _)| *order);
    let mut visited: Vec<(usize, Target)> = orgs
        .iter()
        .flat_map(|org| {
            let recent = visits.recent(&org.account);
            let there = recent.filter(|(_, place, _)| is_there(org, place));
            there.map(|(index, place, _)| {
                let place = Some(whole(org, place));
                (index, Target { org: org.id, place })
            })
        })
        .collect();
    visited.sort_by_key(|(index, _)| *index);
    let unread = unread.into_iter().map(|(_, target)| target);
    let visited = visited.into_iter().map(|(_, target)| target);
    let mut seen = HashSet::new();
    unread
        .chain(visited)
        .filter(|target| Some(target) != open && seen.insert(target.clone()))
        .take(MAX)
        .collect()
}

/// Convert a topic to its channel, if the topic is now the channel's own chat.
/// Other places are returned unchanged.
fn whole(org: &Org, place: &Place) -> Place {
    let id = place.stream_id();
    let channel = org.streams.iter().find(|channel| Some(channel.id) == id);
    let home = org.panes.as_ref().zip(channel);
    let home = home.and_then(|(panes, it)| Shape::of(&panes.sidebar, org, it).home());
    match (id, home) {
        (Some(id), Some(home)) if place.name() == Some(home) => Place::channel(id),
        _ => place.clone(),
    }
}

/// Whether a recent conversation still exists.
fn is_there(org: &Org, place: &Place) -> bool {
    match place.base() {
        Base::Direct(people) => org.is_in(&people),
        Base::Channel(id) => {
            let topics = org.panes.as_ref().map(|panes| panes.sidebar.listing(id));
            let is_gone = match (place.name(), topics) {
                (Some(name), Some(Listing::Known(topics))) => {
                    !topics.iter().any(|topic| topic.name == *name)
                }
                _ => false,
            };
            !is_gone && org.streams.iter().any(|channel| channel.id == id)
        }
    }
}

/// The title and detail of a result. `None` if it no longer exists.
fn describe(org: &Org, target: Target) -> Option<Found> {
    let (title, detail) = match &target.place {
        None => (org.name().to_owned(), None),
        Some(Place::Direct(people)) => {
            let title = org.title(people);
            let title = if org.is_alone(people) {
                format!("{title} (you)")
            } else {
                title
            };
            (title, org.distinction(people, false))
        }
        Some(place) => {
            let id = place.stream_id()?;
            let channel = org.streams.iter().find(|channel| channel.id == id)?;
            match place.name() {
                Some(topic) => (
                    sidebar::topic_name(org.spelled(id, topic)).to_owned(),
                    Some(channel.name.clone()),
                ),
                None => (channel.name.clone(), None),
            }
        }
    };
    Some(Found {
        target,
        title,
        detail,
    })
}

fn row<'a>(
    state: &'a State,
    orgs: &'a [Org],
    channels: channel::Style,
    index: usize,
) -> Element<'a, Message> {
    let found = &state.found[index];
    let Some(org) = orgs.iter().find(|org| org.id == found.target.org) else {
        return ui::component::column::<Element<'a, Message>>([]).into();
    };
    let title = found.title.as_str();
    let go = Message::Go(found.target.clone());
    let several = orgs.len() > 1;
    let mut unknown = None;
    let row = match &found.target.place {
        None => {
            let total = org.total();
            switcher::organization(org.icon.as_ref(), title, go)
                .unread(total.is_unread)
                .mentions(total.mentions)
        }
        Some(place) => {
            let row = match place {
                Place::Direct(people) => {
                    unknown = org.partner(people);
                    switcher::conversation(avatar(org, people), title, go)
                }
                Place::Topic(_) => switcher::topic(title, go),
                Place::Channel(id) => {
                    let channel = org.streams.iter().find(|channel| channel.id == *id);
                    let kind = org.panes.as_ref().zip(channel);
                    let kind = kind.map(|(panes, it)| sidebar::kind(&panes.sidebar, org, it));
                    switcher::channel(kind.unwrap_or_default(), title, go)
                        .color(channel.and_then(|it| channels.color(it)))
                }
            };
            let tally = org.tally(place);
            row.muted(org.is_muted(place))
                .unread(tally.is_unread)
                .mentions(tally.mentions)
                .organization(several.then(|| org.name()))
        }
    };
    let row = row
        .detail(found.detail.as_deref())
        .active(index == state.active);
    match unknown.filter(|id| !org.avatar_cache.contains_key(id)) {
        Some(id) => {
            let org = org.id;
            sensor(Element::from(row))
                .key((org, id))
                .on_show(move |_| Message::Seen(org, id))
                .boxed()
        }
        None => row.into(),
    }
}

/// Load the topics of channels where they are not known yet, so that the search
/// finds them. This is limited because Zulip has a rate limit.
pub fn load(orgs: &mut [Org]) -> Task<(org::Id, sidebar::Message)> {
    /// The most channels per organization that are loaded at the same time.
    const CHANNELS: usize = 50;

    let mut tasks = Vec::new();
    for org in orgs.iter_mut().filter(|org| org.is_connected) {
        let Some(panes) = &mut org.panes else {
            continue;
        };
        let id = org.id;
        let mut channels: Vec<_> = org.streams.iter().collect();
        channels.sort_by_key(|channel| (channel.is_archived, channel.is_muted));
        let channels = channels.into_iter().map(|channel| channel.id);
        let loaded = panes.sidebar.complete(channels, CHANNELS, &org.client);
        tasks.push(loaded.map(move |message| (id, message)));
    }
    Task::batch(tasks)
}

/// Where to go: a conversation in an organization. If `place` is `None`, it is
/// what was last open there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Target {
    pub org: org::Id,
    pub place: Option<Place>,
}

/// A result in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    target: Target,
    title: String,
    /// The channel of a topic, or what distinguishes a person from others with
    /// the same name.
    detail: Option<String>,
}

/// What the entries of an organization were created from. When it changes, they
/// are created again.
#[derive(Debug, PartialEq, Eq)]
struct Source {
    org: org::Id,
    is_known: bool,
    people: usize,
    channels: usize,
}
