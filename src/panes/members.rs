//! The list of members beside the conversation.

use std::iter;

use canard_client::presence::Status;
use canard_model::people::People;
use canard_model::user::User;
use ui::Element;
use ui::component::anchor::{self, Edges};
use ui::component::window::Room;
use ui::component::{Presence, Rank, context, person, section};

use crate::org;
use crate::panes::{avatar, name};

/// Whether a panel on the right is shown: the member list, or the user profile
/// in a direct conversation.
#[derive(Debug, Clone, Default)]
pub struct State {
    /// Whether it is hidden in a window that has room for it beside the
    /// conversation.
    pub is_hidden: bool,
    /// Whether it is open on top of the conversation, in a window without room
    /// for it.
    is_over: bool,
}

impl State {
    /// Start with the value that the cache saved.
    pub fn new(is_hidden: bool) -> Self {
        Self {
            is_hidden,
            is_over: false,
        }
    }

    /// Whether the panel is shown in this `room`.
    pub fn is_shown(&self, room: Room) -> bool {
        match room {
            Room::Beside => !self.is_hidden,
            Room::Over => self.is_over,
        }
    }

    /// Show or hide the panel.
    pub fn toggle(&mut self, room: Room) {
        match room {
            Room::Beside => self.is_hidden = !self.is_hidden,
            Room::Over => self.is_over = !self.is_over,
        }
    }

    /// Show the panel.
    pub fn show(&mut self, room: Room) {
        match room {
            Room::Beside => self.is_hidden = false,
            Room::Over => self.is_over = true,
        }
    }

    /// Close the panel if it is on top of the conversation.
    pub fn leave(&mut self) {
        self.is_over = false;
    }
}

/// The member list with the active users of the organization. First come those
/// who are online or idle, with the owners, administrators and moderators in
/// groups of their own, then everyone who is offline. `on_press` opens the
/// profile card of a user, and `on_menu` their menu.
pub fn view<'a, Message: Clone + 'static>(
    org: &'a org::Org,
    names: name::Style,
    is_compact: bool,
    on_press: impl Fn(i64, Edges) -> Message + Clone + 'a,
    on_menu: impl Fn(i64) -> Message,
) -> Element<'a, Message> {
    let mut ranked = Rank::ALL.map(|rank| (rank, Vec::new()));
    let mut online = Vec::new();
    let mut offline = Vec::new();
    let active = org.users.iter().filter(|user| user.is_active);
    for user in active {
        let presence = presence(org, user.id);
        let rank = name::rank(user);
        let group = match (presence, rank) {
            (Presence::Offline, _) => &mut offline,
            (_, None) => &mut online,
            (_, Some(rank)) => ranked
                .iter_mut()
                .find(|(other, _)| *other == rank)
                .map_or(&mut online, |(_, group)| group),
        };
        let member = pressable(
            member(org, user, presence, names, is_compact),
            user.id,
            on_press.clone(),
        );
        group.push(context::target(member, on_menu(user.id)).into());
    }
    let ranked = ranked
        .into_iter()
        .map(|(rank, members)| (rank.plural(), members));
    let around = [("Online", online), ("Offline", offline)];
    let mut rows: Vec<Element<'a, Message>> = Vec::with_capacity(org.users.len() + 5);
    for (heading, members) in ranked.chain(around) {
        if !members.is_empty() {
            rows.push(section::label(heading).count(members.len()).into());
            rows.extend(members);
        }
    }
    person::members(rows)
}

/// The member list of a group conversation.
pub fn group<'a, Message: Clone + 'static>(
    org: &'a org::Org,
    people: &People,
    names: name::Style,
    is_compact: bool,
    on_press: impl Fn(i64, Edges) -> Message + Clone + 'a,
    on_menu: impl Fn(i64) -> Message,
) -> Element<'a, Message> {
    let known = people.ids().iter().filter_map(|id| org.person(*id));
    let mut known: Vec<&User> = known.collect();
    known.sort_by_key(|user| user.full_name.to_lowercase());
    let heading = section::label("Members").count(people.ids().len());
    let members = known.into_iter().map(|user| {
        let presence = presence(org, user.id);
        let member = pressable(
            member(org, user, presence, names, is_compact),
            user.id,
            on_press.clone(),
        );
        context::target(member, on_menu(user.id)).into()
    });
    person::members(iter::once(heading.into()).chain(members).collect())
}

/// A row that publishes `on_press` for the user with this id.
fn pressable<'a, Message: 'a>(
    member: person::Member<'a>,
    id: i64,
    on_press: impl Fn(i64, Edges) -> Message + 'a,
) -> Element<'a, Message> {
    let row = anchor::pressable(member, move |edges| on_press(id, edges));
    row.row().into()
}

fn member<'a>(
    org: &'a org::Org,
    user: &'a User,
    presence: Presence,
    names: name::Style,
    is_compact: bool,
) -> person::Member<'a> {
    let member = person::member(&user.full_name, presence)
        .tone(names.tone(user.id, Some(user)))
        .rank(name::rank(user))
        .app(user.is_bot);
    if is_compact {
        member
    } else {
        member.avatar(user.id, avatar::picture(&org.avatar_cache, user.id))
    }
}

/// The presence of a user, as far as the server has sent it.
///
/// The app does not report its own presence, so the server may consider the
/// signed-in user offline while they use it. They are shown as active while
/// connected.
pub fn presence(org: &org::Org, user_id: i64) -> Presence {
    let is_self = org
        .self_user
        .as_ref()
        .is_some_and(|user| user.id == user_id);
    if is_self && org.is_connected {
        return Presence::Active;
    }
    match org.presence.get(&user_id) {
        Some(Status::Active) => Presence::Active,
        Some(Status::Idle) => Presence::Idle,
        Some(Status::Offline) | None => Presence::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use canard_client::event_queue;
    use canard_model::user::Role;
    use ui::component::Tone;
    use ui::testing;

    const SIZE: (f32, f32) = (240.0, 800.0);

    /// The text of the list from top to bottom.
    fn words(org: &org::Org) -> Vec<String> {
        let mut ui = testing::view(
            view(org, name::Style::Plain, false, |_, _| (), |_| ()),
            SIZE,
        );
        testing::words(&mut ui)
            .into_iter()
            .filter(|word| word.chars().count() > 2)
            .collect()
    }

    #[test]
    fn people_are_listed_once_by_rank_and_presence() {
        let mut org = fixture::org();
        // Ada and Noor are both owners. Ada is online, Noor is not.
        org.users[0].role = Role::Owner;
        org.users[4].role = Role::Owner;
        org.users[2].role = Role::Moderator;
        org.users[5].is_bot = true;
        assert_eq!(
            words(&org),
            [
                "Owners \u{2014} 1",
                "Ada Novak",
                "Moderators \u{2014} 1",
                "Teo Marchetti",
                "Online \u{2014} 2",
                "Imke Brandt",
                "Bartholomew Featherstonehaugh-Quill",
                "Offline \u{2014} 2",
                "Noor Haddad",
                "Sunniva Lie",
                "APP",
            ]
        );
    }

    #[test]
    fn a_new_role_moves_someone_to_its_group() {
        let mut org = fixture::org();
        assert_eq!(words(&org)[0], "Online \u{2014} 4");
        let _ = org.handle_event(event_queue::Event::User(event_queue::user::Change::Role {
            user_id: 2,
            role: Role::Administrator,
        }));
        let words = words(&org);
        assert_eq!(words[..2], ["Administrators \u{2014} 1", "Imke Brandt"]);
        assert_eq!(words[2], "Online \u{2014} 3");
        let tone = name::Style::Plain.tone(2, org.users.get(1));
        assert_eq!(tone, Tone::Rank(Rank::Administrator));
    }

    #[test]
    fn the_signed_in_person_is_online_while_connected() {
        let mut org = fixture::org();
        org.presence.clear();
        assert_eq!(presence(&org, 1), Presence::Offline);
        org.is_connected = true;
        assert_eq!(presence(&org, 1), Presence::Active);
        assert_eq!(presence(&org, 2), Presence::Offline);
    }
}
