//! The users of an organization.

use canard_model::user;

use serde::Deserialize;

use crate::api::file;
use crate::error;
use crate::response;
use crate::zulip;

/// Download the avatar of a user. It can be on another host, so the request has
/// no credentials.
pub async fn avatar(client: &zulip::Client, url: &str) -> error::Result<Vec<u8>> {
    file::anonymous(client, url).await
}

/// Zulip returns `user_id` rather than `id` in user responses.
#[derive(Debug, Deserialize)]
struct Raw {
    user_id: i64,
    #[serde(default)]
    email: String,
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default)]
    is_bot: bool,
    #[serde(default)]
    is_active: bool,
    /// The remaining fields. The role is in one of several of them, depending
    /// on the server's version.
    #[serde(flatten)]
    rest: serde_json::Value,
}

impl From<Raw> for user::User {
    fn from(entry: Raw) -> Self {
        Self {
            id: entry.user_id,
            email: entry.email,
            full_name: entry.full_name,
            avatar_url: entry.avatar_url,
            is_bot: entry.is_bot,
            is_active: entry.is_active,
            role: user::Role::from_value(&entry.rest),
            ..Self::default()
        }
    }
}

/// Get the authenticated user's profile.
pub async fn get_me(client: &zulip::Client) -> error::Result<user::User> {
    let user: Raw = response::read(client.get("/api/v1/users/me")).await?;
    Ok(user.into())
}

/// List all users in the organization.
pub async fn list(client: &zulip::Client) -> error::Result<Vec<user::User>> {
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        members: Vec<Raw>,
    }

    let content: Content = response::read(client.get("/api/v1/users")).await?;
    Ok(content.members.into_iter().map(user::User::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn people_keep_the_role_that_the_server_gives_them() {
        for (person, role) in [
            (json!({"user_id": 1, "role": 300}), user::Role::Moderator),
            (json!({"user_id": 1, "is_owner": true}), user::Role::Owner),
            (json!({"user_id": 1}), user::Role::Member),
        ] {
            let entry: Raw = serde_json::from_value(person).unwrap();
            assert_eq!(user::User::from(entry).role, role);
        }
    }
}
