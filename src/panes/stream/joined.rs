//! The topics that the signed-in user takes part in.

use canard_model::message;
use canard_model::topic::Name;
use serde::{Deserialize, Serialize};

use crate::panes::relocation::Relocation;

/// A topic that nobody wrote in for this long is no longer shown.
pub const MAX_AGE: i64 = 7 * 24 * 60 * 60;
/// How many topics a channel shows at most, besides the open one.
pub const MAX_TOPICS: usize = 5;

/// A topic the signed-in user wrote in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Topic {
    stream_id: i64,
    name: Name,
    /// When anyone last wrote in it.
    activity: i64,
}

/// Whether the signed-in user wrote a message, which adds its topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    /// The signed-in user.
    Oneself,
    Other,
}

/// Every topic the signed-in user is known to have written in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Topic>")]
pub struct Topics(Vec<Topic>);

impl From<Vec<Topic>> for Topics {
    /// Merges topics that differ only in upper and lower case, which files from
    /// earlier versions can have.
    fn from(saved: Vec<Topic>) -> Self {
        let mut topics = Self::default();
        for topic in saved {
            topics.add(topic);
        }
        topics
    }
}

impl Topics {
    /// Add a topic. If it is known already, the one with the newer activity
    /// stays.
    fn add(&mut self, topic: Topic) {
        let is_same = |it: &&mut Topic| it.stream_id == topic.stream_id && it.name == topic.name;
        match self.0.iter_mut().find(is_same) {
            Some(known) if known.activity < topic.activity => *known = topic,
            Some(_) => {}
            None => self.0.push(topic),
        }
    }

    /// Add a new message. A message by the signed-in user adds its topic.
    /// Returns whether anything changed.
    pub fn record(&mut self, message: &message::Message, author: Author) -> bool {
        let Some(stream_id) = message.stream_id else {
            return false;
        };
        let known = self
            .0
            .iter_mut()
            .find(|topic| topic.stream_id == stream_id && topic.name == message.topic);
        match known {
            Some(topic) => {
                let is_newer = topic.activity < message.timestamp;
                topic.activity = topic.activity.max(message.timestamp);
                is_newer
            }
            None if author == Author::Oneself => {
                self.0.push(Topic {
                    stream_id,
                    name: message.topic.clone(),
                    activity: message.timestamp,
                });
                true
            }
            None => false,
        }
    }

    /// Whether the signed-in user takes part in any topic of a channel.
    pub fn has_channel(&self, stream_id: i64) -> bool {
        self.0.iter().any(|topic| topic.stream_id == stream_id)
    }

    /// Apply a rename of a topic, or its move to another channel.
    pub fn relocate(&mut self, relocation: &Relocation) {
        let Relocation { from, to, .. } = relocation;
        if !relocation.is_whole {
            return;
        }
        let is_old = |it: &Topic| it.stream_id == from.stream_id && it.name == from.name;
        let Some(old) = self.0.iter().position(is_old) else {
            return;
        };
        let activity = self.0.remove(old).activity;
        self.add(Topic {
            stream_id: to.stream_id,
            name: to.name.clone(),
            activity,
        });
    }

    /// Update the topics from the messages that the server sent: the user's
    /// `own`, and the `recent` ones by everyone, oldest first.
    pub fn refresh(&mut self, own: &[message::Message], recent: &[message::Message]) {
        // If a topic was active in the time span of the recent messages but has
        // none of them, it was renamed or deleted.
        if let (Some(first), Some(last)) = (recent.first(), recent.last()) {
            self.0.retain(|topic| {
                !(first.timestamp..=last.timestamp).contains(&topic.activity)
                    || recent.iter().any(|message| {
                        message.stream_id == Some(topic.stream_id) && message.topic == topic.name
                    })
            });
        }
        for message in own {
            self.record(message, Author::Oneself);
        }
        for message in recent {
            self.record(message, Author::Other);
        }
    }

    /// The topics of a channel that were active within [`MAX_AGE`] before the
    /// time `now`, the most recently active first.
    pub fn recent(&self, stream_id: i64, now: i64) -> Vec<&Name> {
        let mut topics: Vec<&Topic> = self
            .0
            .iter()
            .filter(|topic| {
                topic.stream_id == stream_id && now.saturating_sub(topic.activity) <= MAX_AGE
            })
            .collect();
        topics.sort_by_key(|topic| std::cmp::Reverse(topic.activity));
        topics
            .into_iter()
            .take(MAX_TOPICS)
            .map(|topic| &topic.name)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{OPEN, message};

    const DAY: i64 = 24 * 60 * 60;
    const NOW: i64 = 100 * DAY;

    fn joined(topic: &str, activity: i64) -> Topics {
        let mut topics = Topics::default();
        topics.record(&message(1, 1, topic, activity, ""), Author::Oneself);
        topics
    }

    fn recent(topics: &Topics) -> Vec<&str> {
        let names = topics.recent(OPEN, NOW).into_iter();
        names.map(Name::as_str).collect()
    }

    #[test]
    fn a_topic_that_went_quiet_is_hidden_and_a_new_message_brings_it_back() {
        let mut topics = joined("boats", NOW - 8 * DAY);
        assert!(topics.recent(OPEN, NOW).is_empty());
        assert!(topics.record(&message(2, 2, "boats", NOW, ""), Author::Other));
        assert_eq!(recent(&topics), ["boats"]);
    }

    #[test]
    fn a_topic_counts_by_its_last_message_from_anyone() {
        let mut topics = Topics::default();
        topics.refresh(
            &[message(1, 1, "boats", NOW - 30 * DAY, "")],
            &[
                message(2, 2, "boats", NOW - DAY, ""),
                message(3, 2, "someone else's", NOW, ""),
            ],
        );
        assert_eq!(recent(&topics), ["boats"]);
    }

    #[test]
    fn only_the_most_recent_topics_fit() {
        let mut topics = Topics::default();
        for index in 0..=MAX_TOPICS as i64 {
            topics.record(
                &message(index, 1, &index.to_string(), NOW + index, ""),
                Author::Oneself,
            );
        }
        assert_eq!(recent(&topics), ["5", "4", "3", "2", "1"]);
    }

    #[test]
    fn a_topic_that_was_renamed_leaves_with_its_old_name() {
        let mut topics = joined("old name", NOW - DAY);
        let renamed = [
            message(1, 1, "new name", NOW - DAY, ""),
            message(2, 2, "another", NOW, ""),
        ];
        topics.refresh(&renamed[..1], &renamed);
        assert_eq!(recent(&topics), ["new name"]);
    }
    #[test]
    fn a_file_with_a_topic_in_two_spellings_loads_as_one_topic() {
        let topic = |name: &str, activity: i64| serde_json::json!({"stream_id": OPEN, "name": name, "activity": activity});
        let saved = [
            topic("boats", NOW - 2),
            topic("Boats", NOW),
            topic("lunch", NOW - 1),
        ];
        let topics: Topics = serde_json::from_value(saved.into()).unwrap();
        assert_eq!(recent(&topics), ["Boats", "lunch"]);
    }
}
