//! The list of topics to choose from when writing in an unrolled channel.

use std::cmp::Reverse;

use canard_client::api;
use canard_model::topic::Topic;
use ui::component::destination::{Choice, Kind, Row};

use crate::app::chat::open;
use crate::app::stream::{self, Shape};

/// The widget id of the search field.
pub const FIELD: &str = "message topic";
/// How many topics the list shows at most. The others are found by searching.
const MOST: usize = 50;
/// The longest topic name that Zulip does not cut.
const MAX_NAME: usize = 60;

/// The state of the topic search.
#[derive(Debug, Default)]
pub struct Search {
    query: String,
    /// The topic that was reached with the arrow keys, if they were used.
    pub reached: Option<String>,
}

impl Search {
    pub fn new(query: String) -> Self {
        Self {
            query,
            reached: None,
        }
    }
}

/// The list of topics for a message, filtered by the search. `current` is the
/// topic chosen so far.
pub fn view<'a>(
    open: open::Channel<'a>,
    search: &'a Search,
    current: Option<&str>,
) -> Choice<'a, super::Message> {
    let unnamed = match open.shape {
        Shape::Unrolled { unnamed } => unnamed,
        _ => None,
    };
    let mut topics: Vec<&Topic> = open.topics.iter().collect();
    topics.sort_by_key(|topic| Reverse(topic.max_id));
    let named = topics.iter().map(|topic| topic.name.as_str());
    let named = named.filter(|name| !api::message::is_unnamed(name) && Some(*name) != unnamed);
    let names: Vec<&'a str> = unnamed.into_iter().chain(named).collect();

    let sought = search.query.trim().to_lowercase();
    let title = |name: &str| stream::topic_name(name).to_lowercase();
    let is_known = names.iter().any(|name| title(name) == sought);
    // A name that stands for "no topic" is not offered as a new topic, since
    // the channel may not allow messages without one.
    let is_new = !is_known && !api::message::is_unnamed(&sought);
    let new = is_new.then(|| {
        search
            .query
            .trim()
            .chars()
            .take(MAX_NAME)
            .collect::<String>()
    });
    let found = names.iter().filter(|name| title(name).contains(&sought));
    let found = found.take(MOST).map(|name| {
        let kind = if Some(*name) == current {
            Kind::Current
        } else {
            Kind::Topic
        };
        (kind, (*name).to_owned())
    });
    let found: Vec<(Kind, String)> = found.chain(new.map(|name| (Kind::New, name))).collect();

    let at = |sought: &str| found.iter().position(|(_, name)| name == sought);
    let reached = search.reached.as_deref().and_then(at);
    let current = current.filter(|_| sought.is_empty()).and_then(at);
    let rows = found
        .iter()
        .enumerate()
        .map(|(position, (kind, name))| Row {
            kind: *kind,
            name: stream::topic_name(name).to_owned().into(),
            on_reach: super::Message::ReachTopic {
                topic: name.clone(),
                position,
            },
            on_choose: super::Message::TopicChosen(name.clone()),
        });
    Choice {
        name: FIELD,
        query: &search.query,
        on_query: super::Message::FindTopic,
        active: reached.or(current).unwrap_or(0),
        count: names.len().clamp(1, MOST),
        rows: rows.collect(),
    }
}
