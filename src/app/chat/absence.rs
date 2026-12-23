//! What moved while the connection was gone.

use std::collections::HashSet;

use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::message;

use crate::app::relocation::{Relocation, Topic};

/// How many messages at each end of a topic say where it is.
const EACH: usize = 2;

/// The topics that matter, as they were when the connection was lost, while
/// the server is asked where they are now.
#[derive(Debug)]
pub struct Absence {
    /// Which answer this waits for.
    pub number: u64,
    known: Vec<Known>,
    /// What moved since the server was asked.
    moves: Vec<Relocation>,
}

/// A topic, by the messages that are known of it.
#[derive(Debug, Clone)]
struct Known {
    /// What it was called when the server was asked.
    asked: Topic,
    /// What it is called here.
    topic: Topic,
    /// The oldest first.
    ids: Vec<i64>,
}

impl Known {
    /// The messages that stand for it: a few from both of its ends.
    fn witnesses(&self) -> Vec<i64> {
        let ids = &self.ids;
        let end = ids.len().saturating_sub(EACH).max(EACH.min(ids.len()));
        [&ids[..EACH.min(ids.len())], &ids[end..]].concat()
    }
}

/// What the server says.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    /// The messages that stand for the topics, as they are now.
    pub messages: Vec<message::Message>,
    /// The topics that none of their messages are left in.
    pub left: HashSet<Topic>,
}

impl Absence {
    /// Look for these topics. If an `earlier` absence was not cleared up, it
    /// knows better which messages were in them.
    pub fn new(
        number: u64,
        topics: impl IntoIterator<Item = (Topic, Vec<i64>)>,
        earlier: Option<Self>,
    ) -> Self {
        let earlier = earlier.map(|it| it.known).unwrap_or_default();
        let mut known = Vec::new();
        for (topic, ids) in topics {
            let same = earlier.iter().filter(|it| it.topic == topic);
            let before: Vec<Vec<i64>> = same
                .map(|it| it.ids.clone())
                .filter(|ids| !ids.is_empty())
                .collect();
            let all = if before.is_empty() { vec![ids] } else { before };
            known.extend(all.into_iter().map(|ids| Known {
                asked: topic.clone(),
                topic: topic.clone(),
                ids,
            }));
        }
        Self {
            number,
            known,
            moves: Vec::new(),
        }
    }

    /// Ask the server, unless nothing is known that could have moved.
    pub fn ask(
        &self,
        client: Client,
    ) -> Option<impl Future<Output = Result<Answer, Error>> + use<>> {
        let known: Vec<Known> = self.known.clone();
        let ids: Vec<i64> = known.iter().flat_map(Known::witnesses).collect();
        (!ids.is_empty()).then_some(async move {
            let messages = api::message::by_ids(&client, &ids).await?;
            let mut left = HashSet::new();
            for Known { asked, ids, .. } in known {
                let Some(newest) = ids.last() else {
                    continue;
                };
                let there = messages.iter().filter(|it| ids.contains(&it.id));
                let is_there = |it| Topic::of(it).is_some_and(|topic| topic != asked);
                if there.clone().next().is_none() || !there.clone().all(is_there) {
                    continue;
                }
                let Topic { stream_id, name } = &asked;
                if !api::message::has_before(&client, *stream_id, name, *newest).await? {
                    left.insert(asked);
                }
            }
            Ok(Answer { messages, left })
        })
    }

    /// Take in messages that move meanwhile. Returns whether they were in the
    /// topic that is called this here: another can have its name by now.
    pub fn relocate(&mut self, relocation: &Relocation) -> bool {
        self.moves.push(relocation.clone());
        let same = self.known.iter_mut();
        let (moved, others): (Vec<_>, Vec<_>) = same
            .filter(|it| it.topic == relocation.from)
            .partition(|it| it.ids.iter().any(|id| relocation.ids.contains(id)));
        let is_known = !moved.is_empty() || others.is_empty();
        if relocation.is_whole {
            for known in moved {
                known.topic.clone_from(&relocation.to);
            }
        }
        is_known
    }

    /// The topics that are elsewhere now, which happened at once. Those that
    /// it is not certain of stay where they are, and so does what would get
    /// mixed up with them.
    pub fn moved(&self, answer: &Answer) -> Vec<Relocation> {
        let mut moves: Vec<Relocation> = Vec::new();
        let mut settled: HashSet<Topic> = HashSet::new();
        let mut uncertain: HashSet<Topic> = HashSet::new();
        for known in self.known.iter().filter(|it| !it.ids.is_empty()) {
            let from = &known.topic;
            match self.place(known, answer) {
                Some(to) if to == *from => {
                    settled.insert(from.clone());
                }
                Some(to) if answer.left.contains(&known.asked) => {
                    moves.push(Relocation {
                        ids: known.ids.clone(),
                        from: from.clone(),
                        to,
                        is_whole: true,
                        is_lost: false,
                    });
                }
                _ => {
                    uncertain.insert(from.clone());
                }
            }
        }
        // Two that have the same name here can be in two places.
        for one in &moves {
            let is_same = |it: &Relocation| it.from == one.from && it.to != one.to;
            if settled.contains(&one.from) || moves.iter().any(is_same) {
                uncertain.insert(one.from.clone());
            }
        }
        loop {
            let is_certain =
                |it: &Relocation| !uncertain.contains(&it.from) && !uncertain.contains(&it.to);
            let (certain, others): (Vec<_>, Vec<_>) = moves.into_iter().partition(is_certain);
            moves = certain;
            if others.is_empty() {
                return moves;
            }
            uncertain.extend(others.into_iter().map(|it| it.from));
        }
    }

    /// Where a topic is, if its messages agree.
    fn place(&self, known: &Known, answer: &Answer) -> Option<Topic> {
        let messages = answer.messages.iter();
        let mut places = HashSet::new();
        for message in messages.filter(|it| known.ids.contains(&it.id)) {
            // What happened last counts, whenever the answer was written.
            let moves = self.moves.iter();
            let mut moves = moves.filter(|it| it.ids.contains(&message.id));
            places.insert(match moves.next_back() {
                Some(moved) if moved.is_whole => moved.to.clone(),
                Some(_) => return None,
                None => Topic::of(message)?,
            });
        }
        let mut places = places.into_iter();
        places.next().filter(|_| places.next().is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    const BOATS: i64 = fixture::OPEN;

    fn at(id: i64, topic: &str) -> message::Message {
        fixture::message(id, 2, topic, 100, "")
    }

    fn absence() -> Absence {
        let topics = [
            (Topic::new(BOATS, "boats"), vec![1, 2, 3, 4, 5]),
            (Topic::new(BOATS, "tea"), vec![7]),
            (Topic::new(BOATS, "empty"), Vec::new()),
        ];
        Absence::new(1, topics, None)
    }

    /// These messages were found, and nothing is left in the topics `left`.
    fn answer(messages: Vec<message::Message>, left: &[&str]) -> Answer {
        let left = left.iter().map(|name| Topic::new(BOATS, *name));
        Answer {
            messages,
            left: left.collect(),
        }
    }

    fn names(moves: &[Relocation]) -> Vec<(&str, &str)> {
        moves
            .iter()
            .map(|it| (it.from.name.as_str(), it.to.name.as_str()))
            .collect()
    }

    #[test]
    fn both_ends_of_a_topic_say_where_it_is() {
        let ids: Vec<Vec<i64>> = absence().known.iter().map(Known::witnesses).collect();
        assert_eq!(ids, [vec![1, 2, 4, 5], vec![7], vec![]]);
    }

    #[test]
    fn a_topic_moved_if_all_of_its_messages_did() {
        let ships = || vec![at(1, "ships"), at(5, "ships"), at(7, "tea")];
        let moved = absence().moved(&answer(ships(), &["boats"]));
        assert_eq!(names(&moved), [("boats", "ships")]);
        assert!(moved[0].is_whole);
        // Others are left in it.
        assert!(absence().moved(&answer(ships(), &[])).is_empty());
        let split = vec![at(1, "boats"), at(5, "ships")];
        assert!(absence().moved(&answer(split, &["boats"])).is_empty());
        assert!(absence().moved(&Answer::default()).is_empty());
    }

    #[test]
    fn nothing_goes_where_it_would_be_mixed_up() {
        // What is written for the other topic is still under that name.
        let found = || vec![at(1, "tea"), at(5, "tea"), at(7, "boats")];
        assert!(absence().moved(&answer(found(), &["boats"])).is_empty());
        let both = absence().moved(&answer(found(), &["boats", "tea"]));
        assert_eq!(names(&both), [("boats", "tea"), ("tea", "boats")]);
    }

    fn renamed(ids: Vec<i64>, from: &str, to: &str) -> Relocation {
        Relocation {
            ids,
            from: Topic::new(BOATS, from),
            to: Topic::new(BOATS, to),
            is_whole: true,
            is_lost: false,
        }
    }

    #[test]
    fn an_answer_from_before_another_move_does_not_undo_it() {
        let mut absence = absence();
        assert!(absence.relocate(&renamed(vec![7], "tea", "coffee")));
        let old = answer(vec![at(7, "tea")], &[]);
        assert!(absence.moved(&old).is_empty());
    }

    #[test]
    fn a_new_topic_with_the_name_of_a_known_one_is_told_from_it() {
        let mut absence = absence();
        assert!(!absence.relocate(&renamed(vec![9], "tea", "coffee")));
        let moved = absence.moved(&answer(vec![at(7, "cocoa")], &["tea"]));
        assert_eq!(names(&moved), [("tea", "cocoa")]);
    }

    #[test]
    fn what_was_known_before_the_first_absence_counts_in_the_second() {
        let again = [(Topic::new(BOATS, "tea"), vec![9])];
        let again = Absence::new(2, again, Some(absence()));
        assert_eq!(again.known[0].ids, [7]);
    }
}
