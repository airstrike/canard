//! Sending, editing and deleting messages.

use super::*;

/// The maximum length of a message, in characters.
const MAX_MESSAGE_LENGTH: usize = 10_000;

/// The place and the text of a message that passed
/// [`check`](Organization::check).
struct Checked {
    place: Place,
    content: String,
}

impl Organization {
    /// Return an error if `sender` may not send this message there.
    fn check(&self, sender: i64, place: Place, content: &str) -> Result<Checked, Error> {
        if content.trim().is_empty() {
            return Err(Error::bad("Message must not be empty"));
        }
        if content.chars().count() > MAX_MESSAGE_LENGTH {
            return Err(Error::bad("Message too long"));
        }
        let content = content.trim_end().to_string();
        let (id, topic) = match &place {
            Place::Channel { id, topic } => (id, topic),
            Place::Direct(people) => {
                self.check_direct(sender, people)?;
                return Ok(Checked { place, content });
            }
        };
        let channel = self.open_channel(&json!(id), sender)?;
        if channel.archived {
            return Err(Error::bad("Not authorized to send to this channel"));
        }
        let is_admin = self
            .person(sender)
            .is_some_and(|person| matches!(person.role, Role::Owner | Role::Admin));
        if channel.restricted && !is_admin {
            return Err(Error::bad(
                "You do not have permission to post in this channel.",
            ));
        }
        let policy = match channel.topics {
            Topics::Inherit => self.topics,
            own => own,
        };
        match policy {
            Topics::Named if topic.is_empty() => Err(Error::bad(
                "Sending messages to the general chat is not allowed in this channel.",
            )),
            Topics::Unnamed if !topic.is_empty() => Err(Error::bad(
                "Only the general chat topic is allowed in this channel.",
            )),
            _ => Ok(Checked { place, content }),
        }
    }

    /// Add a message, and tell everyone who receives it.
    pub fn send(
        &mut self,
        sender: i64,
        place: Place,
        content: &str,
        local_id: Option<&str>,
    ) -> Result<i64, Error> {
        let Checked { place, content } = self.check(sender, place, content)?;
        let id = self.messages.keys().next_back().map_or(1, |last| last + 1);
        let unread: BTreeSet<_> = self
            .audience(&place)
            .into_iter()
            .filter(|person| *person != sender)
            .collect();
        let message = message::Message {
            id,
            sender,
            place,
            content,
            client: "website",
            timestamp: now(),
            edited: None,
            moves: Vec::new(),
            reactions: Vec::new(),
            unread,
            starred: BTreeSet::new(),
        };
        self.messages.insert(id, message.clone());
        self.publish("message", |organization, queue| {
            if !organization.is_visible(&message, queue.person) {
                return Vec::new();
            }
            let mut event = json!({
                "message": organization.describe(&message, queue.into()),
                "flags": organization.flags(&message, queue.person),
            });
            if queue.person == sender
                && let Some(local_id) = local_id
            {
                event["local_message_id"] = json!(local_id);
            }
            vec![event]
        });
        Ok(id)
    }

    /// Edit the text of a message, its topic or channel, or both. A new topic
    /// applies to all messages within the `reach` of the edit.
    pub fn edit(&mut self, person: i64, id: i64, edit: Edit<'_>) -> Result<(), Error> {
        let Edit {
            content,
            topic,
            channel,
            reach,
        } = edit;
        let message = self.message(id, person)?.clone();
        if content.is_none() && topic.is_none() && channel.is_none() {
            return Err(Error::bad("Nothing to change"));
        }
        if content.is_some() && message.sender != person {
            return Err(Error::bad("You don't have permission to edit this message"));
        }
        let checked = content
            .map(|content| self.check(person, message.place.clone(), content))
            .transpose()?;
        if channel.is_some_and(|id| self.channels.iter().all(|it| it.id != id)) {
            return Err(Error::bad("Invalid channel ID"));
        }
        let moves = topic.is_some() || channel.is_some();
        let moved: Vec<i64> = match (moves, message.place.channel()) {
            (true, None) => return Err(Error::bad("Direct messages cannot have topics.")),
            (true, Some((channel, old))) => self
                .messages
                .values()
                .filter(|other| match reach {
                    Reach::All => other.place.is_topic(channel, old),
                    Reach::Later => other.id >= id && other.place.is_topic(channel, old),
                    Reach::One => other.id == id,
                })
                .map(|other| other.id)
                .collect(),
            (false, _) => vec![id],
        };
        let time = now();
        for moved in &moved {
            if let Some(message) = self.messages.get_mut(moved)
                && let Place::Channel { id, topic: name } = &mut message.place
            {
                let from = (*id, name.clone());
                *id = channel.unwrap_or(*id);
                if let Some(topic) = topic {
                    *name = topic::name(topic);
                }
                let to = (*id, name.clone());
                if from != to {
                    let moved = message::Move {
                        timestamp: time,
                        from,
                        to,
                    };
                    message.moves.insert(0, moved);
                }
            }
        }
        if let Some(checked) = checked
            && let Some(message) = self.messages.get_mut(&id)
        {
            message.content = checked.content;
            message.edited = Some(time);
        }
        let new = self.message(id, person)?.clone();
        self.publish("update_message", |organization, queue| {
            if !organization.is_visible(&new, queue.person) {
                return Vec::new();
            }
            let view = View::from(queue);
            let mut event = json!({
                "user_id": person,
                "edit_timestamp": time,
                "message_id": id,
                "message_ids": moved,
                "flags": organization.flags(&new, queue.person),
                "rendering_only": false,
                "is_me_message": new.content.starts_with("/me "),
            });
            if content.is_some() {
                event["orig_content"] = json!(message.content);
                event["orig_rendered_content"] =
                    json!(markup::html(&message.content, organization));
                event["content"] = json!(new.content);
                event["rendered_content"] = json!(markup::html(&new.content, organization));
            }
            if let Some((old, _)) = message.place.channel() {
                event["stream_id"] = json!(old);
            }
            if let Some(channel) = channel {
                event["new_stream_id"] = json!(channel);
            }
            if moves
                && let (Some((_, old)), Some((_, new))) =
                    (message.place.channel(), new.place.channel())
            {
                event["orig_subject"] = json!(topic::shown(old, view.empty_topics));
                event["subject"] = json!(topic::shown(new, view.empty_topics));
                event["propagate_mode"] = json!(reach.mode());
                event["topic_links"] = json!([]);
            }
            vec![event]
        });
        Ok(())
    }

    /// Delete a message. Only its sender and administrators may do that.
    pub fn delete(&mut self, person: i64, id: i64) -> Result<(), Error> {
        let message = self.message(id, person)?.clone();
        let runs = self
            .person(person)
            .is_some_and(|person| matches!(person.role, Role::Owner | Role::Admin));
        if message.sender != person && !runs {
            return Err(Error::bad(
                "You don't have permission to delete this message",
            ));
        }
        self.publish("delete_message", |organization, queue| {
            if !organization.is_visible(&message, queue.person) {
                return Vec::new();
            }
            let mut event = match &message.place {
                Place::Channel { id, topic } => json!({
                    "message_type": "stream",
                    "stream_id": id,
                    "topic": topic::shown(topic, queue.capabilities.empty_topics),
                }),
                Place::Direct(_) => json!({"message_type": "private"}),
            };
            if queue.capabilities.bulk_deletion {
                event["message_ids"] = json!([id]);
            } else {
                event["message_id"] = json!(id);
            }
            vec![event]
        });
        self.messages.remove(&id);
        Ok(())
    }
}
