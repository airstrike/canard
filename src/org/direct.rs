//! The direct conversations of an organization, and who may write in them.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use canard_client::api;
use canard_client::error::Error;
use canard_client::event_queue::direct::{Recent, Rights};
use canard_model::people::People;
use canard_model::user::User;
use serde::{Deserialize, Serialize};
use ui::runtime::Task;

use super::Org;
use crate::app::chat::{Place, Spot};

/// When some messages were sent, by their ids.
pub type Times = Result<Vec<(i64, i64)>, Error>;

/// The newest message of a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Newest {
    pub id: i64,
    /// When it was sent. Ids tell the order within one organization only.
    pub time: Option<i64>,
}

/// What is known of the direct conversations.
#[derive(Default)]
pub struct State {
    /// With whom the signed-in person may have some.
    pub rights: Rights,
    recent: HashMap<People, Newest>,
}

impl State {
    /// Start over with what was kept.
    pub fn restore(&mut self, kept: Vec<(People, Newest)>) {
        self.recent = kept.into_iter().collect();
    }

    /// Start over with what the server says at the start of a connection.
    pub fn reset(&mut self, recent: impl IntoIterator<Item = Recent>) {
        let known = std::mem::take(&mut self.recent);
        let recent = recent.into_iter().map(|it| {
            let known = known.get(&it.people).filter(|old| old.id == it.newest);
            let newest = Newest {
                id: it.newest,
                time: known.and_then(|old| old.time),
            };
            (it.people, newest)
        });
        self.recent = recent.collect();
    }

    /// Take in a new message. Returns whether nobody wrote there before.
    pub fn receive(&mut self, people: People, id: i64, time: i64) -> bool {
        let newest = Newest {
            id,
            time: Some(time),
        };
        let is_new = !self.recent.contains_key(&people);
        let known = self.recent.entry(people).or_insert(newest);
        if known.id < id {
            *known = newest;
        }
        is_new
    }

    /// Take in when messages were sent.
    fn date(&mut self, times: &[(i64, i64)]) {
        let times: HashMap<i64, i64> = times.iter().copied().collect();
        for newest in self.recent.values_mut() {
            newest.time = newest.time.or_else(|| times.get(&newest.id).copied());
        }
    }

    /// Whether a conversation has messages.
    pub fn has(&self, people: &People) -> bool {
        self.recent.contains_key(people)
    }

    /// Why the organization does not let the signed-in person write to these
    /// people, if that is so. They can write to themselves and to bots anyway.
    pub fn refusal(&self, people: &People) -> Option<&'static str> {
        let with = self.rights.with.as_ref();
        let is_allowed = with.is_none_or(|with| people.ids().iter().any(|id| with.contains(id)));
        if !is_allowed {
            Some("You do not have permission to send direct messages in this conversation.")
        } else if !self.rights.starts && !self.has(people) {
            Some("You do not have permission to start direct message conversations.")
        } else {
            None
        }
    }

    /// The ids of everyone in a conversation that has messages.
    pub fn known(&self) -> HashSet<i64> {
        let ids = self.recent.keys().flat_map(People::ids);
        ids.copied().collect()
    }

    /// The conversations that have messages, the newest first.
    pub fn recent(&self) -> Vec<(People, Newest)> {
        let recent = self.recent.iter();
        let mut recent: Vec<_> = recent.map(|(it, newest)| (it.clone(), *newest)).collect();
        recent.sort_by_key(|(_, newest)| Reverse(newest.id));
        recent
    }

    /// The same with the time of each. Where that is not known, it is that of
    /// the next newer one, which keeps them in order.
    pub fn dated(&self) -> Vec<(People, i64)> {
        let mut last = i64::MAX;
        let recent = self.recent().into_iter();
        let dated = recent.map(|(people, newest)| {
            last = newest.time.map_or(last, |time| time.min(last));
            (people, last)
        });
        dated.collect()
    }
}

impl Org {
    /// Ask when the newest messages were sent, where that is not known.
    pub(super) fn date_conversations(&self) -> Task<super::Message> {
        let unknown = self.direct.recent().into_iter();
        let unknown = unknown.filter(|(_, newest)| newest.time.is_none());
        let ids: Vec<i64> = unknown.map(|(_, newest)| newest.id).collect();
        if ids.is_empty() {
            return Task::none();
        }
        let client = self.client.clone();
        let asked = async move { api::message::times(&client, &ids).await };
        Task::perform(asked, super::Message::Dated)
    }

    /// Take in when the newest messages were sent.
    pub fn take_times(&mut self, times: Times) {
        match times {
            Ok(times) => {
                self.direct.date(&times);
                self.persist();
            }
            Err(error) => tracing::debug!("The conversations have no times: {error}"),
        }
    }

    /// Open a direct conversation, on top of the channel that is open.
    pub fn converse(&mut self, people: &People) -> Task<super::Message> {
        let is_own = self.is_in(people);
        match &mut self.app {
            Some(app) if is_own && app.streams.people() != Some(people) => {
                let place = Place::Direct(people.clone());
                let opened = app.open(place.into(), Some(&self.client));
                opened.map(super::Message::App)
            }
            _ => Task::none(),
        }
    }

    /// Go back from a direct conversation to the channel below it.
    pub fn leave_direct(&mut self) -> Task<super::Message> {
        let Some(app) = self.app.as_mut().filter(|it| it.streams.people().is_some()) else {
            return Task::none();
        };
        let below = app.channel_spot();
        app.close();
        let is_there = |spot: &Spot| {
            let id = spot.place.stream_id();
            self.streams.iter().any(|stream| Some(stream.id) == id)
        };
        match below.filter(is_there) {
            Some(spot) => app.open(spot, Some(&self.client)).map(super::Message::App),
            None => self.revisit(),
        }
    }

    /// The id of the signed-in person, which is nobody's before the server
    /// said who that is.
    pub fn me(&self) -> i64 {
        self.self_user.as_ref().map_or(0, |user| user.id)
    }

    /// Whether the signed-in person is in a conversation. One without them is
    /// from before they had another id, which can belong to someone else now.
    pub fn is_in(&self, people: &People) -> bool {
        people.ids().contains(&self.me())
    }

    /// Leave a conversation that the signed-in person is not in.
    pub(super) fn leave_foreign(&mut self) -> Task<super::Message> {
        let open = self.app.as_ref().and_then(|app| app.streams.people());
        if open.is_some_and(|people| !self.is_in(people)) {
            self.leave_direct()
        } else {
            Task::none()
        }
    }

    /// What is known of a person, also of one who left.
    pub fn person(&self, id: i64) -> Option<&User> {
        let mut known = self.users.iter().chain(&self.others);
        known
            .find(|user| user.id == id)
            .or_else(|| self.self_user.as_ref().filter(|user| user.id == id))
    }

    /// The one person that a conversation is with, which is the signed-in
    /// person for their own notes. `None` if there are several.
    pub fn partner(&self, people: &People) -> Option<i64> {
        let mut others = people.others(self.me());
        match (others.next(), others.next()) {
            (None, _) => Some(self.me()),
            (first, None) => first,
            _ => None,
        }
    }

    /// The names of those in a conversation besides the signed-in person, or
    /// their own if they are alone.
    pub fn title(&self, people: &People) -> String {
        let name = |id| self.name_of(id).unwrap_or("Unknown User");
        if let Some(id) = self.partner(people) {
            return name(id).to_owned();
        }
        let mut names: Vec<&str> = people.others(self.me()).map(name).collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.join(", ")
    }

    /// What tells a conversation apart from others with the same title: the
    /// email of everyone whose name someone else here has as well, and the
    /// organization if there are `several`.
    pub fn distinction(&self, people: &People, several: bool) -> Option<String> {
        let others = people.others(self.me());
        let emails = others.filter_map(|id| self.shared_name_email(id));
        let name = several.then(|| self.name());
        let parts: Vec<&str> = emails.chain(name).collect();
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }

    /// The email of a person, if someone else here has the same name.
    fn shared_name_email(&self, id: i64) -> Option<&str> {
        let user = self.person(id)?;
        let is_named_alike = |other: &User| {
            let [one, another] = [user, other].map(|it| it.full_name.trim().chars());
            one.flat_map(char::to_lowercase)
                .eq(another.flat_map(char::to_lowercase))
        };
        let mut known = self.users.iter().chain(&self.others);
        let is_shared = known.any(|other| other.id != id && is_named_alike(other));
        let email = user.delivery_email.as_deref().unwrap_or(&user.email);
        is_shared.then_some(email)
    }

    /// Whether these are the notes of the signed-in person to themselves.
    pub fn is_alone(&self, people: &People) -> bool {
        people.others(self.me()).next().is_none()
    }

    /// Why the signed-in person can't write in a conversation, if that is so.
    pub fn refusal(&self, people: &People) -> Option<&'static str> {
        let others = || people.others(self.me());
        if self.is_alone(people) {
            return None;
        }
        let is_gone = |id| self.person(id).is_some_and(|user| !user.is_active);
        if others().any(is_gone) {
            return Some(if people.is_group() {
                "Someone in this conversation has a deactivated account."
            } else {
                "This account is deactivated."
            });
        }
        if others().all(|id| self.person(id).is_some_and(|user| user.is_bot)) {
            return None;
        }
        self.direct.refusal(people)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::fixture;

    fn with(ids: &[i64]) -> People {
        People::new(ids.iter().copied())
    }

    #[test]
    fn a_conversation_has_the_names_of_the_others() {
        let org = fixture::org();
        assert_eq!(org.title(&with(&[1, 2])), "Imke Brandt");
        assert_eq!(org.title(&with(&[1])), "Ada Novak");
        assert!(org.title(&with(&[1, 3, 2])).starts_with("Imke Brandt, Teo"));
        assert_eq!(org.title(&with(&[1, 99])), "Unknown User");
    }

    #[test]
    fn a_name_that_two_people_have_comes_with_the_email() {
        let mut org = fixture::org();
        assert_eq!(org.distinction(&with(&[1, 2]), false), None);
        assert_eq!(
            org.distinction(&with(&[1, 2]), true).as_deref(),
            Some("Harbor Works")
        );
        // Also of someone who left, and however it is capitalized.
        let mut other = org.users[1].clone();
        other.id = 40;
        other.full_name = " imke brandt".into();
        other.delivery_email = Some("imke@elsewhere.example".into());
        org.others.push(other);
        assert_eq!(
            org.distinction(&with(&[1, 2]), true).as_deref(),
            Some("2@harbor.example \u{b7} Harbor Works")
        );
        assert_eq!(
            org.distinction(&with(&[1, 3, 40]), false).as_deref(),
            Some("imke@elsewhere.example")
        );
        assert_eq!(org.distinction(&with(&[1, 3]), false), None);
    }

    #[test]
    fn one_may_write_only_to_those_the_organization_allows() {
        let mut org = fixture::org();
        assert_eq!(org.refusal(&with(&[1, 2])), None);

        org.direct.rights.with = Some(Arc::new(HashSet::from([3])));
        assert!(org.refusal(&with(&[1, 2])).is_some());
        assert_eq!(org.refusal(&with(&[1, 2, 3])), None);
        assert_eq!(org.refusal(&with(&[1])), None, "notes to oneself");
        org.users[1].is_bot = true;
        assert_eq!(org.refusal(&with(&[1, 2])), None, "a bot");

        org.direct.rights = Rights::default();
        org.direct.rights.starts = false;
        assert!(org.refusal(&with(&[1, 3])).is_some());
        org.direct.receive(with(&[1, 3]), 70, 100);
        assert_eq!(org.refusal(&with(&[1, 3])), None, "it is there already");
        org.users[2].is_active = false;
        assert!(org.refusal(&with(&[1, 3])).is_some());
    }

    #[test]
    fn a_conversation_without_a_time_stays_in_its_order() {
        let mut state = State::default();
        let recent = [(2, 30), (3, 20), (4, 10)];
        let recent = || {
            recent.map(|(id, newest)| Recent {
                people: with(&[1, id]),
                newest,
            })
        };
        state.reset(recent());
        state.date(&[(30, 900), (10, 500)]);
        let expected = [(2, 900), (3, 900), (4, 500)];
        let expected = expected.map(|(id, time)| (with(&[1, id]), time));
        assert_eq!(state.dated(), expected);
        // What is known stays known when the connection is back.
        state.reset(recent());
        assert_eq!(state.dated(), expected);
        state.receive(with(&[1, 4]), 40, 950);
        assert_eq!(state.dated()[0], (with(&[1, 4]), 950));
        assert_eq!(state.known(), HashSet::from([1, 2, 3, 4]));
    }
}
