//! Marks single messages as read when they become visible in a view with
//! messages of several topics, and reports that to the server.

use std::collections::BTreeSet;
use std::time::Duration;

use canard_client::api;
use canard_client::error::Error;
use canard_client::event_queue::unread::Change;
use ui::runtime::Task;

use super::Org;

/// A message about reporting to the server.
#[derive(Debug, Clone)]
pub enum Message {
    /// The server responded.
    Sent(Result<(), Error>),
    /// The pause after a failure is over.
    Retry,
}

/// The messages that were marked as read, until the server has confirmed it.
#[derive(Debug, Default)]
pub struct State {
    unconfirmed: BTreeSet<i64>,
    /// The ids in the last request, which is running or failed.
    sent: Vec<i64>,
    /// Whether a request is running or will be repeated after a pause.
    is_sending: bool,
}

impl State {
    /// Remove messages that the server reported as read or unread.
    pub fn receive(&mut self, change: &Change) {
        match change {
            Change::Read(ids) => self.unconfirmed.retain(|id| !ids.contains(id)),
            Change::AllRead => self.unconfirmed.clear(),
            Change::Unread(messages) => {
                for message in messages {
                    self.unconfirmed.remove(&message.id);
                }
            }
        }
    }
}

impl Org {
    /// Mark the unread ones of these messages as read. It is shown at once,
    /// before the server responds.
    pub fn mark_seen(&mut self, ids: &[i64]) -> Task<Message> {
        // Messages that are hidden because they were unread when the account
        // was added don't change.
        let ids = ids.iter().copied();
        let seen: Vec<i64> = ids.filter(|id| self.unread.is_unread(*id)).collect();
        if seen.is_empty() {
            return Task::none();
        }
        self.seen.unconfirmed.extend(&seen);
        self.unread.apply(Change::Read(seen));
        self.keep_unread();
        self.send_seen()
    }

    /// Mark the unconfirmed messages as read again after a reconnect. The
    /// server may have created its list of unread messages before it got the
    /// report.
    pub(super) fn mark_seen_again(&mut self) -> Task<Message> {
        let seen = self.seen.unconfirmed.iter().copied().collect();
        self.unread.apply(Change::Read(seen));
        self.keep_unread();
        self.send_seen()
    }

    /// Handle the response of the server, or repeat the request after a pause.
    pub(super) fn update_seen(&mut self, message: Message) -> Task<Message> {
        const PAUSE: Duration = Duration::from_secs(5);

        match message {
            Message::Sent(Ok(())) => {
                for id in std::mem::take(&mut self.seen.sent) {
                    self.seen.unconfirmed.remove(&id);
                }
                self.seen.is_sending = false;
                self.send_seen()
            }
            Message::Sent(Err(error)) => {
                tracing::debug!("The server is told again what was seen: {error}");
                let slept = async { tokio::time::sleep(PAUSE).await };
                Task::perform(slept, |()| Message::Retry)
            }
            Message::Retry => {
                self.seen.is_sending = false;
                self.send_seen()
            }
        }
    }

    /// Report the messages to the server, one request at a time.
    fn send_seen(&mut self) -> Task<Message> {
        if self.seen.is_sending || self.seen.unconfirmed.is_empty() {
            return Task::none();
        }
        let ids: Vec<i64> = self.seen.unconfirmed.iter().copied().collect();
        self.seen.sent.clone_from(&ids);
        self.seen.is_sending = true;
        let client = self.client.clone();
        let sent = async move { api::flag::read_messages(&client, &ids).await };
        Task::perform(sent, Message::Sent)
    }
}
