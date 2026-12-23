//! Changes to channels.

use std::collections::{HashMap, HashSet};

use canard_model::user::Role;
use serde_json::Value;

use super::rights::{Rights, Settings};
use super::{direct, typing};

/// A property of a channel that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    /// It has another name.
    Name(String),
    /// It moved to this folder, or out of any.
    Folder(Option<i64>),
    /// It was archived, or brought back.
    Archived(bool),
    /// The current user pinned it, or let it go.
    Pinned(bool),
    /// The current user muted it, or wants to hear of it again.
    Muted(bool),
    /// The current user wants to be notified of every message in it, or only
    /// of those that mention them. `None` is what they chose for all channels.
    AllMessages(Option<bool>),
    /// The same for messages that mention everyone at once.
    MentionsOfAll(Option<bool>),
    /// The current user may not write in it any more, or may again.
    Closed(bool),
}

impl Change {
    /// Read the `property` and `value` of an update to a channel or a
    /// subscription. Properties that nothing is done with are `None`.
    pub(crate) fn from_event(event: &Value) -> Option<Self> {
        let value = event.get("value")?;
        match event.get("property")?.as_str()? {
            "name" => value.as_str().map(|name| Self::Name(name.to_owned())),
            "folder_id" if value.is_null() => Some(Self::Folder(None)),
            "folder_id" => value.as_i64().map(Some).map(Self::Folder),
            "is_archived" => value.as_bool().map(Self::Archived),
            "pin_to_top" => value.as_bool().map(Self::Pinned),
            "is_muted" => value.as_bool().map(Self::Muted),
            // The same, from servers that do not know `is_muted` yet.
            "in_home_view" => value.as_bool().map(|is_shown| Self::Muted(!is_shown)),
            "desktop_notifications" => inheritable(value).map(Self::AllMessages),
            "wildcard_mentions_notify" => inheritable(value).map(Self::MentionsOfAll),
            _ => None,
        }
    }
}

/// Read a setting of a channel, where null stands for that of all channels.
fn inheritable(value: &Value) -> Option<Option<bool>> {
    if value.is_null() {
        Some(None)
    } else {
        value.as_bool().map(Some)
    }
}

/// The user groups that nearly everyone is in. A channel that they may write
/// in is open.
const OPEN_GROUPS: [&str; 4] = [
    "role:internet",
    "role:everyone",
    "role:members",
    "role:fullmembers",
];

/// What tells the channels for news from the others. Only the register
/// response has it, so it is kept for the channels that come later.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Policy {
    /// The organization's own channel for announcements.
    news: Option<i64>,
    /// The groups in [`OPEN_GROUPS`]. `None` if the server has no groups.
    open: Option<Vec<i64>>,
    /// The signed-in person, with the groups they are in.
    own: Option<Own>,
    /// Who may write in each channel of the signed-in person.
    rules: HashMap<i64, Rule>,
    /// What decides what they may do to messages.
    settings: Settings,
    /// What that comes to.
    rights: Rights,
    /// To whom they may write.
    direct: direct::Rights,
    /// What goes for typing notices.
    typing: typing::Policy,
}

/// Who may write in a channel, as the server puts it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Rule {
    /// A group, or people and groups.
    setting: Option<Value>,
    /// From before feature level 333.
    policy: Option<i64>,
}

impl Rule {
    fn from_value(channel: &Value) -> Self {
        Self {
            setting: channel.get("can_send_message_group").cloned(),
            policy: channel.get("stream_post_policy").and_then(Value::as_i64),
        }
    }
}

/// What decides where the signed-in person may write.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Own {
    id: i64,
    role: Role,
    /// All groups there are. `None` if the server does not say who is in them.
    groups: Option<Vec<Group>>,
}

/// A user group.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    id: i64,
    /// Everyone who is in it themselves.
    members: HashSet<i64>,
    /// The groups whose members are in this one too.
    subgroups: Vec<i64>,
}

impl Group {
    fn from_value(value: &Value) -> Option<Self> {
        value.get("members")?;
        Some(Self {
            id: value.get("id")?.as_i64()?,
            members: ids(value, "members").collect(),
            subgroups: ids(value, "direct_subgroup_ids").collect(),
        })
    }
}

impl Own {
    fn from_register(body: &Value) -> Option<Self> {
        let id = body.get("user_id")?.as_i64()?;
        let people = body.get("realm_users").and_then(Value::as_array);
        let role = people
            .into_iter()
            .flatten()
            .find(|person| person.get("user_id").and_then(Value::as_i64) == Some(id))
            .map(Role::from_value)
            .unwrap_or_default();
        let groups = body.get("realm_user_groups").and_then(Value::as_array);
        Some(Self {
            id,
            role,
            groups: groups.and_then(|groups| groups.iter().map(Group::from_value).collect()),
        })
    }

    /// Whether a setting that names a group, or people and groups, takes in
    /// this person. `None` if there is no telling.
    fn is_in(&self, setting: &Value) -> Option<bool> {
        let own = groups_with(self.id, self.groups.as_ref()?);
        Some(match setting {
            Value::Number(group) => own.contains(&group.as_i64()?),
            Value::Object(_) => {
                ids(setting, "direct_members").any(|id| id == self.id)
                    || ids(setting, "direct_subgroups").any(|id| own.contains(&id))
            }
            _ => return None,
        })
    }

    /// Everyone a setting takes in that names a group, or people and groups.
    /// `None` if there is no telling.
    fn members(&self, setting: &Value) -> Option<HashSet<i64>> {
        let groups = self.groups.as_ref()?;
        let (mut members, mut pending): (HashSet<i64>, Vec<i64>) = match setting {
            Value::Number(group) => (HashSet::new(), vec![group.as_i64()?]),
            Value::Object(_) => (
                ids(setting, "direct_members").collect(),
                ids(setting, "direct_subgroups").collect(),
            ),
            _ => return None,
        };
        let mut seen = HashSet::new();
        while let Some(id) = pending.pop() {
            let group = groups.iter().find(|group| group.id == id);
            if let Some(group) = group.filter(|_| seen.insert(id)) {
                members.extend(&group.members);
                pending.extend(&group.subgroups);
            }
        }
        Some(members)
    }

    /// Take in an event about user groups.
    fn change_groups(&mut self, event: &Value) {
        let (Some(op), Some(groups)) = (event.get("op").and_then(Value::as_str), &mut self.groups)
        else {
            return;
        };
        if op == "add" {
            let added = event.get("group");
            groups.extend(added.and_then(Group::from_value));
            return;
        }
        let Some(id) = event.get("group_id").and_then(Value::as_i64) else {
            return;
        };
        if op == "remove" {
            groups.retain(|group| group.id != id);
            return;
        }
        let Some(group) = groups.iter_mut().find(|group| group.id == id) else {
            return;
        };
        match op {
            "add_members" => group.members.extend(ids(event, "user_ids")),
            "remove_members" => group.members.retain(|id| !is_named(event, *id)),
            "add_subgroups" => group.subgroups.extend(ids(event, "direct_subgroup_ids")),
            "remove_subgroups" => {
                let removed: Vec<i64> = ids(event, "direct_subgroup_ids").collect();
                group.subgroups.retain(|id| !removed.contains(id));
            }
            _ => {}
        }
    }
}

/// The groups that a person is in, also by way of other groups.
fn groups_with(person: i64, groups: &[Group]) -> Vec<i64> {
    let mut own: Vec<i64> = Vec::new();
    loop {
        let before = own.len();
        for group in groups {
            let is_in = group.members.contains(&person)
                || group.subgroups.iter().any(|id| own.contains(id));
            if is_in && !own.contains(&group.id) {
                own.push(group.id);
            }
        }
        if own.len() == before {
            return own;
        }
    }
}

/// Whether an event about a group names this person.
fn is_named(event: &Value, person: i64) -> bool {
    ids(event, "user_ids").any(|id| id == person)
}

fn ids<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = i64> + 'a {
    let list = value.get(field).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_i64)
}

impl Policy {
    /// Read the policy from the `/api/v1/register` response body.
    pub(crate) fn from_register(body: &Value) -> Self {
        let is_open = |group: &&Value| {
            group
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| OPEN_GROUPS.contains(&name))
        };
        let mut policy = Self {
            news: body
                .get("realm_new_stream_announcements_stream_id")
                .or_else(|| body.get("realm_notifications_stream_id"))
                .and_then(Value::as_i64),
            open: body.get("realm_user_groups").map(|groups| {
                groups
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(is_open)
                    .filter_map(|group| group.get("id")?.as_i64())
                    .collect()
            }),
            own: Own::from_register(body),
            rules: HashMap::new(),
            settings: Settings::from_register(body),
            rights: Rights::default(),
            direct: direct::Rights::default(),
            typing: typing::Policy::from_register(body),
        };
        policy.learn(body);
        policy.rights = policy.settings.rights(&policy);
        policy.direct = policy.settings.direct(&policy);
        policy
    }

    /// The id of the signed-in person.
    pub(crate) fn me(&self) -> i64 {
        self.own.as_ref().map_or(0, |own| own.id)
    }

    /// To whom they may write.
    pub(crate) fn direct(&self) -> &direct::Rights {
        &self.direct
    }

    /// The same after an event that [`new_rights`](Self::new_rights) had, if
    /// it is not as it was.
    pub(crate) fn new_direct(&mut self, event: &Value) -> Option<direct::Rights> {
        let kind = event.get("type").and_then(Value::as_str);
        if !matches!(kind, Some("realm" | "user_group")) {
            return None;
        }
        let direct = self.settings.direct(self);
        let is_new = direct != self.direct;
        self.direct.clone_from(&direct);
        is_new.then_some(direct)
    }

    /// What goes for typing notices.
    pub(crate) fn typing(&self) -> typing::Policy {
        self.typing
    }

    /// The same after this event, if it is not as it was.
    pub(crate) fn new_typing(&mut self, event: &Value) -> Option<typing::Policy> {
        self.typing.follow(event).then_some(self.typing)
    }

    /// Everyone a setting takes in, if that is clear.
    pub(super) fn members(&self, setting: &Value) -> Option<HashSet<i64>> {
        self.own.as_ref()?.members(setting)
    }

    /// What the signed-in person may do to messages.
    pub(crate) fn rights(&self) -> Rights {
        self.rights
    }

    /// The same after an event that [`follow`](Self::follow) had, if it is
    /// not as it was.
    pub(crate) fn new_rights(&mut self, event: &Value) -> Option<Rights> {
        match event.get("type").and_then(Value::as_str) {
            Some("realm") => self.settings.follow(event),
            Some("realm_user" | "user_group") => {}
            _ => return None,
        }
        let rights = self.settings.rights(self);
        let is_new = rights != self.rights;
        self.rights = rights;
        is_new.then_some(rights)
    }

    /// The role of the signed-in person.
    pub(super) fn role(&self) -> Role {
        self.own.as_ref().map(|own| own.role).unwrap_or_default()
    }

    /// Whether they are in a group that a setting names, if that is clear.
    pub(super) fn is_in(&self, setting: &Value) -> Option<bool> {
        self.own.as_ref()?.is_in(setting)
    }

    /// Whether the signed-in person may not write in the channel `value`.
    pub(crate) fn is_closed(&self, value: &Value) -> bool {
        self.forbids(&Rule::from_value(value))
    }

    /// Whether a rule keeps the signed-in person from writing. When it is not
    /// clear they may, and the server has the last word.
    fn forbids(&self, rule: &Rule) -> bool {
        let Some(own) = &self.own else {
            return false;
        };
        if let Some(setting) = &rule.setting {
            return own.is_in(setting) == Some(false);
        }
        let is_administrator = matches!(own.role, Role::Owner | Role::Administrator);
        match rule.policy {
            Some(2) => !is_administrator,
            Some(4) => !is_administrator && own.role != Role::Moderator,
            _ => false,
        }
    }

    /// Take in an event that can change where the signed-in person may write:
    /// about their role, a group or a channel. Returns the channels where it
    /// did, with whether each is closed now.
    pub(crate) fn follow(&mut self, event: &Value) -> Vec<(i64, bool)> {
        let word = |field: &str| event.get(field).and_then(Value::as_str);
        let before: HashMap<i64, bool> = match word("type") {
            Some("realm_user" | "user_group" | "stream" | "subscription") => self
                .rules
                .iter()
                .map(|(id, rule)| (*id, self.forbids(rule)))
                .collect(),
            _ => return Vec::new(),
        };
        match (word("type"), word("op")) {
            (Some("realm_user"), Some("update")) => self.change_role(event),
            (Some("user_group"), _) => {
                if let Some(own) = &mut self.own {
                    own.change_groups(event);
                }
            }
            (Some("subscription"), Some("add")) => self.learn(event),
            (Some("stream"), Some("update")) => self.change_rule(event),
            _ => return Vec::new(),
        }
        let mut changed: Vec<(i64, bool)> = before
            .into_iter()
            .filter_map(|(id, was_closed)| {
                let is_closed = self.forbids(self.rules.get(&id)?);
                (is_closed != was_closed).then_some((id, is_closed))
            })
            .collect();
        changed.sort_unstable();
        changed
    }

    fn change_role(&mut self, event: &Value) {
        let (Some(own), Some(person)) = (&mut self.own, event.get("person")) else {
            return;
        };
        let is_own = person.get("user_id").and_then(Value::as_i64) == Some(own.id);
        if is_own && person.get("role").is_some() {
            own.role = Role::from_value(person);
        }
    }

    fn change_rule(&mut self, event: &Value) {
        let id = event.get("stream_id").and_then(Value::as_i64);
        let Some(rule) = id.and_then(|id| self.rules.get_mut(&id)) else {
            return;
        };
        let value = event.get("value");
        match event.get("property").and_then(Value::as_str) {
            Some("can_send_message_group") => rule.setting = value.cloned(),
            Some("stream_post_policy") => rule.policy = value.and_then(Value::as_i64),
            _ => {}
        }
    }

    /// Remember the rules of the `subscriptions` in `body`.
    fn learn(&mut self, body: &Value) {
        let channels = body.get("subscriptions").and_then(Value::as_array);
        for channel in channels.into_iter().flatten() {
            if let Some(id) = channel.get("stream_id").and_then(Value::as_i64) {
                self.rules.insert(id, Rule::from_value(channel));
            }
        }
    }

    /// Whether the channel `value` is for news: the organization's own, or
    /// one that only some people may write in.
    pub(crate) fn is_announcements(&self, value: &Value) -> bool {
        let id = value.get("stream_id").and_then(Value::as_i64);
        (id.is_some() && id == self.news) || self.is_restricted(value)
    }

    fn is_restricted(&self, value: &Value) -> bool {
        match (value.get("can_send_message_group"), &self.open) {
            (Some(Value::Number(id)), Some(open)) => {
                !id.as_i64().is_some_and(|id| open.contains(&id))
            }
            (Some(Value::Object(setting)), Some(open)) => !setting
                .get("direct_subgroups")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .any(|id| open.contains(&id)),
            // Before feature level 333: administrators only, or moderators only.
            _ => matches!(
                value.get("stream_post_policy").and_then(Value::as_i64),
                Some(2 | 4)
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_change_is_read_from_its_property() {
        let change = |property: &str, value: Value| {
            Change::from_event(&json!({"property": property, "value": value}))
        };
        assert_eq!(change("folder_id", json!(3)), Some(Change::Folder(Some(3))));
        assert_eq!(change("folder_id", Value::Null), Some(Change::Folder(None)));
        assert_eq!(
            change("is_archived", json!(true)),
            Some(Change::Archived(true))
        );
        assert_eq!(
            change("pin_to_top", json!(false)),
            Some(Change::Pinned(false))
        );
        let name = Change::Name("harbor".into());
        assert_eq!(change("name", json!("harbor")), Some(name));
        for (value, expected) in [(json!(true), Some(true)), (Value::Null, None)] {
            let all = change("desktop_notifications", value.clone());
            assert_eq!(all, Some(Change::AllMessages(expected)));
            let mentions = change("wildcard_mentions_notify", value);
            assert_eq!(mentions, Some(Change::MentionsOfAll(expected)));
        }
        assert_eq!(change("desktop_notifications", json!("odd")), None);
        assert_eq!(change("color", json!("#fff")), None);
        assert_eq!(change("is_archived", json!("odd")), None);
    }

    #[test]
    fn a_channel_is_closed_to_those_who_are_in_none_of_its_groups() {
        let register = |person: i64| {
            json!({
                "user_id": person,
                "realm_users": [{"user_id": 1, "role": 200}, {"user_id": 2, "role": 400}],
                "realm_user_groups": [
                    {"id": 11, "name": "role:everyone", "members": [2], "direct_subgroup_ids": [12]},
                    {"id": 12, "name": "role:administrators", "members": [1],
                     "direct_subgroup_ids": []},
                ],
            })
        };
        let administrator = Policy::from_register(&register(1));
        let member = Policy::from_register(&register(2));
        for (channel, is_closed) in [
            (json!({"can_send_message_group": 11}), false),
            (json!({"can_send_message_group": 12}), true),
            (
                json!({"can_send_message_group": {"direct_members": [2], "direct_subgroups": [12]}}),
                false,
            ),
            (json!({"stream_post_policy": 2}), true),
            (json!({"stream_post_policy": 1}), false),
            (json!({}), false),
        ] {
            assert!(!administrator.is_closed(&channel), "{channel}");
            assert_eq!(member.is_closed(&channel), is_closed, "{channel}");
        }
    }

    #[test]
    fn the_right_to_write_follows_roles_groups_and_channels() {
        let body = json!({
            "user_id": 2,
            "realm_users": [{"user_id": 2, "role": 400}],
            "realm_user_groups": [
                {"id": 11, "name": "role:everyone", "members": [2], "direct_subgroup_ids": [12]},
                {"id": 12, "name": "role:moderators", "members": [], "direct_subgroup_ids": []},
                {"id": 13, "name": "harbor", "members": [], "direct_subgroup_ids": []},
            ],
            "subscriptions": [
                {"stream_id": 1, "can_send_message_group": 11},
                {"stream_id": 2, "can_send_message_group": 12},
                {"stream_id": 3, "stream_post_policy": 4},
            ],
        });
        let mut policy = Policy::from_register(&body);
        for (event, changed) in [
            // Their role, which older servers go by, and the group it comes with.
            (
                json!({"type": "realm_user", "op": "update",
                       "person": {"user_id": 2, "role": 300}}),
                vec![(3, false)],
            ),
            (
                json!({"type": "realm_user", "op": "update",
                       "person": {"user_id": 9, "role": 300}}),
                vec![],
            ),
            (
                json!({"type": "user_group", "op": "add_members", "group_id": 12,
                       "user_ids": [2]}),
                vec![(2, false)],
            ),
            (
                json!({"type": "user_group", "op": "remove_members", "group_id": 12,
                       "user_ids": [2]}),
                vec![(2, true)],
            ),
            // By way of another group.
            (
                json!({"type": "user_group", "op": "add_members", "group_id": 13,
                       "user_ids": [2]}),
                vec![],
            ),
            (
                json!({"type": "user_group", "op": "add_subgroups", "group_id": 12,
                       "direct_subgroup_ids": [13]}),
                vec![(2, false)],
            ),
            (
                json!({"type": "user_group", "op": "remove", "group_id": 13}),
                vec![(2, true)],
            ),
            // The channels themselves.
            (
                json!({"type": "stream", "op": "update", "stream_id": 2,
                       "property": "can_send_message_group",
                       "value": {"direct_members": [2], "direct_subgroups": []}}),
                vec![(2, false)],
            ),
            (
                json!({"type": "stream", "op": "update", "stream_id": 1,
                       "property": "can_send_message_group", "value": 12}),
                vec![(1, true)],
            ),
            (
                json!({"type": "stream", "op": "update", "stream_id": 3,
                       "property": "stream_post_policy", "value": 2}),
                vec![(3, true)],
            ),
        ] {
            assert_eq!(policy.follow(&event), changed, "{event}");
        }
        // A channel that was joined since then counts too.
        let _ = policy.follow(&json!({"type": "subscription", "op": "add",
            "subscriptions": [{"stream_id": 4, "can_send_message_group": 12}]}));
        let back = json!({"type": "user_group", "op": "add_members", "group_id": 12,
                          "user_ids": [2]});
        assert_eq!(policy.follow(&back), [(1, false), (4, false)]);
    }

    #[test]
    fn a_channel_is_open_when_the_server_does_not_say_who_is_in_a_group() {
        let policy = Policy::from_register(&json!({
            "user_id": 1,
            "realm_user_groups": [{"id": 12, "name": "role:administrators"}],
        }));
        assert!(!policy.is_closed(&json!({"can_send_message_group": 12})));
    }

    #[test]
    fn a_channel_is_restricted_unless_a_wide_group_may_write() {
        let policy = Policy::from_register(&json!({"realm_user_groups": [
            {"id": 11, "name": "role:everyone"},
            {"id": 12, "name": "role:administrators"},
        ]}));
        for (setting, restricted) in [
            (json!(11), false),
            (json!(12), true),
            (json!({"direct_members": [5], "direct_subgroups": []}), true),
            (
                json!({"direct_members": [5], "direct_subgroups": [11]}),
                false,
            ),
        ] {
            let channel = json!({"can_send_message_group": setting, "stream_post_policy": 1});
            assert_eq!(policy.is_announcements(&channel), restricted, "{channel}");
        }
        // Older servers.
        let old = |policy: i64| {
            Policy::default().is_announcements(&json!({"stream_post_policy": policy}))
        };
        assert!(!old(1) && old(2) && !old(3) && old(4));
        assert!(!Policy::default().is_announcements(&json!({})));
    }
}
