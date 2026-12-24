//! Changes to the users of the organization.

use canard_model::user::{Role, User};
use serde_json::Value;

/// A change to a user, from a `realm_user` event.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Change {
    /// They joined the organization.
    Added(User),
    /// Their role changed.
    Role { user_id: i64, role: Role },
    /// Their account was deactivated or reactivated.
    Active { user_id: i64, is_active: bool },
}

impl Change {
    /// Read a `realm_user` event. `None` for a change that Canard doesn't use.
    pub(crate) fn from_event(event: &Value) -> Option<Self> {
        let person = event.get("person")?;
        match event.get("op")?.as_str()? {
            "add" => User::from_value(person).map(Self::Added),
            "update" if person.get("role").is_some() => Some(Self::Role {
                user_id: person.get("user_id")?.as_i64()?,
                role: Role::from_value(person),
            }),
            "update" => Some(Self::Active {
                user_id: person.get("user_id")?.as_i64()?,
                is_active: person.get("is_active")?.as_bool()?,
            }),
            // Servers before feature level 222 send this when an account is
            // deactivated.
            "remove" => Some(Self::Active {
                user_id: person.get("user_id")?.as_i64()?,
                is_active: false,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_new_role_names_the_person_who_has_it() {
        let event = json!({"op": "update", "person": {"user_id": 9, "role": 300}});
        let Some(Change::Role { user_id, role }) = Change::from_event(&event) else {
            panic!("expected a role");
        };
        assert_eq!((user_id, role), (9, Role::Moderator));
    }

    #[test]
    fn someone_new_comes_with_their_details() {
        let event = json!({"op": "add", "person": {"user_id": 9, "full_name": "Ines"}});
        let Some(Change::Added(user)) = Change::from_event(&event) else {
            panic!("expected a person");
        };
        assert_eq!((user.id, user.full_name.as_str()), (9, "Ines"));
    }

    #[test]
    fn an_account_is_deactivated_and_brought_back() {
        let update = |is_active: bool| {
            json!({"op": "update",
            "person": {"user_id": 9, "is_active": is_active}})
        };
        let remove = json!({"op": "remove", "person": {"user_id": 9, "full_name": "Ines"}});
        for (event, expected) in [
            (update(false), false),
            (update(true), true),
            (remove, false),
        ] {
            let Some(Change::Active { user_id, is_active }) = Change::from_event(&event) else {
                panic!("expected a change of the account");
            };
            assert_eq!((user_id, is_active), (9, expected));
        }
    }

    #[test]
    fn other_changes_to_a_person_are_not_about_their_role() {
        let event = json!({"op": "update", "person": {"user_id": 9, "full_name": "Ines"}});
        assert!(Change::from_event(&event).is_none());
    }
}
