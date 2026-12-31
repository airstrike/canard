//! Registers an event queue and reads the initial state from the response.

use canard_model::profile::Field;

use super::{Initial, channel, direct, emoji, linkifier, setting, topic, unread};
use crate::{error, presence, response, timeout, zulip};

/// The registered queue, with the state at that time.
pub(super) struct Registration {
    pub queue_id: String,
    pub last_event_id: i64,
    pub policy: channel::Policy,
    pub initial: Initial,
}

/// Register an event queue with the Zulip server.
pub(super) async fn register(client: &zulip::Client) -> error::Result<Registration> {
    let request = client
        .post("/api/v1/register")
        .timeout(timeout::REGISTER)
        .form(&[
            (
                "event_types",
                r#"["message","update_message","update_message_flags","realm","delete_message","reaction","subscription","stream","user_topic","channel_folder","realm_user","realm_emoji","realm_linkifiers","user_group","presence","user_status","typing","user_settings","heartbeat"]"#,
            ),
            // Unread messages are only sent if both of the first two types are
            // requested.
            (
                "fetch_event_types",
                r#"["message","update_message_flags","subscription","user_topic","realm_user","realm","realm_emoji","realm_linkifiers","realm_user_groups","channel_folders","presence","user_status","recent_private_conversations","user_settings","custom_profile_fields"]"#,
            ),
            ("apply_markdown", "false"),
            ("client_gravatar", "true"),
            ("slim_presence", "true"),
            // The server rejects the request if `notification_settings_null` is
            // missing.
            (
                "client_capabilities",
                r#"{"notification_settings_null":true,"bulk_message_deletion":true,"archived_channels":true,"empty_topic_name":true,"stream_typing_notifications":true,"user_settings_object":true,"linkifier_url_template":true}"#,
            ),
        ])
        ;
    let body: serde_json::Value = response::read(request).await?;

    let queue_id = body
        .get("queue_id")
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or(error::Error::Missing("queue_id"))?;

    let last_event_id = body
        .get("last_event_id")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);

    let feature_level = body.get("zulip_feature_level").and_then(|v| v.as_u64());
    client.set_feature_level(feature_level.unwrap_or_default());

    let policy = channel::Policy::from_register(&body);
    let rights = policy.rights();
    let direct = policy.direct().clone();
    let typing = policy.typing();
    let subscriptions = parse_subscriptions(&body, &policy);
    let realm_users = parse_realm_users(&body, "realm_users");
    let mut others = parse_realm_users(&body, "realm_non_active_users");
    for person in &mut others {
        person.is_active = false;
    }
    others.extend(parse_realm_users(&body, "cross_realm_bots"));

    let fields = body.get("custom_profile_fields");
    let fields = fields.and_then(serde_json::Value::as_array).into_iter();
    let fields = fields.flatten().filter_map(Field::from_value).collect();

    let realm_name = body
        .get("realm_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let realm_icon_url = body
        .get("realm_icon_url")
        .and_then(|v| v.as_str())
        .map(String::from);

    // `realm_topics_policy` is a snake_case string on Zulip FL 392+. Older
    // servers omit it; unknown future variants shouldn't break the parse.
    // Both failure modes map to `None`.
    let realm_topics_policy = body
        .get("realm_topics_policy")
        .and_then(|v| v.as_str())
        .and_then(|s| serde_json::from_value(serde_json::Value::String(s.to_string())).ok());

    let self_user_id = body.get("user_id").and_then(|v| v.as_i64()).unwrap_or(0);

    let presences =
        presence::Info::parse_initial(body.get("presences").unwrap_or(&serde_json::Value::Null));

    Ok(Registration {
        queue_id,
        last_event_id,
        policy,
        initial: Initial {
            subscriptions,
            realm_users,
            others,
            fields,
            realm_name,
            realm_icon_url,
            realm_topics_policy,
            folders: parse_folders(&body),
            groups: parse_groups(&body),
            statuses: parse_statuses(&body),
            self_user_id,
            topics: topic::Preference::from_register(&body),
            rights,
            custom_emoji: emoji::from_value(&body).unwrap_or_default(),
            linkifiers: linkifier::from_value(&body).unwrap_or_default(),
            emoji_names_url: body
                .get("server_emoji_data_url")
                .and_then(|v| v.as_str())
                .map(String::from),
            presences,
            unread: unread::from_register(&body, self_user_id),
            is_unread_cut: unread::is_cut(&body),
            recent: direct::recent(&body, self_user_id),
            direct,
            typing,
            settings: setting::Settings::from_register(&body),
        },
    })
}

/// Parse the `subscriptions` of the `/api/v1/register` response body or of a
/// `subscription` event.
pub(super) fn parse_subscriptions(
    body: &serde_json::Value,
    policy: &channel::Policy,
) -> Vec<canard_model::stream::Stream> {
    body.get("subscriptions")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|value| {
                    let mut stream = canard_model::stream::Stream::from_value(value)?;
                    stream.is_announcements = policy.is_announcements(value);
                    stream.is_closed = policy.is_closed(value);
                    Some(stream)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse the channel folders from the `/api/v1/register` response body.
fn parse_folders(body: &serde_json::Value) -> Vec<canard_model::folder::Folder> {
    body.get("channel_folders")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(canard_model::folder::Folder::from_value)
                .collect()
        })
        .unwrap_or_default()
}

/// Parse the status of each user from the `/api/v1/register` response body.
fn parse_statuses(
    body: &serde_json::Value,
) -> std::collections::HashMap<i64, canard_model::status::Status> {
    let statuses = body.get("user_status").and_then(|v| v.as_object());
    let statuses = statuses.into_iter().flatten();
    let statuses = statuses.filter_map(|(id, value)| {
        let mut status = canard_model::status::Status::default();
        status.update(canard_model::status::Change::from_value(value));
        Some((id.parse().ok()?, status))
    });
    statuses.filter(|(_, status)| !status.is_empty()).collect()
}

/// Parse the user groups from the `/api/v1/register` response body. Deactivated
/// ones are left out.
fn parse_groups(body: &serde_json::Value) -> Vec<canard_model::group::Group> {
    let groups = body.get("realm_user_groups").and_then(|v| v.as_array());
    let groups = groups.into_iter().flatten();
    groups
        .filter_map(canard_model::group::Group::from_value)
        .filter(|group| !group.is_deactivated)
        .collect()
}

/// Parse the users in the field `list` of the `/api/v1/register` response body.
fn parse_realm_users(body: &serde_json::Value, list: &str) -> Vec<canard_model::user::User> {
    body.get(list)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(canard_model::user::User::from_value)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_subscriptions_from_register() {
        let body = serde_json::json!({
            "result": "success",
            "subscriptions": [
                {
                    "stream_id": 1,
                    "name": "general",
                    "description": "General discussion",
                    "invite_only": false,
                    "is_muted": false,
                    "color": "#c2c2c2"
                }
            ]
        });
        let subs = parse_subscriptions(&body, &channel::Policy::default());
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].id, 1);
        assert_eq!(subs[0].name, "general");
    }

    #[test]
    fn parse_realm_users_from_register() {
        let body = serde_json::json!({
            "result": "success",
            "realm_users": [
                {
                    "user_id": 42,
                    "email": "user@example.com",
                    "full_name": "Test User",
                    "avatar_url": "https://example.com/avatar.png",
                    "is_bot": false,
                    "is_active": true,
                    "role": 100
                }
            ]
        });
        let users = parse_realm_users(&body, "realm_users");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].id, 42);
        assert_eq!(users[0].full_name, "Test User");
        assert_eq!(users[0].role, canard_model::user::Role::Owner);
    }

    #[test]
    fn parse_subscriptions_missing_field() {
        let body = serde_json::json!({"result": "success"});
        let subs = parse_subscriptions(&body, &channel::Policy::default());
        assert!(subs.is_empty());
    }

    #[test]
    fn parse_realm_users_missing_field() {
        let body = serde_json::json!({"result": "success"});
        let users = parse_realm_users(&body, "realm_users");
        assert!(users.is_empty());
    }
}
