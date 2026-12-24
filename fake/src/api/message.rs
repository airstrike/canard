//! Messages, their reactions and flags, and typing notifications.

use axum::extract::{Path, State};
use serde_json::json;

use super::caller::Caller;
use super::request;
use crate::Error;
use crate::fields::Fields;
use crate::organization::{
    Change, Edit, Emoji, Narrow, Organization, Reach, Typing, markup, message,
};
use crate::reply::Reply;
use crate::server::Shared;

/// The messages around an anchor, as positions in the filtered history.
struct Page {
    ids: Vec<i64>,
    anchor: i64,
    found_anchor: bool,
    found_newest: bool,
    found_oldest: bool,
}

impl Page {
    fn read(
        fields: &Fields,
        narrow: &Narrow,
        organization: &Organization,
        me: i64,
    ) -> Result<Self, Error> {
        let count = |name: &'static str| {
            let count = fields.number(name).ok_or(Error::Missing(name))?;
            usize::try_from(count).map_err(|_| Error::bad(format!("Bad value for '{name}'")))
        };
        let (before, after) = (count("num_before")?, count("num_after")?);
        if before + after > 5_000 {
            return Err(Error::bad("Too many messages requested (maximum 5000)."));
        }
        let messages: Vec<&message::Message> = organization
            .messages
            .values()
            .filter(|message| organization.message(message.id, me).is_ok())
            .filter(|message| narrow.admits(message, organization, me))
            .collect();
        // The largest anchor that Zulip accepts. It means the newest message.
        const LARGE: i64 = 10_000_000_000_000_000;
        let anchor = match fields.required("anchor")?.as_str() {
            "newest" => LARGE,
            "oldest" => 0,
            "first_unread" => messages
                .iter()
                .find(|message| message.unread.contains(&me))
                .map_or(LARGE, |message| message.id),
            id => id.parse().map_err(|_| Error::bad("Invalid anchor"))?,
        };
        let include_anchor = fields.flag("include_anchor").unwrap_or(true);
        let split = messages.partition_point(|message| message.id < anchor);
        let found_anchor = messages.get(split).is_some_and(|found| found.id == anchor);
        let resume = split + usize::from(found_anchor);
        let first = split.saturating_sub(before);
        let last = (resume + after).min(messages.len());
        let ids = messages[first..last]
            .iter()
            .map(|message| message.id)
            .filter(|id| include_anchor || *id != anchor)
            .collect();
        Ok(Self {
            ids,
            anchor,
            found_anchor: found_anchor && include_anchor,
            found_newest: last == messages.len(),
            found_oldest: first == 0,
        })
    }
}

/// A page of message history, filtered by a narrow.
pub async fn list(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let view = request::view(&fields, me);
    let is_old = shared.conditions().borrow().old;
    shared.read(|organization| {
        let mut narrow = Narrow::parse(fields.json("narrow").as_ref(), organization, me)?;
        if is_old {
            narrow = narrow.naming_topics(fields.json("narrow").as_ref());
        }
        let page = match fields.json("message_ids") {
            Some(ids) => Page {
                ids: serde_json::from_value::<Vec<i64>>(ids)
                    .map_err(|_| Error::bad("message_ids is not valid JSON"))?
                    .into_iter()
                    .filter(|id| organization.message(*id, me).is_ok())
                    .collect(),
                anchor: 0,
                found_anchor: false,
                found_newest: false,
                found_oldest: false,
            },
            None => Page::read(&fields, &narrow, organization, me)?,
        };
        let words = narrow.words();
        let messages: Vec<_> = page
            .ids
            .iter()
            .filter_map(|id| organization.messages.get(id))
            .map(|message| {
                let mut value = organization.describe(message, view);
                value["flags"] = json!(organization.flags(message, me));
                if !words.is_empty() {
                    // Always HTML, even if the client asked for Markdown.
                    let content = markup::html(&message.content, organization);
                    let topic = value["subject"].as_str().unwrap_or_default();
                    let marked = (highlight(&content, &words), highlight(topic, &words));
                    value["match_content"] = json!(marked.0);
                    value["match_subject"] = json!(marked.1);
                }
                value
            })
            .collect();
        Ok(json!({
            "messages": messages,
            "anchor": page.anchor,
            "found_anchor": page.found_anchor,
            "found_newest": page.found_newest,
            "found_oldest": page.found_oldest,
            "history_limited": false,
        })
        .into())
    })
}

/// Mark the search terms in a text, but not within HTML tags.
fn highlight(text: &str, words: &[&str]) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        in_tag = match next {
            '<' => true,
            '>' => false,
            _ => in_tag,
        };
        let found = words
            .iter()
            .filter(|_| !in_tag)
            .filter_map(|word| {
                rest.get(..word.len())
                    .filter(|t| t.eq_ignore_ascii_case(word))
            })
            .max_by_key(|found| found.len());
        match found {
            Some(found) => {
                out.push_str(&format!("<span class=\"highlight\">{found}</span>"));
                rest = &rest[found.len()..];
            }
            None => {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

/// One message.
pub async fn one(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    shared.read(|organization| {
        let message = organization.message(id, me)?;
        let mut value = organization.describe(message, request::view(&fields, me));
        value["flags"] = json!(organization.flags(message, me));
        Ok(json!({"message": value, "raw_content": message.content}).into())
    })
}

/// Send a message.
pub async fn send(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let content = fields.required("content")?;
    let local_id = fields.text("local_id");
    shared.change(|organization| {
        let place = request::place(&fields, organization, me)?;
        let id = organization.send(me, place, &content, local_id.as_deref())?;
        Ok(json!({"id": id}).into())
    })
}

/// Edit the text or the topic of a message.
pub async fn edit(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    let content = fields.text("content");
    let topic = fields.text("topic").or_else(|| fields.text("subject"));
    let mode = fields.text("propagate_mode");
    let edit = Edit {
        content: content.as_deref(),
        topic: topic.as_deref(),
        channel: fields.number("stream_id"),
        reach: mode.as_deref().and_then(Reach::find).unwrap_or(Reach::One),
    };
    shared.change(|organization| {
        organization.edit(me, id, edit)?;
        Ok(json!({"detached_uploads": []}).into())
    })
}

/// Delete a message.
pub async fn delete(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
) -> Result<Reply, Error> {
    shared.change(|organization| organization.delete(me, id))?;
    Ok(Reply::done())
}

/// Add a reaction.
pub async fn react(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    let emoji = emoji(&fields)?;
    shared.change(|organization| organization.react(me, id, emoji, Change::Add))?;
    Ok(Reply::done())
}

/// Remove a reaction.
pub async fn unreact(
    State(shared): State<Shared>,
    Caller(me): Caller,
    Path(id): Path<i64>,
    fields: Fields,
) -> Result<Reply, Error> {
    let emoji = emoji(&fields)?;
    shared.change(|organization| organization.react(me, id, emoji, Change::Remove))?;
    Ok(Reply::done())
}

/// Read the emoji of a request. If it has a code, it must match the name. An
/// emoji whose name the server doesn't know is accepted as it is.
fn emoji(fields: &Fields) -> Result<Emoji, Error> {
    let name = fields.required("emoji_name")?;
    let code = fields.text("emoji_code");
    let is_meant = |emoji: &Emoji| {
        let kind = fields.text("reaction_type");
        code.as_ref().is_none_or(|code| *code == emoji.code)
            && kind.is_none_or(|kind| kind == emoji.kind())
    };
    if let Some(emoji) = Emoji::named(&name).filter(is_meant) {
        return Ok(emoji);
    }
    match code.filter(|_| Emoji::named(&name).is_none()) {
        Some(code) if fields.text("reaction_type").as_deref() != Some("realm_emoji") => Ok(Emoji {
            name,
            code,
            custom: false,
        }),
        _ => Err(Error::bad(format!("Emoji '{name}' does not exist"))),
    }
}

/// Set or clear a flag on messages, by their ids.
pub async fn flag(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let ids = fields
        .numbers("messages")
        .ok_or(Error::Missing("messages"))?;
    let change = change(&fields)?;
    let flag = fields.required("flag")?;
    let changed = shared.change(|organization| organization.flag(me, &ids, &flag, change))?;
    Ok(json!({"messages": changed, "ignored_because_not_subscribed_channels": []}).into())
}

/// Set or clear a flag on a page of filtered history.
pub async fn flag_narrow(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let change = change(&fields)?;
    let flag = fields.required("flag")?;
    shared.change(|organization| {
        let narrow = Narrow::parse(fields.json("narrow").as_ref(), organization, me)?;
        let page = Page::read(&fields, &narrow, organization, me)?;
        let changed = organization.flag(me, &page.ids, &flag, change)?;
        Ok(json!({
            "processed_count": page.ids.len(),
            "updated_count": changed.len(),
            "first_processed_id": page.ids.first(),
            "last_processed_id": page.ids.last(),
            "found_oldest": page.found_oldest,
            "found_newest": page.found_newest,
            "ignored_because_not_subscribed_channels": [],
        })
        .into())
    })
}

fn change(fields: &Fields) -> Result<Change, Error> {
    match fields.required("op")?.as_str() {
        "add" => Ok(Change::Add),
        "remove" => Ok(Change::Remove),
        op => Err(Error::bad(format!("Invalid op: {op}"))),
    }
}

/// Mark everything as read.
pub async fn read_all(State(shared): State<Shared>, Caller(me): Caller) -> Result<Reply, Error> {
    shared.change(|organization| {
        organization.read_all(me);
        Ok(json!({"complete": true}).into())
    })
}

/// Mark a channel as read.
pub async fn read_channel(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let channel = fields
        .number("stream_id")
        .ok_or(Error::Missing("stream_id"))?;
    read(&shared, me, |message| {
        message.place.channel().is_some_and(|(id, _)| id == channel)
    })
}

/// Mark a topic as read.
pub async fn read_topic(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let channel = fields
        .number("stream_id")
        .ok_or(Error::Missing("stream_id"))?;
    let topic = crate::organization::topic::name(&fields.required("topic_name")?);
    read(&shared, me, |message| {
        message.place.is_topic(channel, &topic)
    })
}

fn read(
    shared: &Shared,
    me: i64,
    which: impl Fn(&message::Message) -> bool,
) -> Result<Reply, Error> {
    shared.change(|organization| {
        let ids: Vec<_> = organization
            .messages
            .values()
            .filter(|message| message.unread.contains(&me) && which(message))
            .map(|message| message.id)
            .collect();
        organization.flag(me, &ids, "read", Change::Add)?;
        Ok(json!({"complete": true}).into())
    })
}

/// Tell the others that the caller started or stopped typing.
pub async fn typing(
    State(shared): State<Shared>,
    Caller(me): Caller,
    mut fields: Fields,
) -> Result<Reply, Error> {
    fields.default("type", "direct");
    let typing = match fields.required("op")?.as_str() {
        "start" => Typing::Started,
        "stop" => Typing::Stopped,
        op => return Err(Error::bad(format!("Invalid op: {op}"))),
    };
    shared.change(|organization| {
        let place = request::place(&fields, organization, me)?;
        organization.check_typing(me, &place)?;
        organization.typing(me, &place, typing)?;
        Ok(Reply::done())
    })
}

/// Render the Markdown of a message for a preview.
pub async fn render(
    State(shared): State<Shared>,
    _: Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let content = fields.required("content")?;
    let rendered = shared.read(|organization| markup::html(&content, organization));
    Ok(json!({"rendered": rendered}).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_words_are_marked_outside_tags() {
        assert_eq!(
            highlight("<a href=\"/tide\">Tide</a>", &["tide"]),
            "<a href=\"/tide\"><span class=\"highlight\">Tide</span></a>"
        );
    }
}
