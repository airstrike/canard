//! Notifications for new messages, and the badge with the unread count on the
//! Dock icon.
//!
//! A message that was just sent gets its own notification. All messages that
//! were sent while the app had no connection are summed up in one notification
//! per organization.

pub mod decision;
pub mod delivery;
pub mod setting;
pub mod target;

use std::time::Duration;

use canard_model::message;
use canard_model::place::Place;
use ui::runtime::Task;

use crate::org::{self, Org};
use crate::panes::chat::content;
use crate::panes::sidebar;
use decision::{Arrival, Outcome, Post};
use delivery::{Delivery, Notice};
use setting::Settings;
use target::Target;

/// A message that is older than this when it arrives counts as missed, in
/// seconds. It leaves room for a difference between the clocks of the server
/// and this computer.
const LATE: i64 = 120;

/// The most characters of a message that are shown. Systems shorten it further.
const LENGTH: usize = 300;

/// A message about notifications.
#[derive(Debug, Clone)]
pub enum Message {
    /// A setting was changed.
    Change(setting::Change),
    /// The system reported something.
    Delivery(delivery::Event),
    /// Show the notification for the missed messages of an organization.
    Summarize(org::Id),
}

/// The settings for notifications, and the notifications that are shown.
pub struct State {
    pub settings: Settings,
    pub delivery: Delivery,
    shown: Vec<Shown>,
    missed: Vec<Missed>,
    count: usize,
}

impl State {
    /// Load the settings. This doesn't ask the user for permission to show
    /// notifications.
    pub fn start() -> (Self, Task<Message>) {
        let (delivery, events) = Delivery::start();
        let state = Self {
            settings: Settings::load(),
            delivery,
            shown: Vec::new(),
            missed: Vec::new(),
            count: 0,
        };
        (state, events.map(Message::Delivery))
    }

    /// Handle a message. Returns what to open if a notification was clicked.
    pub fn update(&mut self, message: Message, orgs: &[Org]) -> Option<Target> {
        match message {
            Message::Change(change) => {
                self.settings.change(change);
                match change {
                    setting::Change::On(true) => self.delivery.ask(),
                    // Remove the notifications, because they may show more than
                    // the user wants.
                    setting::Change::On(false) | setting::Change::Text(false) => {
                        self.missed.clear();
                        self.keep(|_| false);
                    }
                    _ => {}
                }
            }
            Message::Delivery(delivery::Event::Checked(result)) => self.delivery.check(result),
            Message::Delivery(delivery::Event::Opened(key)) => {
                self.keep(|shown| shown.key != key);
                return Target::parse(&key);
            }
            Message::Summarize(id) => {
                let position = self.missed.iter().position(|missed| missed.org == id);
                let missed = position.map(|position| self.missed.swap_remove(position));
                let org = orgs.iter().find(|org| org.id == id);
                if let Some((missed, org)) = missed.zip(org) {
                    self.summarize(missed, org);
                }
            }
        }
        None
    }

    /// Show a notification for a message, if the settings ask for one. With
    /// `several` organizations, it includes the name of the organization.
    pub fn receive(&mut self, news: News, org: &Org, several: bool) -> Task<Message> {
        if !self.settings.is_on {
            return Task::none();
        }
        match decision::decide(news.post, org.rules(&news.place)) {
            Outcome::Silence => Task::none(),
            Outcome::Notice => {
                let conversation = Target::conversation(&org.account, &news.place);
                let group = conversation.key();
                let notice = Notice {
                    key: conversation.message(news.id).key(),
                    group,
                    has_sound: self.settings.has_sound,
                    title: org.name().to_owned(),
                    subtitle: None,
                    body: "New message".to_owned(),
                };
                let notice = match news.text.filter(|_| self.settings.shows_text) {
                    Some(text) => Notice {
                        title: text.author,
                        subtitle: location(&news.place, org, several),
                        body: words(&text.content, org).unwrap_or(notice.body),
                        ..notice
                    },
                    None => notice,
                };
                self.show(notice, org.id, vec![news.id]);
                Task::none()
            }
            Outcome::Summary => {
                // Wait for more missed messages, which arrive right after each
                // other.
                const MOMENT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 1_000 });

                let id = org.id;
                if let Some(missed) = self.missed.iter_mut().find(|missed| missed.org == id) {
                    missed.ids.push(news.id);
                    return Task::none();
                }
                self.missed.push(Missed {
                    org: id,
                    ids: vec![news.id],
                });
                Task::perform(tokio::time::sleep(MOMENT), move |()| Message::Summarize(id))
            }
        }
    }

    /// Withdraw the notifications whose messages were read, and update the
    /// count on the Dock icon.
    pub fn refresh(&mut self, orgs: &[Org]) {
        self.keep(|shown| {
            let org = orgs.iter().find(|org| org.id == shown.org);
            org.is_some_and(|org| shown.ids.iter().any(|id| org.unread.is_unread(*id)))
        });
        let count = if self.settings.has_badge {
            orgs.iter().map(Org::personal).sum()
        } else {
            0
        };
        if count != self.count {
            self.count = count;
            self.delivery.count(count);
        }
    }

    fn summarize(&mut self, missed: Missed, org: &Org) {
        let target = Target::organization(&org.account).key();
        // If a notification for missed messages is already shown, the new one
        // replaces it and includes its messages.
        let earlier = self.shown.iter().find(|shown| shown.key == target);
        let earlier = earlier.map_or(&[][..], |shown| &shown.ids);
        let ids = earlier.iter().chain(&missed.ids).copied();
        let ids: Vec<i64> = ids.filter(|id| org.unread.is_unread(*id)).collect();
        let body = match ids.len() {
            0 => return,
            1 => "1 new message".to_owned(),
            count => format!("{count} new messages"),
        };
        let notice = Notice {
            key: target.clone(),
            group: target,
            title: org.name().to_owned(),
            subtitle: None,
            body,
            has_sound: self.settings.has_sound,
        };
        self.show(notice, org.id, ids);
    }

    fn show(&mut self, notice: Notice, org: org::Id, ids: Vec<i64>) {
        self.shown.retain(|shown| shown.key != notice.key);
        self.shown.push(Shown {
            key: notice.key.clone(),
            org,
            ids,
        });
        self.delivery.show(notice);
    }

    /// Withdraw all notifications except those for which `is_kept` returns
    /// true.
    fn keep(&mut self, is_kept: impl Fn(&Shown) -> bool) {
        let removed = self.shown.extract_if(.., |shown| !is_kept(shown));
        let removed: Vec<String> = removed.map(|shown| shown.key).collect();
        self.delivery.withdraw(&removed);
    }
}

/// The organization and conversation of a message, for the subtitle. A direct
/// conversation with one person is left out, because the sender's name is the
/// title.
fn location(place: &Place, org: &Org, several: bool) -> Option<String> {
    let place = match place {
        Place::Topic { stream_id, topic } => {
            let topic = org.spelled(*stream_id, topic);
            let channel = org.streams.iter().find(|stream| stream.id == *stream_id);
            Some(match channel {
                Some(channel) => sidebar::path(&channel.name, '>', topic),
                None => sidebar::topic_name(topic).to_owned(),
            })
        }
        Place::Direct(people) => org.partner(people).is_none().then(|| org.title(people)),
    };
    let organization = several.then(|| org.name().to_owned());
    let parts: Vec<String> = organization.into_iter().chain(place).collect();
    (!parts.is_empty()).then(|| parts.join(" \u{2022} "))
}

/// The start of a message as plain text. `None` if it has no text.
fn words(content: &str, org: &Org) -> Option<String> {
    let words = content::snippet(content, &org.emoji.catalog.standard);
    let is_long = words.chars().nth(LENGTH).is_some();
    let words = if is_long {
        let start: String = words.chars().take(LENGTH).collect();
        format!("{}\u{2026}", start.trim_end())
    } else {
        words
    };
    (!words.is_empty()).then_some(words)
}

/// A message that may get a notification.
#[derive(Debug, Clone)]
pub struct News {
    pub id: i64,
    pub place: Place,
    pub post: Post,
    /// The sender and content. `None` for messages that were missed.
    pub text: Option<Text>,
}

impl News {
    /// For a message that arrived at the time `now`. `me` is the id of the
    /// signed-in user.
    pub fn arrived(message: &message::Message, me: i64, now: i64) -> Option<Self> {
        let has = |name: &str| message.flags.iter().any(|flag| flag == name);
        let is_everyone = |flag: &String| flag.ends_with("wildcard_mentioned");
        let mention = if has("mentioned") {
            decision::Mention::Person
        } else if message.flags.iter().any(is_everyone) {
            decision::Mention::Everyone
        } else {
            decision::Mention::Nobody
        };
        Some(Self {
            id: message.id,
            place: message.place()?,
            post: Post {
                is_own: message.sender_id == me,
                is_read: has("read"),
                is_in_view: false,
                mention,
                arrival: if now.saturating_sub(message.timestamp) > LATE {
                    Arrival::Missed
                } else {
                    Arrival::New
                },
            },
            text: Some(Text {
                author: message.sender_full_name.clone(),
                content: message.content.clone(),
            }),
        })
    }

    /// For a message that is in the server's list of unread messages after
    /// connecting. `last` is the id of the newest message that the app received
    /// before that.
    pub fn listed(id: i64, place: Place, is_mention: bool, last: Option<i64>) -> Self {
        Self {
            id,
            place,
            post: Post {
                is_own: false,
                is_read: false,
                is_in_view: false,
                mention: if is_mention {
                    decision::Mention::Person
                } else {
                    decision::Mention::Nobody
                },
                arrival: if last.is_some_and(|last| id > last) {
                    Arrival::Missed
                } else {
                    Arrival::History
                },
            },
            text: None,
        }
    }
}

/// The sender and content of a message, in Zulip's Markdown.
#[derive(Clone)]
pub struct Text {
    author: String,
    content: String,
}

/// The content of messages must not appear in logs.
impl std::fmt::Debug for Text {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Text")
    }
}

/// A notification that the system shows.
struct Shown {
    key: String,
    org: org::Id,
    /// The messages it is for. It is withdrawn when all of them are read.
    ids: Vec<i64>,
}

/// The missed messages of an organization that have no notification yet.
struct Missed {
    org: org::Id,
    ids: Vec<i64>,
}
