//! The profile of a user: beside the direct conversation with them, and on a
//! card over the window.

use canard_model::people::People;
use canard_model::profile::{Field, Kind};
use canard_model::user::{Role, User};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use ui::component;
use ui::component::anchor::Edges;
use ui::{Element, Widget};

use super::Panes;
use super::context;
use super::direct::avatar;
use super::name;
use crate::org::Org;

/// The name shown for a user that the server did not send.
pub const UNKNOWN: &str = "Unknown User";

/// The messages of the profile card.
#[derive(Debug, Clone)]
pub enum Message {
    /// A user was pressed, so open their card.
    Open {
        id: i64,
        edges: Edges,
    },
    Close,
    /// Close the card and focus the text field of the conversation.
    Escape,
    /// The text of the message field changed.
    Write(String),
    /// Send the message in the field.
    Send,
    /// An item was chosen in the menu of the card.
    Context(context::Message),
}

/// The open profile card, with the message that is typed on it.
pub struct State {
    id: i64,
    /// How far the pressed element extends around the pointer. The card opens
    /// next to it.
    edges: Edges,
    words: String,
}

impl State {
    /// A card for the user with this id.
    pub fn new(id: i64, edges: Edges) -> Self {
        Self {
            id,
            edges,
            words: String::new(),
        }
    }

    /// The id of the user.
    pub fn id(&self) -> i64 {
        self.id
    }

    /// Set the text of the message field.
    pub fn write(&mut self, words: String) {
        self.words = words;
    }

    /// The recipient and the text of the message, unless it is empty.
    pub fn message(&self) -> Option<(i64, &str)> {
        let words = self.words.trim();
        (!words.is_empty()).then_some((self.id, words))
    }
}

/// The profile that fills the pane beside a direct conversation, at the time
/// `now`. Fields that the server did not send are left out.
pub fn view<'a, Message: Clone + 'static>(org: &'a Org, id: i64, now: i64) -> Element<'a, Message> {
    let (profile, user) = start(org, id);
    let Some(user) = user else {
        return profile.into();
    };
    let role = (!user.is_bot && user.is_active).then(|| role(user.role));
    let profile = profile
        .fact("Role", role)
        .fact("Email", user.delivery_email.as_deref())
        .fact("Member Since", user.date_joined.as_deref().and_then(joined))
        .fact("Local Time", local_time(user, now));
    fields(org, user)
        .fold(profile, |profile, (field, words)| {
            profile.fact(field.name.as_str(), Some(words))
        })
        .into()
}

/// The compact profile on the open card, with how far the pressed element
/// extends around the pointer. `other` are the names of the other organizations
/// that the user is in.
pub fn card<'a>(
    panes: &'a Panes,
    org: &'a Org,
    other: &[&str],
    now: i64,
) -> Option<(Edges, Element<'a, Message>)> {
    let card = panes.card.as_ref()?;
    let id = card.id;
    let (profile, user) = start(org, id);
    let Some(user) = user else {
        return Some((card.edges, profile.card()));
    };
    let (pronouns, fields): (Vec<_>, Vec<_>) =
        fields(org, user).partition(|(field, _)| field.kind == Kind::Pronouns);
    let line = user.delivery_email.clone().into_iter();
    let line = line.chain(pronouns.into_iter().map(|(_, words)| words));
    let line: Vec<String> = line.collect();
    let time = local_time(user, now).map(|time| format!("{time} local time"));
    let is_member = !user.is_bot && user.is_active;
    let role = is_member.then(|| role(user.role));
    let groups = org
        .groups
        .iter()
        .filter(|group| !group.is_system && !group.is_deactivated);
    let groups = groups.filter(|group| group.people.contains(&id));
    let groups = groups.map(|group| group.name.as_str());
    let profile = profile
        .line(line.join(" \u{b7} "))
        .time(time)
        .groups(role.into_iter().chain(groups));
    let profile = fields.into_iter().fold(profile, |profile, (field, words)| {
        profile.fact(field.name.as_str(), Some(short(words)))
    });
    let profile = profile.fact(
        "Mutual Organizations",
        (!other.is_empty()).then(|| other.join(", ")),
    );
    let items = context::about(panes, org, id).unwrap_or_default();
    let items = items.into_iter().map(|group| {
        let items = group.into_iter();
        items.map(|item| item.map(Message::Context)).collect()
    });
    let profile = profile.menu(items.collect());
    let can_write =
        id != org.me() && user.is_active && org.refusal(&People::new([org.me(), id])).is_none();
    let profile = if can_write {
        let hint = format!("Message @{}", user.full_name);
        profile.field(hint, &card.words, Message::Write, Message::Send)
    } else {
        profile
    };
    Some((card.edges, profile.card().boxed()))
}

/// The parts that the profile and the card share, and the user if they are
/// known.
fn start<'a, Message>(
    org: &'a Org,
    id: i64,
) -> (component::profile::Profile<'a, Message>, Option<&'a User>) {
    // In a direct conversation with oneself, both ids are the same.
    let people = People::new([org.me(), id]);
    let name = org.name_of(id).unwrap_or(UNKNOWN);
    let mut profile = component::profile(id, avatar(org, &people), name);
    let user = org.person(id);
    if let Some(user) = user {
        profile = profile
            .app(user.is_bot)
            .rank(name::rank(user))
            .fact("Status", (!user.is_active).then_some("Deactivated"));
    }
    if let Some(status) = org.statuses.get(&id) {
        let symbol = status.emoji.as_ref().map(|emoji| org.emoji.symbol(emoji));
        profile = profile.status(symbol, status.words.as_str());
    }
    (profile, user)
}

/// The custom profile fields that the user filled in.
fn fields<'a>(org: &'a Org, user: &'a User) -> impl Iterator<Item = (&'a Field, String)> {
    org.fields.iter().filter_map(|field| {
        let value = user.profile.get(&field.id)?;
        Some((field, words(org, field, value)?))
    })
}

fn local_time(user: &User, now: i64) -> Option<String> {
    clock(user.timezone.as_deref()?, now)
}

/// The start of a long text, cut at the end of a word.
fn short(words: String) -> String {
    /// About as many characters as fit in four lines.
    const MAX: usize = 140;

    let lines: Vec<&str> = words.lines().take(4).collect();
    let start: String = lines.join("\n").chars().take(MAX).collect();
    if start.chars().count() == words.chars().count() {
        return words;
    }
    // Cut at the last space.
    let end = start.rfind(char::is_whitespace).unwrap_or(start.len());
    format!("{}\u{2026}", start[..end].trim_end())
}

fn role(role: Role) -> &'static str {
    match role {
        Role::Owner => "Owner",
        Role::Administrator => "Administrator",
        Role::Moderator => "Moderator",
        Role::Member => "Member",
        Role::Guest => "Guest",
    }
}

/// The day of an RFC 3339 time. Older servers leave out the time zone.
fn joined(time: &str) -> Option<String> {
    let day = match time.parse::<Timestamp>() {
        Ok(time) => time.to_zoned_datetime(TimeZone::system()).date(),
        Err(_) => time.get(..10)?.parse().ok()?,
    };
    Some(day.strftime("%b %-d, %Y").to_string())
}

/// The time of day in a time zone at the time `now`.
fn clock(zone: &str, now: i64) -> Option<String> {
    let zone = TimeZone::get(zone).ok()?;
    let now = Timestamp::from_second(now).ok()?.to_zoned_datetime(zone);
    Some(now.strftime("%-I:%M %p").to_string())
}

/// The value of a profile field as text. `None` if it can't be read or refers
/// to an unknown choice or user.
fn words(org: &Org, field: &Field, value: &str) -> Option<String> {
    match &field.kind {
        Kind::Choice(choices) => choices.get(value).cloned(),
        Kind::Date => {
            let day: Date = value.parse().ok()?;
            Some(day.strftime("%B %-d, %Y").to_string())
        }
        Kind::People => {
            let ids: Vec<i64> = serde_json::from_str(value).ok()?;
            let names: Vec<&str> = ids.iter().filter_map(|id| org.name_of(*id)).collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        Kind::Text | Kind::Paragraph | Kind::Link | Kind::Pronouns => Some(value.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn a_time_is_that_of_the_person() {
        let noon = 1_767_268_800;
        assert_eq!(clock("Asia/Tokyo", noon).as_deref(), Some("9:00 PM"));
        assert_eq!(clock("Atlantis/Harbor", noon), None);
    }

    #[test]
    fn a_day_is_read_with_and_without_a_zone() {
        for time in ["2016-10-10T12:00:00+00:00", "2016-10-10T12:00:00"] {
            assert_eq!(joined(time).as_deref(), Some("Oct 10, 2016"));
        }
        assert_eq!(joined("some day"), None);
    }

    #[test]
    fn values_with_a_label_show_the_label() {
        let org = fixture::org();
        let field = |kind| Field {
            id: 1,
            name: "Field".into(),
            kind,
        };
        let choices = Kind::Choice([("0".to_owned(), "Low".to_owned())].into());
        let name = org.users[1].full_name.clone();
        for (kind, value, expected) in [
            (choices.clone(), "0", Some("Low".into())),
            (choices, "7", None),
            (Kind::Date, "1990-04-17", Some("April 17, 1990".into())),
            (Kind::People, "[2]", Some(name)),
            (Kind::Text, "they/them", Some("they/them".into())),
        ] {
            assert_eq!(words(&org, &field(kind), value), expected);
        }
    }
}
