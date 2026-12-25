//! The notification settings for an organization and its channels.
//!
//! Most of them are settings on the Zulip server, which other clients use too.
//! Two choices don't exist there and are saved on this computer: to get no
//! notifications at all, and to make a channel follow the organization again
//! after it had its own setting. The server has no way to clear the setting of
//! a channel.

use std::collections::{BTreeMap, HashMap};

use canard_client::error::Error;
use canard_client::event_queue::setting::{Name, Settings};
use canard_client::event_queue::unread;
use canard_client::{Client, api};
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use serde::{Deserialize, Serialize};
use ui::runtime::Task;

use super::{Org, disk};
use crate::notification::decision::Rules;
use crate::panes::chat::Place;
use crate::session::Account;

/// Which messages in channels cause notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Every message.
    All,
    /// Messages that mention the user.
    Mentions,
    /// No message.
    Nothing,
}

impl From<bool> for Level {
    /// Convert the setting of Zulip.
    fn from(notifies_all: bool) -> Self {
        if notifies_all {
            Self::All
        } else {
            Self::Mentions
        }
    }
}

/// A change that the user makes to the notification settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Mute or unmute the whole organization.
    Mute(bool),
    /// Set the level for all channels.
    Level(Level),
    /// Set the level for one channel. `None` follows the level for all
    /// channels.
    LevelOf(i64, Option<Level>),
    /// Turn a setting on or off.
    Setting(Name, bool),
}

/// A setting on the server that can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Subject {
    /// A setting for the whole organization.
    Setting(Name),
    /// Whether every message in this channel causes a notification.
    Channel(i64),
}

/// The response of the server to a change.
#[derive(Debug, Clone)]
pub struct Answer {
    subject: Subject,
    result: Result<(), Error>,
}

/// The notification settings, and the changes that are being sent to the
/// server.
#[derive(Default)]
pub struct State {
    /// The settings on the server. Empty before the first connection.
    settings: Settings,
    /// The choices that are only saved on this computer.
    pub local: Local,
    pending: HashMap<Subject, Pending>,
    /// The local choices as they are on disk.
    saved: Local,
}

/// The choices that are only saved on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    /// Whether the whole organization is muted.
    pub is_muted: bool,
    /// The local choice for all channels, if it replaces the setting on the
    /// server.
    all: Option<Kept>,
    channels: BTreeMap<i64, Kept>,
}

/// A local choice that replaces a setting on the server. It is valid while the
/// server still has the value `server`. If the server has another value, the user
/// chose that later in another client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    choice: Choice,
    #[serde(rename = "beside")]
    server: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Choice {
    Nothing,
    /// Follow the level of the organization.
    Default,
}

/// A change that the server hasn't responded to yet. If the user makes another
/// change in the meantime, it is sent after the response, so that the server
/// gets them in order.
struct Pending {
    sent: bool,
    wanted: bool,
    /// The last value that the server is known to have.
    known: Option<bool>,
    /// Whether the server reported that value after the request was sent.
    is_reported: bool,
    /// The local choice from before the change, which is restored if the server
    /// refuses.
    kept: Option<Kept>,
}

impl State {
    /// Load the choices that are saved on this computer.
    pub fn load(account: &Account) -> Self {
        let local: Local = disk::load(disk::Folder::Alerts, account).unwrap_or_default();
        Self {
            saved: local.clone(),
            local,
            ..Self::default()
        }
    }

    /// Replace the settings with those that the server sends when a connection
    /// starts.
    pub fn reset(&mut self, settings: Settings) {
        self.pending.clear();
        self.settings = settings;
    }

    /// The value of a setting, if the server has it.
    pub fn get(&self, name: Name) -> Option<bool> {
        self.settings.get(name)
    }

    /// The level for channels without their own level. `None` if the server has
    /// no setting for it.
    pub fn level(&self) -> Option<Level> {
        let value = self.settings.get(Name::AllMessages)?;
        let kept = self.local.all.filter(|it| it.server == Some(value));
        Some(match kept {
            Some(_) => Level::Nothing,
            None => value.into(),
        })
    }

    /// The level that was set for this channel. `None` if it follows the level
    /// for all channels.
    pub fn level_of(&self, stream: &Stream) -> Option<Level> {
        let kept = self.local.channels.get(&stream.id);
        match kept.filter(|it| it.server == stream.notifies_all) {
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
    /// The notification settings that apply to a conversation.
    pub fn rules(&self, place: &unread::Place) -> Rules {
        let is_on = |name| self.alerts.get(name).unwrap_or(true);
        let topic = match place {
            unread::Place::Topic { stream_id, topic } => {
                Some((*stream_id, Place::topic(*stream_id, topic)))
            }
            unread::Place::Direct(_) => None,
        };
        let channel = topic
            .as_ref()
            .and_then(|(id, _)| self.streams.iter().find(|stream| stream.id == *id));
        let level = channel.and_then(|stream| self.alerts.level_of(stream));
        let everyone = channel.and_then(|stream| stream.notifies_mentions_of_all);
        Rules {
            is_direct: topic.is_none(),
            is_muted: self.alerts.local.is_muted
                || topic
                    .as_ref()
                    .is_some_and(|(_, topic)| self.is_muted(topic)),
            is_followed: topic
                .is_some_and(|(_, topic)| self.chosen(&topic) == Visibility::Followed),
            level: level.or(self.alerts.level()).unwrap_or(Level::Mentions),
            wants_personal: is_on(Name::Personal),
            wants_everyone: everyone.unwrap_or_else(|| is_on(Name::MentionsOfAll)),
            wants_followed: is_on(Name::FollowedTopics),
        }
    }

    /// Replace the settings with those that the server sends when a connection
    /// starts.
    pub fn reset_alerts(&mut self, settings: Settings) {
        self.alerts.reset(settings);
        self.prune(Subject::Setting(Name::AllMessages));
        let ids: Vec<_> = self.streams.iter().map(|stream| stream.id).collect();
        for id in ids {
            self.prune(Subject::Channel(id));
        }
        self.save_choices();
    }

    /// Apply a change that the user made. It is shown at once, before the
    /// server responds.
    pub fn apply(&mut self, change: Change) -> Task<Answer> {
        let sent = match change {
            Change::Mute(is_muted) => {
                self.alerts.local.is_muted = is_muted;
                Task::none()
            }
            Change::Level(level) => {
                self.choose_for(Subject::Setting(Name::AllMessages), Some(level))
            }
            Change::LevelOf(id, level) => self.choose_for(Subject::Channel(id), level),
            Change::Setting(name, value) => self.ask(Subject::Setting(name), value, None),
        };
        self.save_choices();
        sent
    }

    fn choose_for(&mut self, subject: Subject, level: Option<Level>) -> Task<Answer> {
        let now = self.value(subject);
        let (kept, wanted) = match level {
            Some(Level::All) => (None, Some(true)),
            Some(Level::Mentions) => (None, Some(false)),
            Some(Level::Nothing) => (Some(Choice::Nothing), now),
            None if now.is_none() => (None, None),
            // The server can't clear the setting of a channel. So the channel
            // gets the current value of the organization, as in Zulip's own
            // client, and other clients behave the same for now.
            None => {
                let all = self.alerts.get(Name::AllMessages);
                (Some(Choice::Default), Some(all.unwrap_or_default()))
            }
        };
        let before = self.alerts.kept(subject);
        let kept = kept.map(|choice| Kept {
            choice,
            server: wanted,
        });
        self.alerts.keep(subject, kept);
        match wanted.filter(|_| wanted != now) {
            Some(value) => self.ask(subject, value, before),
            None => Task::none(),
        }
    }

    /// Remove a local choice if the server has another value than the one it
    /// belongs to. Otherwise, it would apply again when the server gets back to
    /// that value.
    fn prune(&mut self, subject: Subject) {
        let value = self.value(subject);
        if self
            .alerts
            .kept(subject)
            .is_some_and(|it| it.server != value)
        {
            self.alerts.keep(subject, None);
        }
    }

    fn save_choices(&mut self) {
        if self.alerts.local != self.alerts.saved {
            disk::save(disk::Folder::Alerts, &self.account, &self.alerts.local);
            self.alerts.saved.clone_from(&self.alerts.local);
        }
    }

    /// Send a value to the server, and show it at once. `kept` is the local
    /// choice from before, which is restored if the server refuses.
    fn ask(&mut self, subject: Subject, value: bool, kept: Option<Kept>) -> Task<Answer> {
        let known = self.value(subject);
        self.show_value(subject, Some(value));
        if let Some(pending) = self.alerts.pending.get_mut(&subject) {
            pending.wanted = value;
            return Task::none();
        }
        self.send_value(subject, value, known, kept)
    }

    /// Handle the response of the server to a change. Sends the next change if
    /// there is one.
    pub(super) fn finish_choice(&mut self, Answer { subject, result }: Answer) -> Task<Answer> {
        let Some(pending) = self.alerts.pending.remove(&subject) else {
            return Task::none();
        };
        let Pending {
            sent,
            wanted,
            known,
            is_reported: is_heard,
            kept,
        } = pending;
        match result {
            Ok(()) if wanted != sent => {
                let kept = self.alerts.kept(subject);
                return self.send_value(subject, wanted, Some(sent), kept);
            }
            Ok(()) => self.show_value(subject, if is_heard { known } else { Some(sent) }),
            Err(error) => {
                tracing::warn!("Failed to change what is notified of: {error}");
                let kept = match self.alerts.kept(subject) {
                    // "Nothing" is a local choice that the server can't refuse,
                    // so it stays.
                    Some(it) if it.choice == Choice::Nothing => Some(Kept {
                        server: known,
                        ..it
                    }),
                    _ => kept,
                };
                self.alerts.keep(subject, kept);
                self.show_value(subject, known);
            }
        }
        self.prune(subject);
        self.save_choices();
        self.persist();
        Task::none()
    }

    /// The server reported a new value for a setting.
    pub fn receive_setting(&mut self, name: Name, value: bool) {
        self.receive_value(Subject::Setting(name), Some(value));
    }

    /// The server reported a new value for a channel.
    pub fn receive_level(&mut self, id: i64, value: Option<bool>) {
        self.receive_value(Subject::Channel(id), value);
    }

    fn receive_value(&mut self, subject: Subject, value: Option<bool>) {
        match self.alerts.pending.get_mut(&subject) {
            Some(pending) => {
                pending.known = value;
                pending.is_reported = true;
            }
            None => {
                self.show_value(subject, value);
                self.prune(subject);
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
            is_reported: false,
            kept,
        };
        self.alerts.pending.insert(subject, pending);
        let request = request(self.client.clone(), subject, value);
        Task::perform(request, move |result| Answer { subject, result })
    }

    fn value(&self, subject: Subject) -> Option<bool> {
        match subject {
            Subject::Setting(name) => self.alerts.settings.get(name),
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
                    self.alerts.settings.set(name, value);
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
        org.alerts.reset(settings.into_iter().collect());
        org
    }

    fn level(org: &Org) -> Option<Level> {
        let stream = org.streams.iter().find(|it| it.id == OPEN).unwrap();
        org.alerts.level_of(stream)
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

    /// The setting of the channel is changed in another client.
    fn change_remotely(org: &mut Org, value: Option<bool>) {
        let change = channel::Change::AllMessages(value);
        let stream_id = OPEN;
        let _ = org.handle_event(Event::Channel { stream_id, change });
    }

    const ALL: Subject = Subject::Setting(Name::AllMessages);
    const CHANNEL: Subject = Subject::Channel(OPEN);

    #[test]
    fn a_choice_for_the_organization_shows_at_once_and_is_taken_back_if_refused() {
        let mut org = org();
        assert_eq!(org.alerts.level(), Some(Level::Mentions));
        let _ = org.apply(Change::Level(Level::All));
        assert_eq!(org.alerts.level(), Some(Level::All));
        answer(&mut org, ALL, false);
        assert_eq!(org.alerts.level(), Some(Level::Mentions));

        let _ = org.apply(Change::Level(Level::All));
        answer(&mut org, ALL, true);
        assert_eq!(org.alerts.level(), Some(Level::All));

        let _ = org.apply(Change::Setting(Name::MentionsOfAll, false));
        assert_eq!(org.alerts.get(Name::MentionsOfAll), Some(false));
        answer(&mut org, Subject::Setting(Name::MentionsOfAll), false);
        assert_eq!(org.alerts.get(Name::MentionsOfAll), Some(true));
    }

    #[test]
    fn a_local_choice_of_nothing_holds_until_the_server_has_another_value() {
        let mut org = org();
        let _ = org.apply(Change::Level(Level::Nothing));
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::Nothing)));
        assert!(org.alerts.pending.is_empty(), "the server is not asked");
        assert_eq!(org.alerts.level(), Some(Level::Nothing));
        assert_eq!(level(&org), Some(Level::Nothing));

        // The choices are still there after a restart.
        let _ = org.apply(Change::Mute(true));
        let restarted = State::load(&org.account);
        assert_eq!(restarted.local, org.alerts.local);
        assert!(restarted.local.is_muted);

        // Then the setting is changed in another client.
        let event = Event::Setting {
            name: Name::AllMessages,
            value: true,
        };
        let _ = org.handle_event(event);
        assert_eq!(org.alerts.level(), Some(Level::All));
        change_remotely(&mut org, Some(false));
        assert_eq!(level(&org), Some(Level::Mentions));
        // The local choice doesn't return when the server gets back to the
        // earlier value.
        change_remotely(&mut org, None);
        assert_eq!(level(&org), None);

        disk::forget(&org.account);
        assert_eq!(State::load(&org.account).local, Local::default());
    }

    #[test]
    fn the_choices_of_an_older_version_are_read() {
        let old = r#"{"is_muted": true, "all": {"choice": "nothing", "beside": false},
            "channels": {"7": {"choice": "default", "beside": null}}}"#;
        let local: Local = serde_json::from_str(old).unwrap();
        assert!(local.is_muted);
        let kept = |choice, server| Kept { choice, server };
        assert_eq!(local.all, Some(kept(Choice::Nothing, Some(false))));
        assert_eq!(local.channels[&7], kept(Choice::Default, None));
        let written = serde_json::to_value(&local).unwrap();
        assert_eq!(written["all"]["beside"], false);
    }

    #[test]
    fn a_channel_can_return_to_the_setting_of_the_organization() {
        let mut org = org();
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::All)));
        answer(&mut org, CHANNEL, true);
        assert_eq!(level(&org), Some(Level::All));

        let _ = org.apply(Change::LevelOf(OPEN, None));
        assert_eq!(level(&org), None);
        // The server gets the current value of the organization.
        assert!(!org.alerts.pending[&CHANNEL].sent);
        answer(&mut org, CHANNEL, true);
        assert_eq!(level(&org), None);
        let _ = org.apply(Change::Level(Level::All));
        assert_eq!(level(&org), None, "it follows the organization");

        change_remotely(&mut org, Some(true));
        assert_eq!(level(&org), Some(Level::All));
        change_remotely(&mut org, None);
        assert_eq!(level(&org), None);
    }

    #[test]
    fn a_refusal_goes_back_to_what_was_there_before() {
        let mut org = org();
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::Nothing)));
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::All)));
        assert_eq!(level(&org), Some(Level::All));
        answer(&mut org, CHANNEL, false);
        assert_eq!(level(&org), Some(Level::Nothing));

        // The second choice is only local, so the refusal of the first one
        // doesn't affect it.
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::All)));
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::Nothing)));
        answer(&mut org, CHANNEL, false);
        assert_eq!(level(&org), Some(Level::Nothing));
    }

    #[test]
    fn a_second_choice_waits_for_the_answer_to_the_first() {
        let mut org = org();
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::All)));
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::Mentions)));
        assert!(org.alerts.pending[&CHANNEL].sent);
        change_remotely(&mut org, None);
        assert_eq!(level(&org), Some(Level::Mentions), "the last choice counts");
        answer(&mut org, CHANNEL, true);
        assert!(!org.alerts.pending[&CHANNEL].sent);
        answer(&mut org, CHANNEL, true);
        assert!(org.alerts.pending.is_empty());
        assert_eq!(level(&org), Some(Level::Mentions));
    }

    #[test]
    fn a_server_without_the_setting_has_no_level() {
        let mut org = org();
        org.alerts.reset(Settings::default());
        assert_eq!(org.alerts.level(), None);
        let _ = org.apply(Change::LevelOf(OPEN, Some(Level::All)));
        answer(&mut org, CHANNEL, true);
        let _ = org.apply(Change::LevelOf(OPEN, None));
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
            org.apply(Change::LevelOf(id, Some(Level::All))),
            org.apply(Change::Setting(Name::MobilePush, false)),
        ] {
            for answer in testing::finish(task).await {
                assert!(answer.result.is_ok(), "{:?}", answer.result);
                let _ = org.finish_choice(answer);
            }
        }
        let known = api::stream::list_subscribed(&client).await.unwrap();
        let channel = known.iter().find(|it| it.id == id).unwrap();
        assert_eq!(channel.notifies_all, Some(true));
        assert_eq!(org.alerts.get(Name::MobilePush), Some(false));
    }
}
