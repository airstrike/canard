//! Channels and topics.

use axum::extract::{Path, State};
use serde_json::{Value, json};

use super::caller::Caller;
use crate::Error;
use crate::fields::Fields;
use crate::organization::Setting;
use crate::reply::Reply;
use crate::server::Shared;

/// The caller's subscriptions.
pub async fn subscriptions(State(shared): State<Shared>, caller: Caller) -> Reply {
    json!({"subscriptions": visible(&shared, caller)}).into()
}

/// Every channel the caller can see. They are subscribed to all of them.
pub async fn list(State(shared): State<Shared>, caller: Caller) -> Reply {
    json!({"streams": visible(&shared, caller)}).into()
}

/// The topics of a channel, latest first.
pub async fn topics(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    let empty = fields.flag("allow_empty_topic_name").unwrap_or(false);
    shared.read(|organization| {
        let channel = organization.open_channel(&json!(id), me)?;
        Ok(json!({"topics": organization.topics(channel.id, empty)}).into())
    })
}

/// Mute or pin channels, or change their notification settings. Like the real
/// server, it rejects null as a value, although it sends null itself.
pub async fn set_properties(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let changes = fields
        .json("subscription_data")
        .ok_or(Error::Missing("subscription_data"))?;
    shared.change(|organization| {
        for change in changes.as_array().into_iter().flatten() {
            let (Some(id), Some(property), Some(value)) = (
                change["stream_id"].as_i64(),
                change["property"].as_str(),
                change["value"].as_bool(),
            ) else {
                return Err(Error::bad("Invalid subscription_data"));
            };
            organization.set_subscription(
                me,
                Setting {
                    channel: id,
                    property,
                    value,
                },
            )?;
        }
        Ok(Reply::done())
    })
}

/// Rename a channel. Here everyone may do that.
pub async fn rename(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    let name = fields.required("new_name")?;
    shared.change(|organization| organization.rename_channel(me, id, name))?;
    Ok(Reply::done())
}

/// Unsubscribe the caller from channels, by their names.
pub async fn leave(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let names = fields
        .names("subscriptions")
        .ok_or(Error::Missing("subscriptions"))?;
    let removed = shared.change(|organization| organization.leave(me, &names))?;
    Ok(json!({"removed": removed, "not_removed": []}).into())
}

/// Set the visibility policy of a topic: muted, unmuted or followed.
pub async fn set_topic(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let channel = fields
        .number("stream_id")
        .ok_or(Error::Missing("stream_id"))?;
    let topic = fields.required("topic")?;
    let policy = fields
        .number("visibility_policy")
        .ok_or(Error::Missing("visibility_policy"))?;
    shared.change(|organization| {
        organization.set_topic(me, channel, &topic, policy)?;
        Ok(Reply::done())
    })
}

/// Mute or unmute a topic, with the request that clients used before topics had
/// visibility policies.
pub async fn mute_topic(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let channel = fields
        .number("stream_id")
        .ok_or(Error::Missing("stream_id"))?;
    let topic = fields.required("topic")?;
    let policy = i64::from(fields.required("op")? == "add");
    shared.change(|organization| {
        organization.set_topic(me, channel, &topic, policy)?;
        Ok(Reply::done())
    })
}

fn visible(shared: &Shared, Caller(me): Caller) -> Vec<Value> {
    shared.read(|organization| {
        organization
            .channels
            .iter()
            .filter(|channel| channel.is_open_to(me))
            .map(|channel| channel.to_value())
            .collect()
    })
}
