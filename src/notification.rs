//! Notifications of new messages, and the count in the Dock.
//!
//! What gets here was sent just now, or was missed while there was no
//! connection. What was missed comes in one notification, however much it is.

pub mod decision;
pub mod delivery;
pub mod setting;
pub mod target;

use std::time::Duration;

use canard_model::message;
use canard_model::place::Place;
use ui::runtime::Task;

use crate::app::chat::content;
use crate::app::stream;
use crate::org::{self, Org};
use decision::{Arrival, Outcome, Post};
use delivery::{Delivery, Notice};
use setting::Settings;
use target::Target;

/// How old a message is that was missed, in seconds. The clocks of the server
/// and of this computer are never quite the same.
const LATE: i64 = 120;

/// How many characters of a message are shown. Systems cut it shorter.
const LENGTH: usize = 300;

/// What happens to notifications.
#[derive(Debug, Clone)]
pub enum Message {
    /// Something was chosen in the settings.
    Change(setting::Change),
    /// The system says something.
    Delivery(delivery::Event),
    /// What was missed in an organization is all there.
    SumUp(org::Id),
}

/// A message that may be worth a notification.
#[derive(Debug, Clone)]
pub struct News {
    pub id: i64,
    pub place: Place,
    pub post: Post,
    /// Who wrote what. It is not known of what was missed.
    pub text: Option<Text>,
}

/// Who wrote something, and what, in the Markdown of Zulip.
#[derive(Clone)]
pub struct Text {
    author: String,
    content: String,
}

/// What people write is not for logs.
impl std::fmt::Debug for Text {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Text")
    }
}

/// What is chosen, and what is shown at the moment.
pub struct State {
    pub settings: Settings,
    pub delivery: Delivery,
    shown: Vec<Shown>,
    missed: Vec<Missed>,
    count: usize,
}

/// A notification that the system has.
struct Shown {
    key: String,
    org: org::Id,
    /// The messages it is about. It goes once all of them are read.
    ids: Vec<i64>,
}

/// What was missed in an organization, and is not told of yet.
struct Missed {
    org: org::Id,
    ids: Vec<i64>,
}

impl News {
    /// What is new in a message that came at the time `now`. `me` is the
    /// signed-in person.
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

    /// What is new in a message that the server lists as unread when it is
    /// connected to. `last` is the newest that was heard of before.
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

impl State {
    /// Start with what was chosen. The person is not asked for anything yet.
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

    /// React to a message. Returns what is to be opened after a click.
    pub fn update(&mut self, message: Message, orgs: &[Org]) -> Option<Target> {
        match message {
            Message::Change(change) => {
                self.settings.change(change);
                match change {
                    setting::Change::On(true) => self.delivery.ask(),
                    // What was shown says more than is wanted now.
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
            Message::SumUp(id) => {
                let position = self.missed.iter().position(|missed| missed.org == id);
                let missed = position.map(|position| self.missed.swap_remove(position));
                let org = orgs.iter().find(|org| org.id == id);
                if let Some((missed, org)) = missed.zip(org) {
                    self.sum_up(missed, org);
                }
            }
        }
        None
    }

    /// Tell of a message, if it is worth it. The names of organizations are
    /// shown if there are `several`.
    pub fn hear(&mut self, news: News, org: &Org, several: bool) -> Task<Message> {
        if !self.settings.is_on {
            return Task::none();
        }
        match decision::decide(news.post, org.wishes(&news.place)) {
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
                        subtitle: whereabouts(&news.place, org, several),
                        body: words(&text.content, org).unwrap_or(notice.body),
                        ..notice
                    },
                    None => notice,
                };
                self.show(notice, org.id, vec![news.id]);
                Task::none()
            }
            Outcome::Summary => {
                // More of them are on their way.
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
                Task::perform(tokio::time::sleep(MOMENT), move |()| Message::SumUp(id))
            }
        }
    }

    /// Take back what was read, and count what was not.
    pub fn settle(&mut self, orgs: &[Org]) {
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

    fn sum_up(&mut self, missed: Missed, org: &Org) {
        let target = Target::organization(&org.account).key();
        // The one that is shown takes these in.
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

    /// Take back all but those.
    fn keep(&mut self, is_kept: impl Fn(&Shown) -> bool) {
        let gone = self.shown.extract_if(.., |shown| !is_kept(shown));
        let gone: Vec<String> = gone.map(|shown| shown.key).collect();
        self.delivery.withdraw(&gone);
    }
}

/// Where a message is, unless its author says that.
fn whereabouts(place: &Place, org: &Org, several: bool) -> Option<String> {
    let place = match place {
        Place::Topic { stream_id, topic } => {
            let channel = org.streams.iter().find(|stream| stream.id == *stream_id);
            Some(match channel {
                Some(channel) => stream::path(&channel.name, '>', topic),
                None => stream::topic_name(topic).to_owned(),
            })
        }
        Place::Direct(people) => org.partner(people).is_none().then(|| org.title(people)),
    };
    let organization = several.then(|| org.name().to_owned());
    let parts: Vec<String> = organization.into_iter().chain(place).collect();
    (!parts.is_empty()).then(|| parts.join(" \u{2022} "))
}

/// The plain words of a message, if it has any.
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
