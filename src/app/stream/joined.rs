//! The topics that the signed-in person takes part in.

use canard_model::message;
use serde::{Deserialize, Serialize};

use crate::app::relocation::{self, Relocation};

/// A topic that nobody wrote in for this long is no longer shown.
pub const MAX_AGE: i64 = 7 * 24 * 60 * 60;
/// How many topics a channel shows at most, besides the open one.
pub const MAX_TOPICS: usize = 5;

/// A topic the signed-in person wrote in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Topic {
    stream_id: i64,
    name: String,
    /// When anyone last wrote in it.
    activity: i64,
}

/// Who wrote a message, as far as joining its topic goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    /// The signed-in person.
    Oneself,
    Other,
}

/// Every topic the signed-in person is known to have written in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Topics(Vec<Topic>);

impl Topics {
    /// Take in a new message. The signed-in person joins the topics of their
    /// own. Returns whether that changed anything.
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

    /// Whether any topic of a channel is known here.
    pub fn has_channel(&self, stream_id: i64) -> bool {
        self.0.iter().any(|topic| topic.stream_id == stream_id)
    }

    /// Follow a topic that was renamed, or went to another channel.
    pub fn relocate(&mut self, relocation: &Relocation) {
        let Relocation { from, to, .. } = relocation;
        let position = |topics: &[Topic], place: &relocation::Topic| {
            topics
                .iter()
                .position(|it| it.stream_id == place.stream_id && it.name == place.name)
        };
        if !relocation.is_whole {
            return;
        }
        let Some(old) = position(&self.0, from) else {
            return;
        };
        let activity = self.0.remove(old).activity;
        match position(&self.0, to) {
            Some(known) => self.0[known].activity = self.0[known].activity.max(activity),
            None => self.0.push(Topic {
                stream_id: to.stream_id,
                name: to.name.clone(),
                activity,
            }),
        }
    }

    /// Take in what the server has: messages by the signed-in person, and
    /// the `recent` ones by everyone, oldest first.
    pub fn refresh(&mut self, own: &[message::Message], recent: &[message::Message]) {
        // A topic that should be among the recent ones and is not was renamed
        // or deleted.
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

    /// The topics of a channel that are still going at the time `now`, the
    /// most recently active first.
    pub fn recent(&self, stream_id: i64, now: i64) -> Vec<&str> {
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
            .map(|topic| topic.name.as_str())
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

    #[test]
    fn a_topic_that_went_quiet_is_hidden_and_a_new_message_brings_it_back() {
        let mut topics = joined("boats", NOW - 8 * DAY);
        assert!(topics.recent(OPEN, NOW).is_empty());
        assert!(topics.record(&message(2, 2, "boats", NOW, ""), Author::Other));
        assert_eq!(topics.recent(OPEN, NOW), ["boats"]);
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
        assert_eq!(topics.recent(OPEN, NOW), ["boats"]);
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
        assert_eq!(topics.recent(OPEN, NOW), ["5", "4", "3", "2", "1"]);
    }

    #[test]
    fn a_topic_that_was_renamed_leaves_with_its_old_name() {
        let mut topics = joined("old name", NOW - DAY);
        let renamed = [
            message(1, 1, "new name", NOW - DAY, ""),
            message(2, 2, "another", NOW, ""),
        ];
        topics.refresh(&renamed[..1], &renamed);
        assert_eq!(topics.recent(OPEN, NOW), ["new name"]);
    }
}
