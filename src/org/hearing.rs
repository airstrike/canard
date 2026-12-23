//! What the signed-in person wants to be notified of, in an organization and
//! in its channels.
//!
//! Most of it is a setting of Zulip, which other clients know as well. Two
//! choices are not, and are kept on this computer: to be notified of nothing,
//! and to have a channel do what the whole organization does after it did
//! something else. The server takes no way back to that.

use std::collections::{BTreeMap, HashMap};

use canard_client::error::Error;
use canard_client::event_queue::setting::{Name, Settings};
use canard_client::event_queue::unread;
use canard_client::{Client, api};
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use serde::{Deserialize, Serialize};
use ui::runtime::Task;

use super::{Org, kept};
use crate::app::chat::Place;
use crate::notification::decision::Wishes;
use crate::session::Account;

/// Which messages in channels are worth a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Every one.
    All,
    /// Those that mention the person.
    Mentions,
    /// None at all.
    Nothing,
}

impl From<bool> for Level {
    /// What a setting of Zulip comes to.
    fn from(notifies_all: bool) -> Self {
        if notifies_all {
            Self::All
        } else {
            Self::Mentions
        }
    }
}

/// What the person chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// To hear nothing of the whole organization, or to hear of it again.
    Mute(bool),
    /// What goes for all channels.
    Level(Level),
    /// What goes for one channel. `None` is what goes for all.
    LevelOf(i64, Option<Level>),
    /// A setting that is on or off.
    Setting(Name, bool),
}

/// What the server is asked to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Subject {
    /// A setting for the whole organization.
    Setting(Name),
    /// Whether every message in a channel is worth a notification.
    Channel(i64),
}

/// What the server said to a choice.
#[derive(Debug, Clone)]
pub struct Answer {
    subject: Subject,
    result: Result<(), Error>,
}

/// What was chosen, and what is on its way to the server.
#[derive(Default)]
pub struct State {
    /// The settings that the server has. Without a connection there are none.
    settings: Settings,
    /// What the server does not know.
    pub local: Local,
    pending: HashMap<Subject, Pending>,
    /// What of it is on disk.
    saved: Local,
}

/// The choices that are kept on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    /// Whether the whole organization is muted.
    pub is_muted: bool,
    /// What goes for all channels, if that is not what the server has.
    all: Option<Kept>,
    channels: BTreeMap<i64, Kept>,
}

/// A choice in place of a setting of the server. It holds for as long as the
/// server has the value it had then: another value was chosen later, with
/// another client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    choice: Choice,
    beside: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Choice {
    Nothing,
    /// What goes for the whole organization.
    Default,
}

/// A choice that the server has not answered yet. What is chosen meanwhile
/// waits, so that the server gets one after the other.
struct Pending {
    sent: bool,
    wanted: bool,
    /// What the server has, as far as it said.
    known: Option<bool>,
    /// Whether the server said so since it was asked.
    is_heard: bool,
    /// What was kept here before.
    kept: Option<Kept>,
}

impl State {
    /// Start with what was chosen on this computer.
    pub fn load(account: &Account) -> Self {
        let local: Local = kept::load(kept::HEARING, account).unwrap_or_default();
        Self {
            saved: local.clone(),
            local,
            ..Self::default()
        }
    }

    /// Start over with what the server says at the start of a connection.
    pub fn reset(&mut self, settings: Settings) {
        self.pending.clear();
        self.settings = settings;
    }

    /// One of the settings, if the server has it.
    pub fn get(&self, name: Name) -> Option<bool> {
        self.settings.get(name)
    }

    /// What goes for the channels that have no choice of their own. `None` if
    /// the server has no setting for it.
    pub fn level(&self) -> Option<Level> {
        let value = self.settings.get(Name::AllMessages)?;
        let kept = self.local.all.filter(|it| it.beside == Some(value));
        Some(match kept {
            Some(_) => Level::Nothing,
            None => value.into(),
        })
    }

    /// What was chosen for a channel itself. `None` is what goes for all.
    pub fn level_of(&self, stream: &Stream) -> Option<Level> {
        let kept = self.local.channels.get(&stream.id);
        match kept.filter(|it| it.beside == stream.notifies_all) {
            Some(Kept {
                choice: Choice::Nothing,
                ..
            }) => Some(Level::Nothing),
            Some(_) => None,
            None => stream.notifies_all.map(Level::from),
        }
    }

    fn keep(&mut self, subject: Subject, kept: Option<Kept>) {
        match (subject, kept) {
            (Subject::Setting(Name::AllMessages), kept) => self.local.all = kept,
            (Subject::Setting(_), _) => {}
            (Subject::Channel(id), Some(kept)) => {
                self.local.channels.insert(id, kept);
            }
            (Subject::Channel(id), None) => {
                self.local.channels.remove(&id);
            }
        }
    }

    fn kept(&self, subject: Subject) -> Option<Kept> {
        match subject {
            Subject::Setting(Name::AllMessages) => self.local.all,
            Subject::Setting(_) => None,
            Subject::Channel(id) => self.local.channels.get(&id).copied(),
        }
    }
}

impl Org {
    /// What the person wants to be notified of in a conversation.
    pub fn wishes(&self, place: &unread::Place) -> Wishes {
        let is_on = |name| self.hearing.get(name).unwrap_or(true);
        let topic = match place {
            unread::Place::Topic { stream_id, topic } => {
                Some((*stream_id, Place::topic(*stream_id, topic)))
            }
            unread::Place::Direct(_) => None,
        };
        let channel = topic
            .as_ref()
            .and_then(|(id, _)| self.streams.iter().find(|stream| stream.id == *id));
        let level = channel.and_then(|stream| self.hearing.level_of(stream));
        let everyone = channel.and_then(|stream| stream.notifies_mentions_of_all);
        Wishes {
            is_direct: topic.is_none(),
            is_muted: self.hearing.local.is_muted
                || topic
                    .as_ref()
                    .is_some_and(|(_, topic)| self.is_muted(topic)),
            is_followed: topic
                .is_some_and(|(_, topic)| self.chosen(&topic) == Visibility::Followed),
            level: level.or(self.hearing.level()).unwrap_or(Level::Mentions),
            wants_personal: is_on(Name::Personal),
            wants_everyone: everyone.unwrap_or_else(|| is_on(Name::MentionsOfAll)),
            wants_followed: is_on(Name::FollowedTopics),
        }
    }

    /// Start over with what the server says at the start of a connection.
    pub fn reset_hearing(&mut self, settings: Settings) {
        self.hearing.reset(settings);
        self.settle(Subject::Setting(Name::AllMessages));
        let ids: Vec<_> = self.streams.iter().map(|stream| stream.id).collect();
        for id in ids {
            self.settle(Subject::Channel(id));
        }
        self.save_choices();
    }

    /// Do what the person chose. It shows at once.
    pub fn grant(&mut self, wish: Wish) -> Task<Answer> {
        let asked = match wish {
            Wish::Mute(is_muted) => {
                self.hearing.local.is_muted = is_muted;
                Task::none()
            }
            Wish::Level(level) => self.choose_for(Subject::Setting(Name::AllMessages), Some(level)),
            Wish::LevelOf(id, level) => self.choose_for(Subject::Channel(id), level),
            Wish::Setting(name, value) => self.ask(Subject::Setting(name), value, None),
        };
        self.save_choices();
        asked
    }

    fn choose_for(&mut self, subject: Subject, level: Option<Level>) -> Task<Answer> {
        let now = self.value(subject);
        let (kept, wanted) = match level {
            Some(Level::All) => (None, Some(true)),
            Some(Level::Mentions) => (None, Some(false)),
            Some(Level::Nothing) => (Some(Choice::Nothing), now),
            None if now.is_none() => (None, None),
            // Other clients do the same for now, as Zulip's own does.
            None => {
                let all = self.hearing.get(Name::AllMessages);
                (Some(Choice::Default), Some(all.unwrap_or_default()))
            }
        };
        let before = self.hearing.kept(subject);
        let kept = kept.map(|choice| Kept {
            choice,
            beside: wanted,
        });
        self.hearing.keep(subject, kept);
        match wanted.filter(|_| wanted != now) {
            Some(value) => self.ask(subject, value, before),
            None => Task::none(),
        }
    }

    /// Drop what was kept in place of another value than the server has now,
    /// so that it does not come back with that value.
    fn settle(&mut self, subject: Subject) {
        let value = self.value(subject);
        if self
            .hearing
            .kept(subject)
            .is_some_and(|it| it.beside != value)
        {
            self.hearing.keep(subject, None);
        }
    }

    fn save_choices(&mut self) {
        if self.hearing.local != self.hearing.saved {
            kept::save(kept::HEARING, &self.account, &self.hearing.local);
            self.hearing.saved.clone_from(&self.hearing.local);
        }
    }

    /// Have the server take a value, which shows at once. If it refuses, what
    /// was `kept` before comes back.
    fn ask(&mut self, subject: Subject, value: bool, kept: Option<Kept>) -> Task<Answer> {
        let known = self.value(subject);
        self.show_value(subject, Some(value));
        if let Some(pending) = self.hearing.pending.get_mut(&subject) {
            pending.wanted = value;
            return Task::none();
        }
        self.send_value(subject, value, known, kept)
    }

    /// Go on once the server has answered a choice.
    pub fn finish_choice(&mut self, Answer { subject, result }: Answer) -> Task<Answer> {
        let Some(pending) = self.hearing.pending.remove(&subject) else {
            return Task::none();
        };
        let Pending {
            sent,
            wanted,
            known,
            is_heard,
            kept,
        } = pending;
        match result {
            Ok(()) if wanted != sent => {
                let kept = self.hearing.kept(subject);
                return self.send_value(subject, wanted, Some(sent), kept);
            }
            Ok(()) => self.show_value(subject, if is_heard { known } else { Some(sent) }),
            Err(error) => {
                tracing::warn!("Failed to change what is notified of: {error}");
                let kept = match self.hearing.kept(subject) {
                    // The server was not asked for this one.
                    Some(it) if it.choice == Choice::Nothing => Some(Kept {
                        beside: known,
                        ..it
                    }),
                    _ => kept,
                };
                self.hearing.keep(subject, kept);
                self.show_value(subject, known);
            }
        }
        self.settle(subject);
        self.save_choices();
        self.persist();
        Task::none()
    }

    /// Take in that a setting has another value now.
    pub fn hear_setting(&mut self, name: Name, value: bool) {
        self.hear_value(Subject::Setting(name), Some(value));
    }

    /// Take in that a channel has another value now.
    pub fn hear_level_of(&mut self, id: i64, value: Option<bool>) {
        self.hear_value(Subject::Channel(id), value);
    }

    fn hear_value(&mut self, subject: Subject, value: Option<bool>) {
        match self.hearing.pending.get_mut(&subject) {
            Some(pending) => {
                pending.known = value;
                pending.is_heard = true;
            }
            None => {
                self.show_value(subject, value);
                self.settle(subject);
                self.save_choices();
            }
        }
    }

    fn send_value(
        &mut self,
        subject: Subject,
        value: bool,
        known: Option<bool>,
        kept: Option<Kept>,
    ) -> Task<Answer> {
        let pending = Pending {
            sent: value,
            wanted: value,
            known,
            is_heard: false,
            kept,
        };
        self.hearing.pending.insert(subject, pending);
        let request = request(self.client.clone(), subject, value);
        Task::perform(request, move |result| Answer { subject, result })
    }

    fn value(&self, subject: Subject) -> Option<bool> {
        match subject {
            Subject::Setting(name) => self.hearing.settings.get(name),
            Subject::Channel(id) => {
                let stream = self.streams.iter().find(|stream| stream.id == id);
                stream.and_then(|stream| stream.notifies_all)
            }
        }
    }

    fn show_value(&mut self, subject: Subject, value: Option<bool>) {
        match subject {
            Subject::Setting(name) => {
                if let Some(value) = value {
                    self.hearing.settings.set(name, value);
                }
            }
            Subject::Channel(id) => {
                for stream in self.streams.iter_mut().filter(|it| it.id == id) {
                    stream.notifies_all = value;
                }
            }
        }
    }
}

async fn request(client: Client, subject: Subject, value: bool) -> Result<(), Error> {
    match subject {
        Subject::Setting(name) => api::setting::set(&client, name, value).await,
        Subject::Channel(id) => api::stream::notify_all(&client, id, value).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, OPEN};
    use canard_client::event_queue::{Event, channel};
    use ui::testing;

    fn org() -> Org {
        let mut org = fixture::org();
        let settings = [
            (Name::AllMessages, false),
            (Name::MentionsOfAll, true),
            (Name::MobilePush, true),
        ];
        org.hearing.reset(settings.into_iter().collect());
        org
    }

    fn level(org: &Org) -> Option<Level> {
        let stream = org.streams.iter().find(|it| it.id == OPEN).unwrap();
        org.hearing.level_of(stream)
    }

    fn answer(org: &mut Org, subject: Subject, is_taken: bool) {
        let result = if is_taken {
            Ok(())
        } else {
            Err(Error::Api {
                msg: "No".into(),
                code: None,
            })
        };
        let _ = org.finish_choice(Answer { subject, result });
    }

    /// Someone chose something in another client.
    fn elsewhere(org: &mut Org, value: Option<bool>) {
        let change = channel::Change::AllMessages(value);
        let stream_id = OPEN;
        let _ = org.handle_event(Event::Channel { stream_id, change });
    }

    const ALL: Subject = Subject::Setting(Name::AllMessages);
    const CHANNEL: Subject = Subject::Channel(OPEN);

    #[test]
    fn a_choice_for_the_organization_shows_at_once_and_is_taken_back_if_refused() {
        let mut org = org();
        assert_eq!(org.hearing.level(), Some(Level::Mentions));
        let _ = org.grant(Wish::Level(Level::All));
        assert_eq!(org.hearing.level(), Some(Level::All));
        answer(&mut org, ALL, false);
        assert_eq!(org.hearing.level(), Some(Level::Mentions));

        let _ = org.grant(Wish::Level(Level::All));
        answer(&mut org, ALL, true);
        assert_eq!(org.hearing.level(), Some(Level::All));

        let _ = org.grant(Wish::Setting(Name::MentionsOfAll, false));
        assert_eq!(org.hearing.get(Name::MentionsOfAll), Some(false));
        answer(&mut org, Subject::Setting(Name::MentionsOfAll), false);
        assert_eq!(org.hearing.get(Name::MentionsOfAll), Some(true));
    }

    #[test]
    fn nothing_stays_here_and_holds_until_the_server_has_another_value() {
        let mut org = org();
        let _ = org.grant(Wish::Level(Level::Nothing));
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::Nothing)));
        assert!(org.hearing.pending.is_empty(), "the server is not asked");
        assert_eq!(org.hearing.level(), Some(Level::Nothing));
        assert_eq!(level(&org), Some(Level::Nothing));

        // It is the same after a restart.
        let _ = org.grant(Wish::Mute(true));
        let restarted = State::load(&org.account);
        assert_eq!(restarted.local, org.hearing.local);
        assert!(restarted.local.is_muted);

        // Another client chose later than that.
        let event = Event::Setting {
            name: Name::AllMessages,
            value: true,
        };
        let _ = org.handle_event(event);
        assert_eq!(org.hearing.level(), Some(Level::All));
        elsewhere(&mut org, Some(false));
        assert_eq!(level(&org), Some(Level::Mentions));
        // It does not come back with the value it was chosen beside.
        elsewhere(&mut org, None);
        assert_eq!(level(&org), None);

        kept::forget(&org.account);
        assert_eq!(State::load(&org.account).local, Local::default());
    }

    #[test]
    fn a_channel_goes_back_to_what_goes_for_the_organization() {
        let mut org = org();
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::All)));
        answer(&mut org, CHANNEL, true);
        assert_eq!(level(&org), Some(Level::All));

        let _ = org.grant(Wish::LevelOf(OPEN, None));
        assert_eq!(level(&org), None);
        // The server gets what that comes to now.
        assert!(!org.hearing.pending[&CHANNEL].sent);
        answer(&mut org, CHANNEL, true);
        assert_eq!(level(&org), None);
        let _ = org.grant(Wish::Level(Level::All));
        assert_eq!(level(&org), None, "it follows the organization");

        elsewhere(&mut org, Some(true));
        assert_eq!(level(&org), Some(Level::All));
        elsewhere(&mut org, None);
        assert_eq!(level(&org), None);
    }

    #[test]
    fn a_refusal_goes_back_to_what_was_there_before() {
        let mut org = org();
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::Nothing)));
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::All)));
        assert_eq!(level(&org), Some(Level::All));
        answer(&mut org, CHANNEL, false);
        assert_eq!(level(&org), Some(Level::Nothing));

        // What was chosen meanwhile and needs no server stays.
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::All)));
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::Nothing)));
        answer(&mut org, CHANNEL, false);
        assert_eq!(level(&org), Some(Level::Nothing));
    }

    #[test]
    fn a_second_choice_waits_for_the_answer_to_the_first() {
        let mut org = org();
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::All)));
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::Mentions)));
        assert!(org.hearing.pending[&CHANNEL].sent);
        elsewhere(&mut org, None);
        assert_eq!(level(&org), Some(Level::Mentions), "the last choice counts");
        answer(&mut org, CHANNEL, true);
        assert!(!org.hearing.pending[&CHANNEL].sent);
        answer(&mut org, CHANNEL, true);
        assert!(org.hearing.pending.is_empty());
        assert_eq!(level(&org), Some(Level::Mentions));
    }

    #[test]
    fn a_server_without_the_setting_has_no_level() {
        let mut org = org();
        org.hearing.reset(Settings::default());
        assert_eq!(org.hearing.level(), None);
        let _ = org.grant(Wish::LevelOf(OPEN, Some(Level::All)));
        answer(&mut org, CHANNEL, true);
        let _ = org.grant(Wish::LevelOf(OPEN, None));
        assert_eq!(level(&org), None);
    }

    #[tokio::test]
    async fn the_server_learns_what_is_chosen() {
        let (_server, client) = fixture::server().await;
        let known = api::stream::list_subscribed(&client).await.unwrap();
        let mut org = org();
        let id = known[0].id;
        org.streams.clone_from(&known);
        org.client = client.clone();
        for task in [
            org.grant(Wish::LevelOf(id, Some(Level::All))),
            org.grant(Wish::Setting(Name::MobilePush, false)),
        ] {
            for answer in testing::finish(task).await {
                assert!(answer.result.is_ok(), "{:?}", answer.result);
                let _ = org.finish_choice(answer);
            }
        }
        let known = api::stream::list_subscribed(&client).await.unwrap();
        let channel = known.iter().find(|it| it.id == id).unwrap();
        assert_eq!(channel.notifies_all, Some(true));
        assert_eq!(org.hearing.get(Name::MobilePush), Some(false));
    }
}
