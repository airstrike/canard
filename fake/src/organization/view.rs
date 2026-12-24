//! The JSON of messages and conversations for a client.

use serde_json::{Value, json};

use super::{Organization, Person, Place, Queue, Reaction, markup, message, topic};

/// The format in which a client wants its messages.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub person: i64,
    /// Send HTML instead of Markdown.
    pub markdown: bool,
    /// Send an empty name for the topic without a name, not "general chat".
    pub empty_topics: bool,
}

impl From<&Queue> for View {
    fn from(queue: &Queue) -> Self {
        Self {
            person: queue.person,
            markdown: queue.markdown,
            empty_topics: queue.capabilities.empty_topics,
        }
    }
}

impl Organization {
    /// The message object of the API, without flags.
    pub fn describe(&self, message: &message::Message, view: View) -> Value {
        let sender = self.person(message.sender);
        let content = if view.markdown {
            markup::html(&message.content, self)
        } else {
            message.content.clone()
        };
        let mut value = json!({
            "id": message.id,
            "sender_id": message.sender,
            "sender_full_name": sender.map(|person| person.name),
            "sender_email": sender.map(|person| &person.email),
            "sender_realm_str": "",
            "avatar_url": sender.and_then(Person::avatar_url),
            "client": message.client,
            "content": content,
            "content_type": if view.markdown { "text/html" } else { "text/x-markdown" },
            "timestamp": message.timestamp,
            "is_me_message": message.content.starts_with("/me "),
            "submessages": [],
            "topic_links": [],
            "reactions": message
                .reactions
                .iter()
                .map(|reaction| self.describe_reaction(reaction))
                .collect::<Vec<_>>(),
        });
        if let Some(edited) = message.edited {
            value["last_edit_timestamp"] = json!(edited);
        }
        if let Some(latest) = message.moves.first() {
            value["last_moved_timestamp"] = json!(latest.timestamp);
        }
        let history = history(message, view);
        if !history.is_empty() {
            value["edit_history"] = json!(history);
        }
        match &message.place {
            Place::Channel { id, topic } => {
                value["type"] = json!("stream");
                value["stream_id"] = json!(id);
                value["recipient_id"] = json!(1_000 + id);
                value["subject"] = json!(topic::shown(topic, view.empty_topics));
                value["display_recipient"] = json!(
                    self.channels
                        .iter()
                        .find(|channel| channel.id == *id)
                        .map(|channel| channel.name)
                );
            }
            Place::Direct(people) => {
                value["type"] = json!("private");
                value["recipient_id"] = json!(5_000 + people.iter().sum::<i64>());
                value["subject"] = json!("");
                value["display_recipient"] = people
                    .iter()
                    .filter_map(|id| self.person(*id))
                    .map(|person| {
                        json!({
                            "id": person.id,
                            "email": person.email,
                            "full_name": person.name,
                            "is_mirror_dummy": false,
                        })
                    })
                    .collect();
            }
        }
        value
    }

    /// The reaction object of the API.
    pub(super) fn describe_reaction(&self, reaction: &Reaction) -> Value {
        json!({
            "emoji_name": reaction.emoji.name,
            "emoji_code": reaction.emoji.code,
            "reaction_type": reaction.emoji.kind(),
            "user_id": reaction.person,
            "user": self.person(reaction.person).map(|person| json!({
                "id": person.id,
                "email": person.email,
                "full_name": person.name,
            })),
        })
    }

    /// The `recent_private_conversations` list of the API.
    pub fn recent_conversations(&self, person: i64) -> Value {
        let mut latest: Vec<(Vec<i64>, i64)> = Vec::new();
        let newest_first = self.messages.values().rev();
        for message in newest_first {
            if let Place::Direct(people) = &message.place
                && people.contains(&person)
            {
                let others: Vec<_> = people.iter().copied().filter(|id| *id != person).collect();
                if !latest.iter().any(|(seen, _)| *seen == others) {
                    latest.push((others, message.id));
                }
            }
        }
        latest
            .into_iter()
            .map(|(others, id)| json!({"user_ids": others, "max_message_id": id}))
            .collect()
    }
}

/// The `edit_history` of the API, latest change first. It doesn't have the
/// earlier texts, since the server doesn't store them.
fn history(message: &message::Message, view: View) -> Vec<Value> {
    let moves = message.moves.iter().map(|it| {
        let mut change = json!({"timestamp": it.timestamp});
        if it.from.0 != it.to.0 {
            change["prev_stream"] = json!(it.from.0);
            change["stream"] = json!(it.to.0);
        }
        if it.from.1 != it.to.1 {
            change["prev_topic"] = json!(topic::shown(&it.from.1, view.empty_topics));
            change["topic"] = json!(topic::shown(&it.to.1, view.empty_topics));
        }
        change
    });
    let edit = message.edited.map(|time| json!({"timestamp": time}));
    moves.chain(edit).collect()
}
