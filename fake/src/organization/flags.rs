//! The flags of messages: read, starred and mentioned, for each person.

use super::*;

impl Organization {
    /// This person's flags on a message.
    pub fn flags(&self, message: &message::Message, person: i64) -> Vec<&'static str> {
        let mut flags = Vec::new();
        if !message.unread.contains(&person) {
            flags.push("read");
        }
        if message.starred.contains(&person) {
            flags.push("starred");
        }
        if self
            .person(person)
            .is_some_and(|person| message.mentions(person.id, person.name))
        {
            flags.push("mentioned");
        }
        if message.mentions_everyone() {
            flags.push("wildcard_mentioned");
        }
        flags
    }

    /// The `unread_msgs` object of the API.
    pub fn unread(&self, view: View) -> Value {
        let mut count = 0;
        let mut mentions = Vec::new();
        let mut people: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        let mut groups: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        let mut topics: BTreeMap<(i64, &str), Vec<i64>> = BTreeMap::new();
        for message in self.messages.values() {
            if !message.unread.contains(&view.person) || !self.is_visible(message, view.person) {
                continue;
            }
            count += 1;
            let flags = self.flags(message, view.person);
            if flags.iter().any(|flag| flag.ends_with("mentioned")) {
                mentions.push(message.id);
            }
            match &message.place {
                Place::Channel { id, topic } => topics.entry((*id, topic)).or_default(),
                Place::Direct(group) if group.len() > 2 => {
                    let ids: Vec<_> = group.iter().map(i64::to_string).collect();
                    groups.entry(ids.join(",")).or_default()
                }
                Place::Direct(_) => people.entry(message.sender).or_default(),
            }
            .push(message.id);
        }
        json!({
            "count": count,
            "mentions": mentions,
            "old_unreads_missing": false,
            "pms": people
                .into_iter()
                .map(|(id, ids)| json!({
                    "other_user_id": id,
                    "sender_id": id,
                    "unread_message_ids": ids,
                }))
                .collect::<Vec<_>>(),
            "huddles": groups
                .into_iter()
                .map(|(group, ids)| json!({
                    "user_ids_string": group,
                    "unread_message_ids": ids,
                }))
                .collect::<Vec<_>>(),
            "streams": topics
                .into_iter()
                .map(|((id, topic), ids)| json!({
                    "stream_id": id,
                    "topic": topic::shown(topic, view.empty_topics),
                    "unread_message_ids": ids,
                }))
                .collect::<Vec<_>>(),
        })
    }

    /// Set or clear a flag on messages. Returns the ids of those that changed.
    pub fn flag(
        &mut self,
        person: i64,
        ids: &[i64],
        flag: &str,
        change: Change,
    ) -> Result<Vec<i64>, Error> {
        if !["read", "starred"].contains(&flag) {
            return Err(Error::bad(format!("Invalid flag: '{flag}'")));
        }
        let mut changed = Vec::new();
        for id in ids {
            let Ok(message) = self.message_mut(*id, person) else {
                continue;
            };
            let is_changed = match (flag, change) {
                ("read", Change::Add) => message.unread.remove(&person),
                ("read", Change::Remove) => message.unread.insert(person),
                (_, Change::Add) => message.starred.insert(person),
                (_, Change::Remove) => message.starred.remove(&person),
            };
            if is_changed {
                changed.push(*id);
            }
        }
        if changed.is_empty() {
            return Ok(changed);
        }
        self.publish("update_message_flags", |organization, queue| {
            if queue.person != person {
                return Vec::new();
            }
            let op = change.op();
            let mut event = json!({
                "op": op,
                "operation": op,
                "flag": flag,
                "messages": changed,
                "all": false,
            });
            if flag == "read" && change == Change::Remove {
                // Lets a client count these messages as unread without fetching
                // them.
                event["message_details"] = changed
                    .iter()
                    .filter_map(|id| organization.messages.get(id))
                    .map(|message| (message.id.to_string(), organization.locate(message, queue)))
                    .collect::<serde_json::Map<_, _>>()
                    .into();
            }
            vec![event]
        });
        Ok(changed)
    }

    /// Mark all messages as read. The event for this has an empty list of
    /// messages.
    pub fn read_all(&mut self, person: i64) {
        for message in self.messages.values_mut() {
            message.unread.remove(&person);
        }
        self.publish("update_message_flags", |_, queue| {
            if queue.person != person {
                return Vec::new();
            }
            vec![json!({
                "op": "add",
                "operation": "add",
                "flag": "read",
                "messages": [],
                "all": true,
            })]
        });
    }

    /// The place of a message, and whether it mentions the person of this
    /// queue.
    fn locate(&self, message: &message::Message, queue: &Queue) -> Value {
        let mut place = match &message.place {
            Place::Channel { id, topic } => json!({
                "type": "stream",
                "stream_id": id,
                "topic": topic::shown(topic, queue.capabilities.empty_topics),
            }),
            Place::Direct(people) => json!({
                "type": "private",
                "user_ids": people
                    .iter()
                    .filter(|id| **id != queue.person)
                    .collect::<Vec<_>>(),
            }),
        };
        let flags = self.flags(message, queue.person);
        if flags.iter().any(|flag| flag.ends_with("mentioned")) {
            place["mentioned"] = json!(true);
        }
        place
    }
}
