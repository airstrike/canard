//! A builder for the messages of a seeded conversation, written like a script.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::organization::{Emoji, Organization, Place, Reaction, hash_encode, message, now};

/// Messages in one conversation, in order.
pub struct Talk {
    place: Setting,
    /// How long ago it starts, in seconds.
    ago: i64,
    lines: Vec<Line>,
    client: &'static str,
    is_unread: bool,
}

enum Setting {
    Topic(&'static str, &'static str),
    Direct(&'static [&'static str]),
}

struct Line {
    sender: &'static str,
    /// Seconds since the start of the conversation.
    at: i64,
    words: String,
    client: &'static str,
    /// The index of the line that this one replies to.
    answers: Option<usize>,
    reactions: Vec<(&'static str, &'static [&'static str])>,
    is_edited: bool,
    is_unread: bool,
    is_starred: bool,
}

/// A conversation in a topic, which started this long ago.
pub fn topic(channel: &'static str, topic: &'static str, days: i64, minutes: i64) -> Talk {
    Talk::new(Setting::Topic(channel, topic), days, minutes)
}

/// A direct conversation, which started this long ago.
pub fn direct(people: &'static [&'static str], days: i64, minutes: i64) -> Talk {
    Talk::new(Setting::Direct(people), days, minutes)
}

impl Talk {
    fn new(place: Setting, days: i64, minutes: i64) -> Self {
        Self {
            place,
            ago: days * 86_400 + minutes * 60,
            lines: Vec::new(),
            client: "website",
            is_unread: false,
        }
    }

    /// Add a message, `after` minutes after the previous one.
    pub fn say(mut self, sender: &'static str, after: i64, words: impl Into<String>) -> Self {
        let at = self.lines.last().map_or(0, |last| last.at) + after * 60;
        self.lines.push(Line {
            sender,
            at,
            words: words.into(),
            client: self.client,
            answers: None,
            reactions: Vec::new(),
            is_edited: false,
            is_unread: self.is_unread,
            is_starred: false,
        });
        self
    }

    /// Reply to the message `back` lines before this one, with a quote.
    pub fn reply(
        mut self,
        back: usize,
        sender: &'static str,
        after: i64,
        words: impl Into<String>,
    ) -> Self {
        let answers = self.lines.len().checked_sub(back);
        self = self.say(sender, after, words);
        self.with(|line| line.answers = answers)
    }

    /// Add a reaction to the last message.
    pub fn react(self, emoji: &'static str, people: &'static [&'static str]) -> Self {
        self.with(|line| line.reactions.push((emoji, people)))
    }

    /// Mark the last message as edited.
    pub fn edited(self) -> Self {
        self.with(|line| line.is_edited = true)
    }

    /// Star the last message for the first person in the organization.
    pub fn starred(self) -> Self {
        self.with(|line| line.is_starred = true)
    }

    /// Set the client that sends the following messages.
    pub fn client(mut self, name: &'static str) -> Self {
        self.client = name;
        self
    }

    /// Leave the following messages unread.
    pub fn unread(mut self) -> Self {
        self.is_unread = true;
        self
    }

    fn with(mut self, change: impl FnOnce(&mut Line)) -> Self {
        if let Some(line) = self.lines.last_mut() {
            change(line);
        }
        self
    }

    /// Merge the conversations into one history by time, and number the
    /// messages.
    pub fn arrange(
        talks: Vec<Self>,
        organization: &Organization,
    ) -> BTreeMap<i64, message::Message> {
        let now = now();
        let mut order: Vec<(i64, usize, usize)> = talks
            .iter()
            .enumerate()
            .flat_map(|(index, talk)| {
                talk.lines
                    .iter()
                    .enumerate()
                    .map(move |(line, said)| ((now - talk.ago + said.at).min(now), index, line))
            })
            .collect();
        order.sort_unstable();

        let mut ids = BTreeMap::new();
        let places = order.iter().enumerate();
        for (position, (_, talk, line)) in places {
            ids.insert((*talk, *line), 40_000 + 3 * position as i64);
        }
        order
            .into_iter()
            .map(|(timestamp, index, position)| {
                let talk = &talks[index];
                let line = &talk.lines[position];
                let id = ids[&(index, position)];
                let content = match line.answers {
                    Some(answered) => quote(
                        &talk.lines[answered],
                        &talk.place,
                        ids[&(index, answered)],
                        &line.words,
                        organization,
                    ),
                    None => line.words.clone(),
                };
                let sender = find(organization, line.sender);
                let place = match talk.place {
                    Setting::Topic(channel, topic) => Place::Channel {
                        id: organization
                            .channel_like(&json!(channel))
                            .unwrap_or_else(|| panic!("no channel is called {channel}"))
                            .id,
                        topic: topic.to_string(),
                    },
                    Setting::Direct(people) => {
                        Place::direct(people.iter().map(|name| find(organization, name)))
                    }
                };
                let everyone = organization.people.iter().map(|person| person.id);
                let unread: BTreeSet<_> = everyone
                    .filter(|person| line.is_unread && *person != sender)
                    .collect();
                let starred = organization.people.first().map(|person| person.id);
                let message = message::Message {
                    id,
                    sender,
                    place,
                    content,
                    client: line.client,
                    timestamp,
                    edited: line.is_edited.then_some((timestamp + 95).min(now)),
                    moves: Vec::new(),
                    reactions: line
                        .reactions
                        .iter()
                        .flat_map(|(emoji, people)| people.iter().map(move |name| (emoji, name)))
                        .map(|(emoji, name)| Reaction {
                            person: find(organization, name),
                            emoji: Emoji::named(emoji)
                                .unwrap_or_else(|| panic!("no emoji is called {emoji}")),
                        })
                        .collect(),
                    unread,
                    starred: starred.filter(|_| line.is_starred).into_iter().collect(),
                };
                (id, message)
            })
            .collect()
    }
}

/// Quote a message in the way that Zulip's own apps do.
fn quote(
    answered: &Line,
    place: &Setting,
    id: i64,
    words: &str,
    organization: &Organization,
) -> String {
    let sender = find(organization, answered.sender);
    let name = organization.person(sender).map_or("", |person| person.name);
    let narrow = match place {
        Setting::Topic(channel, topic) => {
            let id = organization
                .channel_like(&json!(channel))
                .map_or(0, |channel| channel.id);
            format!("channel/{id}-{channel}/topic/{}", hash_encode(topic))
        }
        Setting::Direct(_) => format!("dm/{sender}"),
    };
    // A quote that contains a fence needs a longer one.
    let fence = if answered.words.contains("```") {
        "````"
    } else {
        "```"
    };
    format!(
        "@_**{name}|{sender}** [said]({}/#narrow/{narrow}/near/{id}):\n\
         {fence}quote\n{}\n{fence}\n\n{words}",
        organization.url, answered.words
    )
}

fn find(organization: &Organization, name: &str) -> i64 {
    organization
        .person_like(&json!(name))
        .unwrap_or_else(|| panic!("nobody is called {name}"))
}
