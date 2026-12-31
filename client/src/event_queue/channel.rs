//! Changes to channels, and who may write in them.

use std::collections::{HashMap, HashSet};

use canard_model::stream::Color;
use canard_model::user::Role;
use serde_json::Value;

use super::rights::{Rights, Settings};
use super::{direct, typing};

/// A change to one property of a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// It was renamed.
    Name(String),
    /// It was moved to this folder, or out of its folder.
    Folder(Option<i64>),
    /// It was archived or unarchived.
    Archived(bool),
    /// The current user pinned or unpinned it.
    Pinned(bool),
    /// The current user muted or unmuted it.
    Muted(bool),
    /// The current user picked another color for it.
    Color(Color),
    /// Whether the current user is notified of every message in it, or only of
    /// mentions. `None` means their default for all channels.
    AllMessages(Option<bool>),
    /// Whether mentions of everyone, such as `@all`, notify the current user.
    /// `None` means their default for all channels.
    MentionsOfAll(Option<bool>),
    /// Whether the current user is not allowed to write in it.
    Closed(bool),
}

impl Change {
    /// Read an event that updates the `property` of a channel or a subscription
    /// to `value`. `None` for a property that Canard doesn't use.
    pub(crate) fn from_event(event: &Value) -> Option<Self> {
        let value = event.get("value")?;
        match event.get("property")?.as_str()? {
            "name" => value.as_str().map(|name| Self::Name(name.to_owned())),
            "folder_id" if value.is_null() => Some(Self::Folder(None)),
            "folder_id" => value.as_i64().map(Some).map(Self::Folder),
            "is_archived" => value.as_bool().map(Self::Archived),
            "pin_to_top" => value.as_bool().map(Self::Pinned),
            "is_muted" => value.as_bool().map(Self::Muted),
            // The opposite of `is_muted`, from servers that don't have that
            // yet.
            "in_home_view" => value.as_bool().map(|is_shown| Self::Muted(!is_shown)),
            "color" => value.as_str().and_then(Color::from_hex).map(Self::Color),
            "desktop_notifications" => inheritable(value).map(Self::AllMessages),
            "wildcard_mentions_notify" => inheritable(value).map(Self::MentionsOfAll),
            _ => None,
        }
    }
}

/// Read a channel setting where null means the user's default for all channels.
fn inheritable(value: &Value) -> Option<Option<bool>> {
    if value.is_null() {
        Some(None)
    } else {
        value.as_bool().map(Some)
    }
}

/// The system groups that contain nearly everyone. A channel is open if one of
/// them may write in it.
const OPEN_GROUPS: [&str; 4] = [
    "role:internet",
    "role:everyone",
    "role:members",
    "role:fullmembers",
];

/// The settings of the organization and its groups that decide what the
/// signed-in user may do. Most are only in the register response, so they are
/// kept to apply them to later events and to channels that are joined later.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Policy {
    /// The channel where the organization announces new channels.
    announcements: Option<i64>,
    /// The ids of the [`OPEN_GROUPS`]. `None` if the server sends no groups.
    open: Option<Vec<i64>>,
    /// The signed-in user with their role, and all groups.
    own: Option<Own>,
    /// Who may write in each channel that the signed-in user is subscribed to.
    rules: HashMap<i64, Rule>,
    /// The organization settings that decide what they may do to messages.
    settings: Settings,
    /// What `settings` allows the signed-in user to do to messages.
    rights: Rights,
    /// Who the signed-in user may send direct messages to.
    direct: direct::Rights,
    /// The settings for typing notifications.
    typing: typing::Policy,
}

/// Who may write in a channel, as the server sends it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Rule {
    /// The `can_send_message_group`: the id of a group, or an object with users
    /// and groups.
    setting: Option<Value>,
    /// The `stream_post_policy`, which servers before feature level 333 send
    /// instead.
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

/// The signed-in user, with what decides which channels they may write in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Own {
    id: i64,
    role: Role,
    /// All user groups. `None` if the server doesn't send their members.
    groups: Option<Vec<Group>>,
}

/// A user group.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    id: i64,
    /// The direct members. Members of its subgroups are not included.
    members: HashSet<i64>,
    /// The groups whose members also belong to this one.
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

    /// Whether the signed-in user is in the value of a permission setting: the
    /// id of a group, or an object with users and groups. `None` if that can't
    /// be decided.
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

    /// Everyone in the value of a permission setting: the id of a group, or an
    /// object with users and groups. Includes the members of subgroups. `None`
    /// if that can't be decided.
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

    /// Apply a `user_group` event to the groups.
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

/// The ids of the groups that a user is in, directly or through subgroups.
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

/// Whether the `user_ids` of a `user_group` event include this user.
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
            announcements: body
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

    /// The id of the signed-in user.
    pub(crate) fn me(&self) -> i64 {
        self.own.as_ref().map_or(0, |own| own.id)
    }

    /// Who the signed-in user may send direct messages to.
    pub(crate) fn direct(&self) -> &direct::Rights {
        &self.direct
    }

    /// The new direct message permissions if this event changed them. Call it
    /// after [`new_rights`](Self::new_rights), which applies the event to the
    /// settings.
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

    /// The settings for typing notifications.
    pub(crate) fn typing(&self) -> typing::Policy {
        self.typing
    }

    /// Apply an event, and return the settings for typing notifications if it
    /// changed them.
    pub(crate) fn new_typing(&mut self, event: &Value) -> Option<typing::Policy> {
        self.typing.follow(event).then_some(self.typing)
    }

    /// Everyone in the value of a permission setting. `None` if that can't be
    /// decided.
    pub(super) fn members(&self, setting: &Value) -> Option<HashSet<i64>> {
        self.own.as_ref()?.members(setting)
    }

    /// What the signed-in user may do to messages.
    pub(crate) fn rights(&self) -> Rights {
        self.rights
    }

    /// The new message permissions if this event changed them. Call it after
    /// [`follow`](Self::follow), which applies changes of roles and groups.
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

    /// The role of the signed-in user.
    pub(super) fn role(&self) -> Role {
        self.own.as_ref().map(|own| own.role).unwrap_or_default()
    }

    /// Whether the signed-in user is in the value of a permission setting.
    /// `None` if that can't be decided.
    pub(super) fn is_in(&self, setting: &Value) -> Option<bool> {
        self.own.as_ref()?.is_in(setting)
    }

    /// Whether the signed-in user may not write in a channel. `value` is the
    /// channel as JSON.
    pub(crate) fn is_closed(&self, value: &Value) -> bool {
        self.forbids(&Rule::from_value(value))
    }

    /// Whether a rule stops the signed-in user from writing in a channel. If
    /// that can't be decided, writing is allowed, and the server rejects the
    /// message if it must.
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

    /// Apply an event that can change where the signed-in user may write: a
    /// change of their role, a group or a channel. Returns the ids of the
    /// channels where that changed, with whether each is closed for them.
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

    /// Store who may write in each of the `subscriptions` in `body`.
    fn learn(&mut self, body: &Value) {
        let channels = body.get("subscriptions").and_then(Value::as_array);
        for channel in channels.into_iter().flatten() {
            if let Some(id) = channel.get("stream_id").and_then(Value::as_i64) {
                self.rules.insert(id, Rule::from_value(channel));
            }
        }
    }

    /// Whether a channel is for announcements: the organization's channel for
    /// them, or one where only some people may write. `value` is the channel as
    /// JSON.
    pub(crate) fn is_announcements(&self, value: &Value) -> bool {
        let id = value.get("stream_id").and_then(Value::as_i64);
        (id.is_some() && id == self.announcements) || self.is_restricted(value)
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
            // Before feature level 333, 2 means only administrators and 4 only
            // moderators and administrators.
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
        let color = Color::from_hex("#95a5fd").map(Change::Color);
        assert!(color.is_some());
        assert_eq!(change("color", json!("#95a5fd")), color);
        assert_eq!(change("color", json!("odd")), None);
        assert_eq!(change("color", Value::Null), None);
        assert_eq!(change("description", json!("odd")), None);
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
            // A role change affects channels with the older
            // `stream_post_policy`. The change of the role's system group is a
            // separate event.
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
            // Joining a group that then becomes a subgroup.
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
            // Changes to the channels.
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
        // A channel that was joined after the registration is updated too.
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
        // Older servers send `stream_post_policy`.
        let old = |policy: i64| {
            Policy::default().is_announcements(&json!({"stream_post_policy": policy}))
        };
        assert!(!old(1) && old(2) && !old(3) && old(4));
        assert!(!Policy::default().is_announcements(&json!({})));
    }
}
