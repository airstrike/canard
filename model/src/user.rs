//! Users and their roles.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::profile;

/// A Zulip user.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct User {
    /// Zulip user ID.
    pub id: i64,
    /// User's email address.
    #[serde(default)]
    pub email: String,
    /// User's full display name.
    #[serde(default)]
    pub full_name: String,
    /// URL to the user's avatar.
    #[serde(default)]
    pub avatar_url: Option<String>,
    /// Whether this user is a bot.
    #[serde(default)]
    pub is_bot: bool,
    /// Whether this user account is active.
    #[serde(default)]
    pub is_active: bool,
    /// The role in the organization, which decides their permissions.
    #[serde(default)]
    pub role: Role,
    /// The real email address, if the signed-in user may see it.
    #[serde(default)]
    pub delivery_email: Option<String>,
    /// When they joined the organization, as an RFC 3339 time.
    #[serde(default)]
    pub date_joined: Option<String>,
    /// The time zone, as a name of the tz database such as `Europe/Paris`.
    #[serde(default)]
    pub timezone: Option<String>,
    /// The values of the custom profile fields, by the id of the field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profile: BTreeMap<i64, String>,
}

impl User {
    /// Parse a `User` from a raw Zulip JSON object.
    ///
    /// Zulip uses `user_id` (not `id`) in register/realm_user payloads.
    /// Required field: `user_id`. Missing optional fields fall back to
    /// their documented defaults (note `is_active` defaults to `true`);
    /// returns `None` if a required field is missing or malformed.
    pub fn from_value(v: &serde_json::Value) -> Option<Self> {
        let text = |name: &str| {
            let text = v.get(name).and_then(|v| v.as_str());
            text.filter(|text| !text.is_empty()).map(str::to_owned)
        };
        Some(Self {
            id: v.get("user_id").and_then(|v| v.as_i64())?,
            email: v
                .get("email")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            full_name: v
                .get("full_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            avatar_url: v
                .get("avatar_url")
                .and_then(|v| v.as_str())
                .map(String::from),
            is_bot: v.get("is_bot").and_then(|v| v.as_bool()).unwrap_or(false),
            is_active: v.get("is_active").and_then(|v| v.as_bool()).unwrap_or(true),
            role: Role::from_value(v),
            // Older servers don't send `delivery_email`, and there `email` is
            // the real address.
            delivery_email: match v.get("delivery_email") {
                Some(_) => text("delivery_email"),
                None => text("email"),
            },
            date_joined: text("date_joined"),
            timezone: text("timezone"),
            profile: profile::values(v),
        })
    }
}

/// The role of a user in the organization.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Role {
    Owner,
    Administrator,
    Moderator,
    #[default]
    Member,
    Guest,
}

impl Role {
    /// Read the role of a raw Zulip user object.
    ///
    /// If `role` is missing or not known here, the flags for owners,
    /// administrators and guests are used. Everyone else is a member.
    pub fn from_value(user: &serde_json::Value) -> Self {
        let is = |flag: &str| user.get(flag).and_then(|v| v.as_bool()).unwrap_or(false);
        match user.get("role").and_then(|v| v.as_i64()) {
            Some(100) => Self::Owner,
            Some(200) => Self::Administrator,
            Some(300) => Self::Moderator,
            Some(400) => Self::Member,
            Some(600) => Self::Guest,
            _ if is("is_owner") => Self::Owner,
            _ if is("is_admin") => Self::Administrator,
            _ if is("is_guest") => Self::Guest,
            _ => Self::Member,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_read_from_its_number() {
        for (number, role) in [
            (100, Role::Owner),
            (200, Role::Administrator),
            (300, Role::Moderator),
            (400, Role::Member),
            (600, Role::Guest),
        ] {
            assert_eq!(Role::from_value(&serde_json::json!({"role": number})), role);
        }
    }

    #[test]
    fn without_a_known_role_the_flags_decide() {
        for (user, role) in [
            (
                serde_json::json!({"is_owner": true, "is_admin": true}),
                Role::Owner,
            ),
            (serde_json::json!({"is_admin": true}), Role::Administrator),
            (
                serde_json::json!({"role": 250, "is_admin": true}),
                Role::Administrator,
            ),
            (serde_json::json!({"is_guest": true}), Role::Guest),
            (serde_json::json!({"role": 450}), Role::Member),
            (serde_json::json!({}), Role::Member),
        ] {
            assert_eq!(Role::from_value(&user), role, "{user}");
        }
    }

    #[test]
    fn round_trip_serialization() {
        let user = User {
            id: 42,
            email: "alice@example.com".into(),
            full_name: "Alice Smith".into(),
            avatar_url: Some("https://example.com/avatar.png".into()),
            is_bot: false,
            is_active: true,
            role: Role::Moderator,
            ..User::default()
        };
        let json = serde_json::to_string(&user).unwrap();
        let deserialized: User = serde_json::from_str(&json).unwrap();
        assert_eq!(user.id, deserialized.id);
        assert_eq!(user.email, deserialized.email);
        assert_eq!(user.full_name, deserialized.full_name);
        assert_eq!(user.avatar_url, deserialized.avatar_url);
        assert_eq!(user.is_bot, deserialized.is_bot);
        assert_eq!(user.is_active, deserialized.is_active);
        assert_eq!(user.role, deserialized.role);
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"id": 1}"#;
        let user: User = serde_json::from_str(json).unwrap();
        assert_eq!(user.id, 1);
        assert_eq!(user.email, "");
        assert_eq!(user.full_name, "");
        assert_eq!(user.avatar_url, None);
        assert!(!user.is_bot);
        assert!(!user.is_active);
        assert_eq!(user.role, Role::Member);
    }

    #[test]
    fn from_value_happy_path() {
        let v = serde_json::json!({
            "user_id": 42,
            "email": "alice@example.com",
            "full_name": "Alice",
            "avatar_url": "https://example.com/a.png",
            "is_bot": false,
            "is_active": true,
            "role": 200
        });
        let user = User::from_value(&v).unwrap();
        assert_eq!(user.id, 42);
        assert_eq!(user.email, "alice@example.com");
        assert_eq!(user.full_name, "Alice");
        assert_eq!(
            user.avatar_url.as_deref(),
            Some("https://example.com/a.png")
        );
        assert!(!user.is_bot);
        assert!(user.is_active);
        assert_eq!(user.role, Role::Administrator);
    }

    #[test]
    fn from_value_missing_required_returns_none() {
        let v = serde_json::json!({"email": "x@y.z"});
        assert!(User::from_value(&v).is_none());
    }

    #[test]
    fn from_value_missing_optionals_uses_defaults() {
        let v = serde_json::json!({"user_id": 1});
        let user = User::from_value(&v).unwrap();
        assert_eq!(user.id, 1);
        assert_eq!(user.email, "");
        assert_eq!(user.full_name, "");
        assert_eq!(user.avatar_url, None);
        assert!(!user.is_bot);
        // is_active defaults to true when the field is absent
        assert!(user.is_active);
    }
}
