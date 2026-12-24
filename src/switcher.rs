//! The quick switcher: a dialog to go to a channel, topic, person or
//! organization by name.

mod finder;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use canard_model::people::People;
use ui::component::switcher::{self, Step, Switcher};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use crate::app::chat::{Base, Place};
use crate::app::context::RESOLVED;
use crate::app::direct::portrait;
use crate::app::stream::{self, Listing, Shape};
use crate::org::{self, Org};
use crate::visit::Visits;
use finder::{Entry, Kind, Query};

/// The most results in the list. The user finds the others by typing more.
const MOST: usize = 50;

/// Where to go: a conversation in an organization. If `place` is `None`, it is
/// what was last open there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Goal {
    pub org: org::Id,
    pub place: Option<Place>,
}

/// A message of the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    Find(String),
    /// Select the previous or next result.
    Step(Step),
    /// Go to the selected result.
    Enter,
    Go(Goal),
    Scrolled(f32),
    /// This user scrolled into view, so load the avatar.
    Seen(org::Id, i64),
    Close,
}

/// An instruction for the parent. The first two close the dialog.
pub enum Instruction {
    Go(Goal),
    Close,
    /// Load the avatar of a user.
    RequestAvatar(org::Id, i64),
}

/// A result in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    goal: Goal,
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

/// The state of the dialog. The entries are only created once, because there
/// can be many.
#[derive(Default)]
pub struct State {
    query: String,
    entries: Vec<Entry<Goal>>,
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
    pub fn new(orgs: &[Org], visits: &Visits, open: Option<&Goal>) -> Self {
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
        open: Option<&Goal>,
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
                Some(found) => Action::instruction(Instruction::Go(found.goal.clone())),
                None => Action::none(),
            },
            Message::Go(goal) => Action::instruction(Instruction::Go(goal)),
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
    pub fn follow(&mut self, orgs: &[Org], visits: &Visits, open: Option<&Goal>) {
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
            let Some(app) = &org.app else {
                continue;
            };
            let recent = recent(org, visits);
            for channel in &org.streams {
                let Listing::Known(topics) = app.streams.listing(channel.id) else {
                    continue;
                };
                if !self.channels.insert((org.id, channel.id)) {
                    continue;
                }
                let parent = format!("{} {}", channel.name, org.name());
                // The topic that is the channel's own chat is left out, because
                // the entry of the channel leads to it.
                let home = Shape::of(&app.streams, org, channel).home();
                let topics = topics.iter().filter(|topic| Some(&*topic.name) != home);
                self.entries.extend(topics.map(|topic| {
                    let place = Place::topic(channel.id, &topic.name);
                    let time = recent.get(&place).copied().unwrap_or_default();
                    let name = stream::topic_name(&topic.name);
                    let name = name.trim_start_matches(RESOLVED).trim_start();
                    let goal = Goal {
                        org: org.id,
                        place: Some(place),
                    };
                    Entry::new(Kind::Topic, name, goal)
                        .parent(&parent)
                        .recent(time)
                        .newest(topic.max_id)
                }));
            }
        }
        if is_same && self.entries.len() == before {
            return;
        }
        let chosen = self.found.get(self.active).map(|it| it.goal.clone());
        self.search(orgs, visits, open);
        // If the first result is selected, the selection stays at the top, even
        // if a better result appears there.
        let chosen = chosen.filter(|_| self.active > 0);
        let position = self
            .found
            .iter()
            .position(|it| Some(&it.goal) == chosen.as_ref());
        self.active = position.unwrap_or(0);
    }

    fn search(&mut self, orgs: &[Org], visits: &Visits, open: Option<&Goal>) {
        let query = Query::read(&self.query);
        let goals = if query.is_empty() {
            overview(orgs, visits, open)
        } else {
            let found = finder::find(&self.entries, &query, MOST).into_iter();
            found.map(|entry| entry.target.clone()).collect()
        };
        let found = goals.into_iter().filter_map(|goal| {
            let org = orgs.iter().find(|org| org.id == goal.org)?;
            describe(org, goal)
        });
        self.found = found.collect();
    }
}

/// When the user was last in each conversation of an organization.
fn recent(org: &Org, visits: &Visits) -> HashMap<Place, i64> {
    let recent = visits.recent(&org.account);
    recent
        .map(|(_, place, time)| (place.clone(), time))
        .collect()
}

/// The entries for an organization, without its topics.
fn entries(org: &Org, visits: &Visits) -> Vec<Entry<Goal>> {
    let recent = recent(org, visits);
    let time = |place: &Place| recent.get(place).copied().unwrap_or_default();
    let goal = |place: Option<Place>| Goal { org: org.id, place };
    let mut entries = vec![Entry::new(Kind::Organization, org.name(), goal(None))];
    entries.extend(org.streams.iter().map(|channel| {
        let place = Place::channel(channel.id);
        let time = time(&place);
        Entry::new(Kind::Channel, &channel.name, goal(Some(place)))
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
        let entry = Entry::new(Kind::Person, &user.full_name, goal(Some(place)));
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
        let entry = Entry::new(Kind::Person, &title, goal(Some(place)));
        let entry = entry.parent(org.name()).recent(time);
        Some(entry.recent(if last < i64::MAX { last } else { 0 }))
    }));
    entries
}

/// What the dialog shows without a search text: unread conversations, then
/// recent ones. Unread direct messages come first, then mentions, then other
/// unread messages. `open` is the conversation that is open, which is left out.
fn overview(orgs: &[Org], visits: &Visits, open: Option<&Goal>) -> Vec<Goal> {
    let mut unread = Vec::new();
    for (position, org) in orgs.iter().enumerate() {
        let goal = |place| Goal {
            org: org.id,
            place: Some(place),
        };
        for (people, time) in org.direct.dated() {
            if org.unread.count(&people) > 0 && org.is_in(&people) {
                unread.push(((0, Reverse(time), 0), goal(Place::Direct(people))));
            }
        }
        let Some(app) = &org.app else {
            continue;
        };
        for channel in &org.streams {
            let whole = Place::channel(channel.id);
            if org.tally(&whole) == org::unread::Tally::default() {
                continue;
            }
            let shape = Shape::of(&app.streams, org, channel);
            let has_topics = shape.has_topics();
            // For the channel's own chat, the entry is the channel.
            let place = |name: &str| match shape.home() {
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
                unread.push(((rank, Reverse(-(position as i64)), -id), goal(place)));
            }
        }
    }
    unread.sort_by_key(|(order, _)| *order);
    let mut visited: Vec<(usize, Goal)> = orgs
        .iter()
        .flat_map(|org| {
            let recent = visits.recent(&org.account);
            let there = recent.filter(|(_, place, _)| is_there(org, place));
            there.map(|(index, place, _)| {
                let place = Some(whole(org, place));
                (index, Goal { org: org.id, place })
            })
        })
        .collect();
    visited.sort_by_key(|(index, _)| *index);
    let unread = unread.into_iter().map(|(_, goal)| goal);
    let visited = visited.into_iter().map(|(_, goal)| goal);
    let mut seen = HashSet::new();
    unread
        .chain(visited)
        .filter(|goal| Some(goal) != open && seen.insert(goal.clone()))
        .take(MOST)
        .collect()
}

/// Convert a topic to its channel, if the topic is now the channel's own chat.
/// Other places are returned unchanged.
fn whole(org: &Org, place: &Place) -> Place {
    let id = place.stream_id();
    let channel = org.streams.iter().find(|channel| Some(channel.id) == id);
    let home = org.app.as_ref().zip(channel);
    let home = home.and_then(|(app, it)| Shape::of(&app.streams, org, it).home());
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
            let topics = org.app.as_ref().map(|app| app.streams.listing(id));
            let is_gone = match (place.name(), topics) {
                (Some(name), Some(Listing::Known(topics))) => {
                    !topics.iter().any(|topic| topic.name == name)
                }
                _ => false,
            };
            !is_gone && org.streams.iter().any(|channel| channel.id == id)
        }
    }
}

/// The title and detail of a result. `None` if it no longer exists.
fn describe(org: &Org, goal: Goal) -> Option<Found> {
    let (title, detail) = match &goal.place {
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
                    stream::topic_name(topic).to_owned(),
                    Some(channel.name.clone()),
                ),
                None => (channel.name.clone(), None),
            }
        }
    };
    Some(Found {
        goal,
        title,
        detail,
    })
}

/// Draw the dialog.
pub fn view<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    let hint = |kind: Kind, words| (kind.prefix(), words);
    Switcher {
        query: &state.query,
        on_query: Message::Find,
        on_enter: Message::Enter,
        on_step: Message::Step,
        count: state.found.len(),
        row: Box::new(move |index| row(state, orgs, index)),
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

fn row<'a>(state: &'a State, orgs: &'a [Org], index: usize) -> Element<'a, Message> {
    let found = &state.found[index];
    let Some(org) = orgs.iter().find(|org| org.id == found.goal.org) else {
        return ui::component::column::<Element<'a, Message>>([]).into();
    };
    let title = found.title.as_str();
    let go = Message::Go(found.goal.clone());
    let several = orgs.len() > 1;
    let mut unknown = None;
    let row = match &found.goal.place {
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
                    switcher::conversation(portrait(org, people), title, go)
                }
                Place::Topic(_) => switcher::topic(title, go),
                Place::Channel(id) => {
                    let channel = org.streams.iter().find(|channel| channel.id == *id);
                    let kind = org.app.as_ref().zip(channel);
                    let kind = kind.map(|(app, it)| stream::kind(&app.streams, org, it));
                    switcher::channel(kind.unwrap_or_default(), title, go)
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
pub fn load(orgs: &mut [Org]) -> Task<(org::Id, stream::Message)> {
    /// The most channels per organization that are loaded at the same time.
    const CHANNELS: usize = 50;

    let mut tasks = Vec::new();
    for org in orgs.iter_mut().filter(|org| org.is_connected) {
        let Some(app) = &mut org.app else {
            continue;
        };
        let id = org.id;
        let mut channels: Vec<_> = org.streams.iter().collect();
        channels.sort_by_key(|channel| (channel.is_archived, channel.is_muted));
        let channels = channels.into_iter().map(|channel| channel.id);
        let loaded = app.streams.complete(channels, CHANNELS, &org.client);
        tasks.push(loaded.map(move |message| (id, message)));
    }
    Task::batch(tasks)
}
