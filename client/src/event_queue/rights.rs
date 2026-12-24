//! The permissions of the signed-in user for messages and topics.

use std::collections::HashSet;
use std::sync::Arc;

use canard_model::user::Role;
use serde_json::Value;

use super::channel::Policy;
use super::direct;

/// Whether an action on a message is allowed, which can depend on the message's
/// age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Right {
    #[default]
    Denied,
    /// Allowed for this many seconds after the message was sent.
    Within(i64),
    Granted,
}

impl Right {
    /// Whether the action is allowed on a message of this age, in seconds.
    pub fn covers(self, age: i64) -> bool {
        match self {
            Self::Denied => false,
            Self::Within(limit) => age <= limit,
            Self::Granted => true,
        }
    }

    /// A permission that `is_granted` or not. `limit` is the time limit in
    /// seconds, where null or zero means that there is none.
    fn new(is_granted: bool, limit: Option<&Value>) -> Self {
        match limit.and_then(Value::as_i64) {
            _ if !is_granted => Self::Denied,
            Some(limit) if limit > 0 => Self::Within(limit),
            _ => Self::Granted,
        }
    }
}

/// What the signed-in user may do, according to the settings of the server. The
/// server can still reject a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Rights {
    /// Edit the content of their own messages.
    pub edit: Right,
    /// Delete their own messages.
    pub delete: Right,
    /// Delete anyone's messages.
    pub delete_any: bool,
    /// Rename topics.
    pub rename: Right,
    /// Mark topics as resolved or unresolved.
    pub resolve: Right,
}

/// The setting for who may start direct conversations.
const INITIATORS: &str = "direct_message_initiator_group";
/// The setting for the group of which at least one member has to be in each
/// direct conversation.
const PERMITTED: &str = "direct_message_permission_group";
/// The setting that can disable direct messages, before feature level 270.
const DIRECT_POLICY: &str = "private_message_policy";

/// The organization settings that decide the permissions, by their names in
/// events. In the register response they start with `realm_`.
const SETTINGS: [&str; 14] = [
    "allow_message_editing",
    "message_content_edit_limit_seconds",
    "message_content_delete_limit_seconds",
    "can_delete_own_message_group",
    "delete_own_message_policy",
    "can_delete_any_message_group",
    "can_move_messages_between_topics_group",
    "edit_topic_policy",
    "move_messages_within_stream_limit_seconds",
    "can_resolve_topics_group",
    "allow_message_deleting",
    INITIATORS,
    PERMITTED,
    DIRECT_POLICY,
];

/// The values of [`SETTINGS`] as the server sent them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Settings(serde_json::Map<String, Value>);

impl Settings {
    /// Read the settings from the `/api/v1/register` response body.
    pub(super) fn from_register(body: &Value) -> Self {
        let known = SETTINGS.into_iter().filter_map(|name| {
            let value = body.get(format!("realm_{name}"))?;
            Some((name.to_owned(), value.clone()))
        });
        Self(known.collect())
    }

    /// Apply a `realm` event.
    pub(super) fn follow(&mut self, event: &Value) {
        let mut set = |name: &str, value: &Value| {
            if SETTINGS.contains(&name) {
                self.0.insert(name.to_owned(), value.clone());
            }
        };
        if let Some(changes) = event.get("data").and_then(Value::as_object) {
            for (name, value) in changes {
                set(name, value);
            }
        } else if let Some(name) = event.get("property").and_then(Value::as_str)
            && let Some(value) = event.get("value")
        {
            set(name, value);
        }
    }

    /// Who the signed-in user may send direct messages to.
    pub(super) fn direct(&self, policy: &Policy) -> direct::Rights {
        let get = |name: &str| self.0.get(name);
        let is_open = |group: &&Value| policy.is_in(group) == Some(true);
        let with = match get(PERMITTED) {
            // The signed-in user is in all of their conversations. If they are
            // in the group too, the rule is always met.
            Some(group) if is_open(&group) => None,
            Some(group) => policy.members(group),
            None => (get(DIRECT_POLICY).and_then(Value::as_i64) == Some(2)).then(HashSet::new),
        };
        let starts = get(INITIATORS).and_then(|group| policy.is_in(group));
        direct::Rights {
            starts: starts.unwrap_or(true),
            with: with.map(Arc::new),
        }
    }

    /// What the settings allow the signed-in user to do to messages.
    pub(super) fn rights(&self, policy: &Policy) -> Rights {
        let get = |name: &str| self.0.get(name);
        let role = policy.role();
        let leads = matches!(role, Role::Owner | Role::Administrator | Role::Moderator);
        let runs = matches!(role, Role::Owner | Role::Administrator);
        // Use the group setting if there is one, or else the numeric policy
        // that older servers send.
        let is_in = |group: &str, number: &str, otherwise: bool| match (get(group), get(number)) {
            (Some(group), _) => policy.is_in(group).unwrap_or(otherwise),
            (None, Some(number)) => match number.as_i64() {
                Some(1 | 3) => role != Role::Guest,
                Some(2) => runs,
                Some(4) => leads,
                Some(5) => true,
                _ => false,
            },
            (None, None) => otherwise,
        };
        let deletes = get("allow_message_deleting").and_then(Value::as_bool);
        let renames = is_in(
            "can_move_messages_between_topics_group",
            "edit_topic_policy",
            leads,
        );
        // Owners, administrators and moderators have no time limit.
        let limit = get("move_messages_within_stream_limit_seconds").filter(|_| !leads);
        let resolves = match get("can_resolve_topics_group") {
            Some(group) => policy.is_in(group).unwrap_or(renames),
            None => renames,
        };
        Rights {
            edit: Right::new(
                get("allow_message_editing").and_then(Value::as_bool) != Some(false),
                get("message_content_edit_limit_seconds"),
            ),
            delete: Right::new(
                is_in(
                    "can_delete_own_message_group",
                    "delete_own_message_policy",
                    deletes.unwrap_or(false) || runs,
                ),
                get("message_content_delete_limit_seconds").filter(|_| !runs),
            ),
            delete_any: is_in("can_delete_any_message_group", "", runs),
            rename: Right::new(renames, limit),
            resolve: Right::new(resolves, limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A register response for the user 7 with this role. Group 1 contains
    /// everyone, and group 2 the administrators.
    fn body(role: i64, settings: &Value) -> Value {
        let leads = if role <= 200 { json!([7]) } else { json!([]) };
        let mut body = json!({
            "user_id": 7,
            "realm_users": [{"user_id": 7, "role": role}],
            "realm_user_groups": [
                {"id": 1, "name": "role:everyone", "members": [7], "direct_subgroup_ids": []},
                {"id": 2, "name": "role:administrators", "members": leads,
                 "direct_subgroup_ids": []},
            ],
        });
        for (name, value) in settings.as_object().unwrap() {
            body[format!("realm_{name}")] = value.clone();
        }
        body
    }

    fn rights(role: i64, settings: &Value) -> Rights {
        Policy::from_register(&body(role, settings)).rights()
    }

    #[test]
    fn rights_follow_groups_and_time_limits() {
        let settings = json!({
            "allow_message_editing": true,
            "message_content_edit_limit_seconds": 600,
            "message_content_delete_limit_seconds": null,
            "can_delete_own_message_group": 1,
            "can_delete_any_message_group": 2,
            "can_move_messages_between_topics_group": 1,
            "move_messages_within_stream_limit_seconds": 3600,
            "can_resolve_topics_group": {"direct_members": [7], "direct_subgroups": []},
        });
        let member = rights(400, &settings);
        assert!(member.edit.covers(600) && !member.edit.covers(601));
        assert_eq!(member.delete, Right::Granted);
        assert!(!member.delete_any);
        assert_eq!(member.rename, Right::Within(3600));
        assert_eq!(member.resolve, Right::Within(3600));
        let owner = rights(100, &settings);
        assert!(owner.delete_any);
        assert_eq!(owner.rename, Right::Granted);
    }

    #[test]
    fn the_rights_of_older_servers_are_read_from_numbers() {
        let settings = json!({
            "allow_message_editing": false,
            "delete_own_message_policy": 4,
            "edit_topic_policy": 5,
            "message_content_delete_limit_seconds": 0,
        });
        let member = rights(400, &settings);
        assert_eq!(member.edit, Right::Denied);
        assert_eq!(member.delete, Right::Denied);
        assert_eq!(member.rename, Right::Granted);
        assert_eq!(rights(300, &settings).delete, Right::Granted);
        assert!(!rights(300, &settings).delete_any);
        assert!(rights(200, &settings).delete_any);
    }

    #[test]
    fn direct_messages_need_someone_who_is_permitted() {
        let direct = |role, settings: &Value| {
            Policy::from_register(&body(role, settings))
                .direct()
                .clone()
        };
        let settings = json!({
            "direct_message_initiator_group": 2,
            "direct_message_permission_group": {"direct_members": [9], "direct_subgroups": [2]},
        });
        let member = direct(400, &settings);
        assert!(!member.starts);
        assert_eq!(member.with, Some(Arc::new([9].into())));
        assert_eq!(direct(200, &settings), direct::Rights::default());
        assert_eq!(direct(400, &json!({})), direct::Rights::default());
        let none = direct(200, &json!({"private_message_policy": 2}));
        assert_eq!(none.with, Some(Arc::new([].into())));
    }

    #[test]
    fn who_can_be_written_to_follows_groups_and_settings() {
        let settings = json!({"direct_message_permission_group": 2});
        let mut policy = Policy::from_register(&body(400, &settings));
        assert_eq!(policy.direct().with, Some(Arc::new([].into())));
        let group = json!({"type": "user_group", "op": "add_members", "group_id": 2,
            "user_ids": [9]});
        let _ = policy.follow(&group);
        let new = policy.new_direct(&group).unwrap();
        assert_eq!(new.with, Some(Arc::new([9].into())));
        let realm = json!({"type": "realm", "op": "update_dict", "property": "default",
            "data": {"direct_message_permission_group": 1}});
        let _ = policy.new_rights(&realm);
        assert_eq!(policy.new_direct(&realm).unwrap().with, None);
        assert_eq!(policy.new_direct(&realm), None);
    }

    #[test]
    fn rights_change_with_settings_and_roles() {
        let settings = json!({"can_delete_any_message_group": 2, "allow_message_editing": true});
        let mut policy = Policy::from_register(&body(400, &settings));
        let role = json!({"type": "realm_user", "op": "update",
            "person": {"user_id": 7, "role": 200}});
        let _ = policy.follow(&role);
        // A new role alone doesn't add the user to the role's group. That is a
        // separate event.
        assert_eq!(
            policy.new_rights(&role).map(|it| it.delete_any),
            Some(false)
        );
        let group = json!({"type": "user_group", "op": "add_members", "group_id": 2,
            "user_ids": [7]});
        let _ = policy.follow(&group);
        assert!(policy.new_rights(&group).unwrap().delete_any);
        let realm = json!({"type": "realm", "op": "update_dict", "property": "default",
            "data": {"allow_message_editing": false}});
        assert_eq!(policy.new_rights(&realm).unwrap().edit, Right::Denied);
        assert_eq!(policy.new_rights(&realm), None);
    }
}
