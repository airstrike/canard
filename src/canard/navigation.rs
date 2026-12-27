//! The places visited in this window. The current place lives in the panes,
//! so restoring an account or changing a topic name never adds a stop.

#[cfg(target_os = "macos")]
mod macos;

use std::collections::VecDeque;
use std::slice;

use canard_client::event_queue::Signal;
use ui::runtime::Task;

use super::{Canard, Message};
use crate::panes::chat::{self, Pane, Place, Spot};
use crate::panes::relocation::Relocation;
use crate::panes::{self, activity, sidebar};
use crate::{home, org, switcher};

pub enum Direction {
    Back,
    Forward,
}

/// Only actual visits add an entry. Back and Forward move one between the
/// stacks, keeping their combined length within the same limit.
#[derive(Default)]
pub struct History {
    back: VecDeque<Visit>,
    forward: VecDeque<Visit>,
    #[cfg(target_os = "macos")]
    _swipes: Option<macos::Monitor>,
}

const LIMIT: usize = 100;

#[derive(Debug, PartialEq, Eq)]
pub enum Visit {
    People,
    Conversation(org::Id, Spot),
    Activity(org::Id, activity::View),
    /// An organization still connecting or with no channels.
    Organization(org::Id),
}

impl Canard {
    fn here(&self) -> Option<Visit> {
        if self.home.is_people() {
            return Some(Visit::People);
        }
        if let Some(dm) = self.home.shown() {
            let spot = Place::Direct(dm.people.clone()).into();
            return Some(Visit::Conversation(dm.org, spot));
        }
        let org = self.orgs.get(self.active_org)?;
        if let Some(panes) = &org.panes {
            if let Some(view) = panes.sidebar.activity {
                return Some(Visit::Activity(org.id, view));
            }
            if let Some(spot) = panes.spot() {
                return Some(Visit::Conversation(org.id, spot));
            }
        }
        Some(Visit::Organization(org.id))
    }

    /// Take a snapshot only for messages that can open another place. Replies
    /// that fix up a restored or renamed topic are not new visits.
    pub fn departure(&mut self, message: &Message) -> Option<Visit> {
        match message {
            Message::EventQueue { id, signal } => {
                if let Signal::Dispatch(event) = signal
                    && let Some(change) = Relocation::from_event(event)
                    && change.follows()
                {
                    self.history.relocate(*id, &change);
                }
                // A notification clicked while connecting can open now.
                self.pending.as_ref().and_then(|_| self.here())
            }
            Message::Org {
                msg:
                    org::Message::Panes(
                        panes::Message::Sidebar(sidebar::Message::TopicsLoaded { .. })
                        | panes::Message::Chat(chat::Message::Located { .. }),
                    ),
                ..
            } => None,
            Message::Org {
                msg: org::Message::Panes(_),
                ..
            }
            | Message::SelectOrg(_)
            | Message::Home(_)
            | Message::Shortcut(_)
            | Message::Switcher(_)
            | Message::Notification(_)
            | Message::Auth(_)
            | Message::UrlReceived(_) => self.here(),
            _ => None,
        }
    }

    /// Record the previous place once, after home and the panes agree on the
    /// new one. Background changes can make a saved destination unreachable.
    pub fn arrive(&mut self, origin: Option<Visit>) {
        let current = self.here();
        if let Some(origin) = origin
            && origin.reachable(current.as_ref(), &self.orgs)
        {
            self.history.record(origin);
        }
        self.history.trim(current.as_ref(), &self.orgs);
    }

    pub fn navigation(&self) -> (Option<Message>, Option<Message>) {
        if self.is_covered() {
            return (None, None);
        }
        (
            (!self.history.back.is_empty()).then_some(Message::Back),
            (!self.history.forward.is_empty()).then_some(Message::Forward),
        )
    }

    pub fn navigate(&mut self, direction: Direction) -> Task<Message> {
        if self.is_covered() {
            return Task::none();
        }
        let Some(current) = self.here() else {
            return Task::none();
        };
        self.history.trim(Some(&current), &self.orgs);
        let Some(target) = self.history.step(direction, current) else {
            return Task::none();
        };
        let (id, open) = match target {
            Visit::People => return self.handle(Message::Home(home::Message::People)),
            Visit::Organization(org) => return self.go(switcher::Target { org, place: None }),
            Visit::Activity(id, view) => (id, sidebar::Message::Activity(view)),
            Visit::Conversation(org, spot) => {
                let Place::Topic(topic) = spot.place else {
                    return self.go(switcher::Target {
                        org,
                        place: Some(spot.place),
                    });
                };
                // A normal switch infers the pane from what is open now.
                // History restores the pane the user actually visited.
                let stream_id = topic.stream_id;
                let topic = topic.name;
                let open = match spot.pane {
                    Pane::Main => sidebar::Message::SelectTopic { stream_id, topic },
                    Pane::Beside => sidebar::Message::Split { stream_id, topic },
                };
                (org, open)
            }
        };
        let Some(position) = self.orgs.iter().position(|org| org.id == id) else {
            return Task::none();
        };
        self.visit(position, panes::Message::Sidebar(open))
    }
}

impl Visit {
    fn reachable(&self, current: Option<&Self>, orgs: &[org::Org]) -> bool {
        if Some(self) == current {
            return false;
        }
        let find = |id| orgs.iter().find(|org| org.id == id);
        match self {
            Self::People => !orgs.is_empty(),
            // Once an organization finishes connecting, selecting its tile
            // again would simply reopen the place it already shows.
            Self::Organization(id) => match current {
                Some(Self::Activity(org, _)) if org == id => false,
                Some(Self::Conversation(org, spot))
                    if org == id && spot.place.stream_id().is_some() =>
                {
                    false
                }
                _ => find(*id).is_some(),
            },
            Self::Activity(id, view) => find(*id)
                .and_then(|org| org.panes.as_ref())
                .is_some_and(|panes| !panes.sidebar.hides(*view)),
            Self::Conversation(id, spot) => find(*id).is_some_and(|org| {
                let Some(panes) = &org.panes else {
                    return false;
                };
                if let Place::Direct(people) = &spot.place {
                    return org.is_in(people);
                }
                let stream = spot.place.stream_id();
                org.streams
                    .iter()
                    .any(|it| Some(it.id) == stream && panes.sidebar.is_shown(it))
            }),
        }
    }
}

impl History {
    pub fn start() -> (Self, Task<Message>) {
        #[cfg(target_os = "macos")]
        if let Some((monitor, swipes)) = macos::swipes() {
            let history = Self {
                _swipes: Some(monitor),
                ..Self::default()
            };
            return (history, swipes);
        }
        (Self::default(), Task::none())
    }

    fn record(&mut self, origin: Visit) {
        self.forward.clear();
        if self.back.len() == LIMIT {
            self.back.pop_front();
        }
        self.back.push_back(origin);
    }

    fn step(&mut self, direction: Direction, current: Visit) -> Option<Visit> {
        let (from, to) = match direction {
            Direction::Back => (&mut self.back, &mut self.forward),
            Direction::Forward => (&mut self.forward, &mut self.back),
        };
        let target = from.pop_back()?;
        to.push_back(current);
        Some(target)
    }

    /// Keep both buttons pointed at a reachable place distinct from this one.
    fn trim(&mut self, current: Option<&Visit>, orgs: &[org::Org]) {
        for stack in [&mut self.back, &mut self.forward] {
            while stack.back().is_some_and(|it| !it.reachable(current, orgs)) {
                stack.pop_back();
            }
        }
    }

    fn relocate(&mut self, id: org::Id, change: &Relocation) {
        for visit in self.back.iter_mut().chain(&mut self.forward) {
            if let Visit::Conversation(org, spot) = visit
                && *org == id
            {
                spot.place.relocate(slice::from_ref(change));
            }
        }
    }
}

/// AppKit reports a swipe to the right (Back) with a positive delta.
#[cfg(any(target_os = "macos", test))]
fn swipe(x: f64, y: f64) -> Option<Message> {
    if x > y.abs() {
        Some(Message::Back)
    } else if x < -y.abs() {
        Some(Message::Forward)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::relocation::Topic;

    #[test]
    fn only_horizontal_swipes_navigate() {
        assert!(matches!(swipe(1.0, 0.0), Some(Message::Back)));
        assert!(matches!(swipe(-1.0, 0.0), Some(Message::Forward)));
        for (x, y) in [
            (0.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (-1.0, 1.0),
            (0.1, -1.0),
        ] {
            assert!(swipe(x, y).is_none());
        }
    }

    #[test]
    fn only_the_last_hundred_places_are_kept_across_both_directions() {
        let mut history = History::default();
        let channel = |id| Visit::Conversation(org::Id(1), Place::channel(id).into());
        for id in 1..=120 {
            history.record(channel(id));
        }
        let mut here = channel(121);
        for id in (21..=120).rev() {
            here = history.step(Direction::Back, here).unwrap();
            assert_eq!(here, channel(id));
        }
        assert!(history.back.is_empty());
        for id in 22..=121 {
            here = history.step(Direction::Forward, here).unwrap();
            assert_eq!(here, channel(id));
        }
        assert!(history.forward.is_empty());
    }

    #[test]
    fn a_finished_connection_and_a_removed_channel_leave_no_extra_stops() {
        let org = crate::fixture::org();
        let current = Visit::Conversation(org.id, org.panes.as_ref().unwrap().spot().unwrap());
        let mut history = History::default();
        history.record(Visit::People);
        history.record(Visit::Conversation(org.id, Place::channel(999).into()));
        history.record(Visit::Organization(org.id));
        history.trim(Some(&current), &[org]);
        assert_eq!(history.step(Direction::Back, current), Some(Visit::People));
    }

    #[test]
    fn a_renamed_topic_follows_its_organization_in_both_directions() {
        let mut history = History::default();
        let change = Relocation {
            from: Topic::new(1, "rowboats"),
            to: Topic::new(2, "skiffs"),
            ids: vec![5],
            is_whole: true,
            is_unsubscribed: false,
        };
        let topic = |id, name: &Topic, pane| {
            let place = Place::Topic(name.clone());
            Visit::Conversation(org::Id(id), Spot { place, pane })
        };
        history.record(topic(1, &change.from, Pane::Beside));
        history.record(topic(2, &change.from, Pane::Main));
        history.record(Visit::People);
        let here = topic(1, &change.from, Pane::Main);
        assert_eq!(history.step(Direction::Back, here), Some(Visit::People));

        history.relocate(org::Id(1), &change);
        assert_eq!(history.back[0], topic(1, &change.to, Pane::Beside));
        assert_eq!(history.back[1], topic(2, &change.from, Pane::Main));
        assert_eq!(history.forward[0], topic(1, &change.to, Pane::Main));
    }
}
