//! The `read` and `starred` flags that the signed-in user has on messages.

use canard_model::people::People;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::message;
use crate::error;
use crate::response;
use crate::zulip;

/// The first feature level that can change flags for all messages of a narrow.
const NARROWS: u64 = 155;

/// The most messages that one request changes.
const BATCH: u32 = 5000;

/// Whether this server can mark a message and all that follow it as unread.
pub fn can_unread(client: &zulip::Client) -> bool {
    client.has(NARROWS)
}

/// Star a message, or remove the star.
pub async fn star(client: &zulip::Client, id: i64, is_starred: bool) -> error::Result<()> {
    let op = if is_starred { "add" } else { "remove" };
    let form = [
        ("messages", format!("[{id}]")),
        ("op", op.to_owned()),
        ("flag", "starred".to_owned()),
    ];
    response::done(client.post("/api/v1/messages/flags").form(&form)).await
}

/// Mark messages as read by their ids. They can be in different conversations.
pub async fn read_messages(client: &zulip::Client, ids: &[i64]) -> error::Result<()> {
    let form = [
        ("messages", json!(ids).to_string()),
        ("op", "add".to_owned()),
        ("flag", "read".to_owned()),
    ];
    response::done(client.post("/api/v1/messages/flags").form(&form)).await
}

/// Mark a topic, a channel or all messages as read.
pub async fn read(
    client: &zulip::Client,
    stream_id: Option<i64>,
    topic: Option<&str>,
) -> error::Result<()> {
    if client.has(NARROWS) {
        return change(client, &narrow(client, stream_id, topic, true), None, "add").await;
    }
    let mut form: Vec<(&str, String)> = Vec::new();
    form.extend(stream_id.map(|id| ("stream_id", id.to_string())));
    form.extend(topic.map(|topic| ("topic_name", client.topic(topic).to_owned())));
    let path = match (stream_id, topic) {
        (Some(_), Some(_)) => "/api/v1/mark_topic_as_read",
        (Some(_), None) => "/api/v1/mark_stream_as_read",
        (None, _) => "/api/v1/mark_all_as_read",
    };
    response::done(client.post(path).form(&form)).await
}

/// Mark all channels as read, leaving direct conversations alone.
pub async fn read_channels(client: &zulip::Client) -> error::Result<()> {
    let narrow = json!([message::channels_filter(client), {"operator": "is", "operand": "unread"}]);
    if client.has(NARROWS) {
        return change(client, &narrow, None, "add").await;
    }

    // Older servers return whole messages, so request smaller pages. Walk
    // backwards to keep new arrivals out of this operation.
    const PAGE: u32 = 200;
    let narrow = narrow.to_string();
    let mut range = message::Range::newest(&narrow, PAGE);
    loop {
        let page = message::get(client, range).await?;
        let Some(first) = page.messages.first() else {
            return Ok(());
        };
        if let message::Anchor::Message(before) = range.anchor
            && first.id >= before
        {
            return Err(error::Error::Missing("older messages"));
        }
        // Never send the id of a DM, even if the server ignored the filter.
        let ids: Vec<_> = page
            .messages
            .iter()
            .filter(|message| message.stream_id.is_some())
            .map(|message| message.id)
            .collect();
        if !ids.is_empty() {
            read_messages(client, &ids).await?;
        }
        if page.has_oldest {
            return Ok(());
        }
        range.anchor = message::Anchor::Message(first.id);
    }
}

/// Mark a direct conversation as read.
pub async fn read_direct(client: &zulip::Client, people: &People) -> error::Result<()> {
    let narrow =
        json!([message::direct_filter(client, people), {"operator": "is", "operand": "unread"}]);
    if client.has(NARROWS) {
        return change(client, &narrow, None, "add").await;
    }
    // Older servers need the id of each message.
    let narrow = narrow.to_string();
    let range = message::Range::newest(&narrow, BATCH);
    let unread = message::get(client, range).await?.messages;
    let ids: Vec<i64> = unread.iter().map(|message| message.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    read_messages(client, &ids).await
}

/// Mark a message in a direct conversation as unread, with all messages after
/// it.
pub async fn unread_direct_from(
    client: &zulip::Client,
    people: &People,
    id: i64,
) -> error::Result<()> {
    let narrow = json!([message::direct_filter(client, people)]);
    change(client, &narrow, Some(id), "remove").await
}

/// Mark a message in a topic as unread, with all messages after it.
pub async fn unread_from(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
    id: i64,
) -> error::Result<()> {
    let narrow = narrow(client, Some(stream_id), Some(topic), false);
    change(client, &narrow, Some(id), "remove").await
}

fn narrow(
    client: &zulip::Client,
    stream_id: Option<i64>,
    topic: Option<&str>,
    is_unread: bool,
) -> Value {
    let mut parts = Vec::new();
    parts.extend(stream_id.map(|id| json!({"operator": "stream", "operand": id})));
    parts.extend(topic.map(|it| json!({"operator": "topic", "operand": client.topic(it)})));
    parts.extend(is_unread.then(|| json!({"operator": "is", "operand": "unread"})));
    Value::Array(parts)
}

/// How far the server got with one request, which changes at most [`BATCH`]
/// messages.
#[derive(Debug, Deserialize)]
struct Progress {
    #[serde(default)]
    found_newest: Option<bool>,
    #[serde(default)]
    last_processed_id: Option<i64>,
}

/// Add or remove (`op`) the `read` flag on the messages of a narrow, starting
/// at the message with the id `first`, or at the oldest one. Repeats the
/// request as long as there are newer messages.
async fn change(
    client: &zulip::Client,
    narrow: &Value,
    first: Option<i64>,
    op: &str,
) -> error::Result<()> {
    let mut anchor = first.map_or_else(|| "oldest".to_owned(), |id| id.to_string());
    let mut includes_anchor = true;
    loop {
        let form = [
            ("anchor", anchor.clone()),
            ("include_anchor", includes_anchor.to_string()),
            ("num_before", "0".to_owned()),
            ("num_after", BATCH.to_string()),
            ("narrow", narrow.to_string()),
            ("op", op.to_owned()),
            ("flag", "read".to_owned()),
        ];
        let request = client.post("/api/v1/messages/flags/narrow").form(&form);
        let progress: Progress = response::read(request).await?;
        let is_done = progress.found_newest != Some(false);
        match progress.last_processed_id {
            Some(last) if !is_done => anchor = last.to_string(),
            _ => return Ok(()),
        }
        includes_anchor = false;
    }
}
