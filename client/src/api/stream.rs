//! Channels and their topics.

use canard_model::stream;
use canard_model::topic;

use serde::Deserialize;

use crate::error;
use crate::response;
use crate::zulip;

/// The first feature level with visibility policies for topics. Older servers
/// can only mute a topic or not.
const TOPIC_POLICIES: u64 = 170;

/// Zulip's `/users/me/subscriptions` returns `stream_id` instead of `id`.
/// This handles the mapping to our model.
#[derive(Debug, Deserialize)]
struct Raw {
    stream_id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    invite_only: bool,
    #[serde(default)]
    is_muted: bool,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    topics_policy: Option<stream::topics::Policy>,
    #[serde(default)]
    desktop_notifications: Option<bool>,
    #[serde(default)]
    wildcard_mentions_notify: Option<bool>,
}

impl From<Raw> for stream::Stream {
    fn from(entry: Raw) -> Self {
        Self {
            id: entry.stream_id,
            name: entry.name,
            description: entry.description,
            invite_only: entry.invite_only,
            is_muted: entry.is_muted,
            color: entry.color.as_deref().and_then(stream::Color::from_hex),
            topics_policy: entry.topics_policy,
            folder_id: None,
            is_archived: false,
            is_pinned: false,
            is_announcements: false,
            is_closed: false,
            notifies_all: entry.desktop_notifications,
            notifies_mentions_of_all: entry.wildcard_mentions_notify,
        }
    }
}

/// List streams the authenticated user is subscribed to.
pub async fn list_subscribed(client: &zulip::Client) -> error::Result<Vec<stream::Stream>> {
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        subscriptions: Vec<Raw>,
    }

    let request = client.get("/api/v1/users/me/subscriptions");
    let content: Content = response::read(request).await?;
    let streams = content.subscriptions.into_iter();
    Ok(streams.map(stream::Stream::from).collect())
}

/// Mute or unmute a channel for the signed-in user.
pub async fn mute(client: &zulip::Client, stream_id: i64, is_muted: bool) -> error::Result<()> {
    set(client, stream_id, "is_muted", is_muted).await
}

/// Notify the signed-in user of every message in a channel, or only of
/// mentions. The API can't reset this to the user's default for all channels.
pub async fn notify_all(client: &zulip::Client, stream_id: i64, all: bool) -> error::Result<()> {
    set(client, stream_id, "desktop_notifications", all).await
}

/// Pin a channel to the top for the signed-in user, or unpin it.
pub async fn pin(client: &zulip::Client, stream_id: i64, is_pinned: bool) -> error::Result<()> {
    set(client, stream_id, "pin_to_top", is_pinned).await
}

/// Unsubscribe from a channel. The API takes its name and not its id, and the
/// name can have changed, so the current one is fetched first.
pub async fn leave(client: &zulip::Client, stream_id: i64) -> error::Result<()> {
    let joined = list_subscribed(client).await?;
    let Some(stream) = joined.iter().find(|stream| stream.id == stream_id) else {
        return Ok(());
    };
    let names = serde_json::json!([stream.name]).to_string();
    let request = client
        .delete("/api/v1/users/me/subscriptions")
        .form(&[("subscriptions", names)]);
    response::done(request).await
}

/// Whether this server lets users follow topics.
pub fn can_follow(client: &zulip::Client) -> bool {
    const FOLLOWING: u64 = 219;

    client.has(FOLLOWING)
}

async fn set(
    client: &zulip::Client,
    stream_id: i64,
    property: &str,
    value: bool,
) -> error::Result<()> {
    let change = serde_json::json!([{
        "stream_id": stream_id,
        "property": property,
        "value": value,
    }]);
    let request = client
        .post("/api/v1/users/me/subscriptions/properties")
        .form(&[("subscription_data", change.to_string())]);
    response::done(request).await
}

/// Set the visibility of a topic for the signed-in user: muted, unmuted,
/// followed or like its channel.
pub async fn set_visibility(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
    visibility: topic::Visibility,
) -> error::Result<()> {
    let stream_id = stream_id.to_string();
    let topic = client.topic(topic);
    let request = if client.has(TOPIC_POLICIES) {
        client.post("/api/v1/user_topics").form(&[
            ("stream_id", stream_id.as_str()),
            ("topic", topic),
            ("visibility_policy", &visibility.policy().to_string()),
        ])
    } else {
        let op = match visibility {
            topic::Visibility::Muted => "add",
            _ => "remove",
        };
        client
            .patch("/api/v1/users/me/subscriptions/muted_topics")
            .form(&[
                ("stream_id", stream_id.as_str()),
                ("topic", topic),
                ("op", op),
            ])
    };
    response::done(request).await
}

/// Get topics for a given stream.
pub async fn get_topics(
    client: &zulip::Client,
    stream_id: i64,
) -> error::Result<Vec<topic::Topic>> {
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        topics: Vec<topic::Topic>,
    }

    let request = client
        .get(&format!("/api/v1/users/me/{stream_id}/topics"))
        .query(&[("allow_empty_topic_name", "true")]);
    let content: Content = response::read(request).await?;
    Ok(content.topics)
}
