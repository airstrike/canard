//! Reading, writing and changing messages.

mod sent;

pub use sent::{Sent, is_unnamed};

use canard_model::message;
use canard_model::people::People;

use serde::Deserialize;

use crate::zulip;
use crate::{error, preview, response};

/// A page of messages from a narrow, oldest first.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Page {
    #[serde(default)]
    pub messages: Vec<message::Message>,
    /// Whether the narrow has no messages before this page.
    #[serde(default, rename = "found_oldest")]
    pub has_oldest: bool,
    /// Whether the narrow has no messages after this page.
    #[serde(default, rename = "found_newest")]
    pub has_newest: bool,
}

/// Which messages of a narrow to fetch.
#[derive(Debug, Clone, Copy)]
pub struct Range<'a> {
    /// A JSON-encoded array of narrow operators, such as
    /// `[{"operator": "stream", "operand": 123}]`.
    pub narrow: &'a str,
    pub anchor: Anchor,
    /// How many messages to fetch before the anchor.
    pub before: u32,
    /// How many messages to fetch after the anchor.
    pub after: u32,
}

impl<'a> Range<'a> {
    /// The newest messages of a narrow, up to `count`.
    pub fn newest(narrow: &'a str, count: u32) -> Self {
        Self {
            narrow,
            anchor: Anchor::Newest,
            before: count,
            after: 0,
        }
    }

    /// The oldest messages of a narrow, up to `count`.
    pub fn oldest(narrow: &'a str, count: u32) -> Self {
        Self {
            narrow,
            anchor: Anchor::Oldest,
            before: 0,
            after: count,
        }
    }
}

/// The position that a page is fetched around. The message at the anchor is
/// included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Newest,
    Oldest,
    /// The message with this id, or the position where it would be.
    Message(i64),
}

impl Anchor {
    fn to_wire(self) -> String {
        match self {
            Self::Newest => "newest".to_owned(),
            Self::Oldest => "oldest".to_owned(),
            Self::Message(id) => id.to_string(),
        }
    }
}

/// Fetch messages using a narrow filter.
pub async fn get(client: &zulip::Client, range: Range<'_>) -> error::Result<Page> {
    response::read(request(client, range)).await
}

fn request(client: &zulip::Client, range: Range<'_>) -> reqwest::RequestBuilder {
    client.get("/api/v1/messages").query(&[
        ("narrow", range.narrow),
        ("anchor", &range.anchor.to_wire()),
        ("num_before", &range.before.to_string()),
        ("num_after", &range.after.to_string()),
        ("apply_markdown", "false"),
        ("allow_empty_topic_name", "true"),
    ])
}

/// The narrow for all messages of a channel.
pub fn channel_narrow(stream_id: i64) -> String {
    serde_json::json!([{"operator": "stream", "operand": stream_id}]).to_string()
}

/// The narrow for one topic of a channel, in the form that this server accepts.
/// `topic` is empty for "general chat".
pub fn topic_narrow(client: &zulip::Client, stream_id: i64, topic: &str) -> String {
    serde_json::json!([
        {"operator": "stream", "operand": stream_id},
        {"operator": "topic", "operand": client.topic(topic)},
    ])
    .to_string()
}

/// The narrow for a direct conversation, in the form that this server accepts.
pub fn direct_narrow(client: &zulip::Client, people: &People) -> String {
    serde_json::json!([direct_filter(client, people)]).to_string()
}

/// The first feature level with `dm` and `is:dm` in place of `pm-with` and
/// `is:private`.
const DIRECT: u64 = 177;

/// A narrow term that selects one direct conversation.
pub(super) fn direct_filter(client: &zulip::Client, people: &People) -> serde_json::Value {
    let operator = if client.has(DIRECT) { "dm" } else { "pm-with" };
    serde_json::json!({"operator": operator, "operand": people})
}

/// A narrow term that excludes all direct messages, including group messages.
pub fn channels_filter(client: &zulip::Client) -> serde_json::Value {
    let direct = if client.has(DIRECT) { "dm" } else { "private" };
    serde_json::json!({"operator": "is", "operand": direct, "negated": true})
}

/// The value of a `type` parameter that means a direct message on this server.
pub(crate) fn direct_type(client: &zulip::Client) -> &'static str {
    /// The first feature level that accepts `direct` in place of `private`.
    const DIRECT: u64 = 174;

    if client.has(DIRECT) {
        "direct"
    } else {
        "private"
    }
}

/// The first messages of a topic, up to `count`.
pub async fn start_of_topic(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
    count: u32,
) -> error::Result<Page> {
    let narrow = topic_narrow(client, stream_id, topic);
    get(client, Range::oldest(&narrow, count)).await
}

/// The first message of a topic, or `None` when it has none.
pub async fn first_of_topic(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
) -> error::Result<Option<message::Message>> {
    let page = start_of_topic(client, stream_id, topic, 1).await?;
    Ok(page.messages.into_iter().next())
}

/// Fetch messages by their ids, with their current content. Deleted ones are
/// left out.
pub async fn by_ids(client: &zulip::Client, ids: &[i64]) -> error::Result<Vec<message::Message>> {
    fetch(client, ids, "false").await
}

/// The first feature level that takes a list of message ids in one request.
const LISTS: u64 = 300;

/// When messages were sent, as pairs of an id and a Unix timestamp. Older
/// servers need one request per message, so there only the first 20 ids are
/// looked up, and otherwise the first 300.
pub async fn times(client: &zulip::Client, ids: &[i64]) -> error::Result<Vec<(i64, i64)>> {
    let most = if client.has(LISTS) { 300 } else { 20 };
    let ids = &ids[..ids.len().min(most)];
    let messages = by_ids(client, ids).await?.into_iter();
    Ok(messages.map(|it| (it.id, it.timestamp)).collect())
}

/// The link previews in each of these messages, by message id. Messages that
/// the server doesn't return are left out.
pub async fn previews(
    client: &zulip::Client,
    ids: &[i64],
) -> error::Result<Vec<(i64, Vec<preview::Preview>)>> {
    let rendered = fetch(client, ids, "true").await?;
    let read = |message: message::Message| {
        let previews = preview::parse(client.base_url(), &message.content);
        (message.id, previews)
    };
    Ok(rendered.into_iter().map(read).collect())
}

/// Fetch messages by their ids. Their content is HTML if `is_rendered` is
/// `"true"`, and Markdown if it is `"false"`.
async fn fetch(
    client: &zulip::Client,
    ids: &[i64],
    is_rendered: &str,
) -> error::Result<Vec<message::Message>> {
    #[derive(Deserialize)]
    struct Content {
        message: message::Message,
    }

    if client.has(LISTS) {
        let request = client.get("/api/v1/messages").query(&[
            ("message_ids", &*serde_json::json!(ids).to_string()),
            ("apply_markdown", is_rendered),
            ("allow_empty_topic_name", "true"),
        ]);
        return Ok(response::read::<Page>(request).await?.messages);
    }
    let mut messages = Vec::new();
    for id in ids {
        let request = client
            .get(&format!("/api/v1/messages/{id}"))
            .query(&[("apply_markdown", is_rendered)]);
        match response::read::<Content>(request).await {
            Ok(content) => messages.push(content.message),
            // This message may be deleted. The others can still be fetched.
            Err(error::Error::Api { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(messages)
}

/// The newest message of a topic, or `None` when it has none.
pub async fn newest_of_topic(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
) -> error::Result<Option<message::Message>> {
    let narrow = topic_narrow(client, stream_id, topic);
    let page = get(client, Range::newest(&narrow, 1)).await?;
    Ok(page.messages.into_iter().last())
}

/// Whether a topic has a message with this id or an older one.
pub async fn has_before(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
    id: i64,
) -> error::Result<bool> {
    let narrow = topic_narrow(client, stream_id, topic);
    let range = Range {
        narrow: &narrow,
        anchor: Anchor::Message(id),
        before: 1,
        after: 0,
    };
    let messages = get(client, range).await?.messages;
    Ok(messages.iter().any(|it| it.id <= id))
}

/// The newest messages that a user sent, in any conversation, up to `count`.
pub async fn sent_by(
    client: &zulip::Client,
    user_id: i64,
    count: u32,
) -> error::Result<Vec<message::Message>> {
    let narrow = serde_json::json!([{"operator": "sender", "operand": user_id}]).to_string();
    Ok(get(client, Range::newest(&narrow, count)).await?.messages)
}

/// All messages sent since a Unix timestamp, oldest first. Fetches at most 5
/// pages of 1000, so on a very busy server the oldest ones are missing.
pub async fn since(client: &zulip::Client, timestamp: i64) -> error::Result<Vec<message::Message>> {
    const PAGE: u32 = 1000;
    const MAX_PAGES: usize = 5;

    let mut messages: Vec<message::Message> = Vec::new();
    for _ in 0..MAX_PAGES {
        let anchor = messages
            .first()
            .map_or(Anchor::Newest, |oldest| Anchor::Message(oldest.id));
        let range = Range {
            anchor,
            ..Range::newest("[]", PAGE)
        };
        let mut page = get(client, range).await?.messages;
        // The page includes the anchor, which is already in `messages`.
        page.retain(|message| messages.first().is_none_or(|oldest| message.id < oldest.id));
        let is_last = page.len() < PAGE as usize
            || page
                .first()
                .is_none_or(|oldest| oldest.timestamp < timestamp);
        page.append(&mut messages);
        messages = page;
        if is_last {
            break;
        }
    }
    messages.retain(|message| message.timestamp >= timestamp);
    Ok(messages)
}

/// Send a message to a topic of a channel. `topic` is empty for "general chat".
///
/// Returns the ID of the newly created message.
pub async fn send(
    client: &zulip::Client,
    stream_id: i64,
    topic: &str,
    content: &str,
) -> error::Result<i64> {
    let form = [
        ("type", "stream"),
        ("to", &stream_id.to_string()),
        ("topic", client.topic(topic)),
        ("content", content),
    ];
    post(client, &form).await
}

/// Send a direct message to everyone in a conversation.
///
/// Returns the ID of the newly created message.
pub async fn send_direct(
    client: &zulip::Client,
    people: &People,
    content: &str,
) -> error::Result<i64> {
    let form = [
        ("type", direct_type(client)),
        ("to", &serde_json::json!(people).to_string()),
        ("content", content),
    ];
    post(client, &form).await
}

async fn post(client: &zulip::Client, form: &[(&str, &str)]) -> error::Result<i64> {
    #[derive(Deserialize)]
    struct Content {
        id: i64,
    }

    let request = client.post("/api/v1/messages").form(form);
    let content: Content = response::read(request).await?;
    Ok(content.id)
}

/// The id of the newest message that the signed-in user sent, or `None` if
/// there is none.
pub async fn newest_sent(client: &zulip::Client) -> error::Result<Option<i64>> {
    let narrow = sent_narrow(client);
    let page = get(client, Range::newest(&narrow, 1)).await?;
    Ok(page.messages.last().map(|message| message.id))
}

/// The messages with this `content` that the signed-in user sent after the
/// message with the id `after`, in any conversation. If the response to sending
/// a message was lost, this tells whether the message arrived.
pub async fn find_sent(
    client: &zulip::Client,
    content: &str,
    after: i64,
) -> error::Result<Vec<Sent>> {
    const COUNT: u32 = 100;

    #[derive(Deserialize)]
    struct Content {
        messages: Vec<sent::Raw>,
        #[serde(default, rename = "found_newest")]
        has_newest: bool,
    }

    let narrow = sent_narrow(client);
    let mut found = Vec::new();
    let mut last = after;
    loop {
        let range = Range {
            narrow: &narrow,
            anchor: Anchor::Message(last),
            before: 0,
            after: COUNT,
        };
        let page: Content = response::read(request(client, range)).await?;
        let mut newer = page.messages;
        newer.retain(|it| it.id > last);
        let newest = newer.iter().map(|it| it.id).max();
        let same = newer.into_iter();
        let same = same.filter(|it| it.content.trim() == content.trim());
        found.extend(same.filter_map(sent::Raw::read));
        match newest {
            Some(newest) if !page.has_newest => last = newest,
            _ => return Ok(found),
        }
    }
}

fn sent_narrow(client: &zulip::Client) -> String {
    serde_json::json!([{"operator": "sender", "operand": client.email()}]).to_string()
}

/// Replace the content of a message.
pub async fn edit(client: &zulip::Client, id: i64, content: &str) -> error::Result<()> {
    let request = client
        .patch(&format!("/api/v1/messages/{id}"))
        .form(&[("content", content)]);
    response::done(request).await
}

/// Rename a topic. `id` is any message in it, since the API renames topics by
/// editing a message.
pub async fn rename_topic(client: &zulip::Client, id: i64, name: &str) -> error::Result<()> {
    let request = client.patch(&format!("/api/v1/messages/{id}")).form(&[
        ("topic", client.topic(name)),
        ("propagate_mode", "change_all"),
        ("send_notification_to_old_thread", "false"),
        ("send_notification_to_new_thread", "false"),
    ]);
    response::done(request).await
}

/// Delete a message for everyone.
pub async fn delete(client: &zulip::Client, id: i64) -> error::Result<()> {
    let request = client.delete(&format!("/api/v1/messages/{id}"));
    response::done(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_with_quotes_and_backslashes_stays_one_operand() {
        let topic = r#"say "hi" \o/"#;
        let client = zulip::Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let narrow = topic_narrow(&client, 3, topic);
        let narrow: serde_json::Value = serde_json::from_str(&narrow).unwrap();
        assert_eq!(narrow[0]["operand"], 3);
        assert_eq!(narrow[1]["operand"], topic);
    }

    #[test]
    fn direct_messages_have_the_name_that_the_server_knows() {
        let client = zulip::Client::new("http://127.0.0.1:1", "a@b.example", "none");
        for (level, kind, operator, direct) in [
            (173, "private", "pm-with", "private"),
            (174, "direct", "pm-with", "private"),
            (176, "direct", "pm-with", "private"),
            (177, "direct", "dm", "dm"),
        ] {
            client.set_feature_level(level);
            assert_eq!(direct_type(&client), kind);
            let narrow = direct_narrow(&client, &People::new([7, 2]));
            let narrow: serde_json::Value = serde_json::from_str(&narrow).unwrap();
            assert_eq!(narrow[0]["operator"], operator);
            assert_eq!(narrow[0]["operand"], serde_json::json!([2, 7]));
            assert_eq!(
                channels_filter(&client),
                serde_json::json!({"operator": "is", "operand": direct, "negated": true})
            );
        }
    }
}
