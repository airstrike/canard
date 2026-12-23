//! The list of members beside the conversation.

use std::iter;

use canard_client::presence::Status;
use canard_model::people::People;
use canard_model::user::User;
use ui::Element;
use ui::component::anchor::{self, Reach};
use ui::component::window::Room;
use ui::component::{Presence, Rank, context, person, section};

use crate::app::{avatar, name};
use crate::org;

/// Whether the list is there.
#[derive(Debug, Clone, Default)]
pub struct State {
    /// Whether it is hidden where a window has room for it.
    pub is_hidden: bool,
    /// Whether it is on top of the conversation in a window without room.
    is_over: bool,
}

impl State {
    /// Start as it was at the last start.
    pub fn new(is_hidden: bool) -> Self {
        Self {
            is_hidden,
            is_over: false,
        }
    }

    /// Whether they are to be seen.
    pub fn is_shown(&self, room: Room) -> bool {
        match room {
            Room::Beside => !self.is_hidden,
            Room::Over => self.is_over,
        }
    }

    /// Show them, or hide them.
    pub fn toggle(&mut self, room: Room) {
        match room {
            Room::Beside => self.is_hidden = !self.is_hidden,
            Room::Over => self.is_over = !self.is_over,
        }
    }

    /// Bring them back where they have their place.
    pub fn show(&mut self, room: Room) {
        match room {
            Room::Beside => self.is_hidden = false,
            Room::Over => self.is_over = true,
        }
    }

    /// Clear the conversation.
    pub fn leave(&mut self) {
        self.is_over = false;
    }
}

/// The active members of the organization: those who run it and are around
/// by rank, then everyone else who is around, then everyone who is not.
/// `on_press` opens the card of one of them, and `on_menu` their menu.
pub fn view<'a, Message: Clone + 'static>(
    org: &'a org::Org,
    names: name::Style,
    on_press: impl Fn(i64, Reach) -> Message + Clone + 'a,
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
            member(org, user, presence, names),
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

/// Everyone in a group conversation.
pub fn group<'a, Message: Clone + 'static>(
    org: &'a org::Org,
    people: &People,
    names: name::Style,
    on_press: impl Fn(i64, Reach) -> Message + Clone + 'a,
    on_menu: impl Fn(i64) -> Message,
) -> Element<'a, Message> {
    let known = people.ids().iter().filter_map(|id| org.person(*id));
    let mut known: Vec<&User> = known.collect();
    known.sort_by_key(|user| user.full_name.to_lowercase());
    let heading = section::label("Members").count(people.ids().len());
    let members = known.into_iter().map(|user| {
        let presence = presence(org, user.id);
        let member = pressable(
            member(org, user, presence, names),
            user.id,
            on_press.clone(),
        );
        context::target(member, on_menu(user.id)).into()
    });
    person::members(iter::once(heading.into()).chain(members).collect())
}

/// A row that publishes `on_press` for the person with this id.
fn pressable<'a, Message: 'a>(
    member: person::Member<'a>,
    id: i64,
    on_press: impl Fn(i64, Reach) -> Message + 'a,
) -> Element<'a, Message> {
    let row = anchor::pressable(member, move |reach| on_press(id, reach));
    row.row().into()
}

fn member<'a>(
    org: &'a org::Org,
    user: &'a User,
    presence: Presence,
    names: name::Style,
) -> person::Member<'a> {
    let picture = avatar::picture(&org.avatar_cache, user.id);
    person::member(user.id, &user.full_name, picture, presence)
        .tone(names.tone(user.id, Some(user)))
        .rank(name::rank(user))
        .app(user.is_bot)
}

/// Whether this person is around, as far as the server has said.
///
/// The app does not report its own presence, so the server may think that the
/// signed-in person is away while they use it.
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
        _ => Presence::Offline,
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

    /// The words of the list from top to bottom.
    fn words(org: &org::Org) -> Vec<String> {
        let mut ui = testing::view(view(org, name::Style::Plain, |_, _| (), |_| ()), SIZE);
        testing::words(&mut ui)
            .into_iter()
            .filter(|word| word.chars().count() > 2)
            .collect()
    }

    #[test]
    fn people_are_listed_once_by_rank_and_presence() {
        let mut org = fixture::org();
        // Ada runs the place and is around, Noor does too and is not.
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
