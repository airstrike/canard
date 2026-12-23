//! Messages that were read one by one, as they came into view among those of
//! other topics, and telling the server of them.

use std::collections::BTreeSet;
use std::time::Duration;

use canard_client::api;
use canard_client::error::Error;
use canard_client::event_queue::unread::Change;
use ui::runtime::Task;

use super::Org;

/// What comes of telling the server.
#[derive(Debug, Clone)]
pub enum Message {
    /// It took in what was seen, or not.
    Told(Result<(), Error>),
    /// Some time went by since it did not.
    Retry,
}

/// What was seen, for as long as the server has not confirmed it.
#[derive(Debug, Default)]
pub struct State {
    unconfirmed: BTreeSet<i64>,
    /// Those of them that it is being told of, or was last without success.
    told: Vec<i64>,
    /// Whether it is, or will be again after a pause.
    is_telling: bool,
}

impl State {
    /// Take in what the server says is read or unread by now.
    pub fn hear(&mut self, change: &Change) {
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
    /// Mark those of these messages as read that are not. It shows at once.
    pub fn see(&mut self, ids: &[i64]) -> Task<Message> {
        // What is hidden since the account was added stays as it is.
        let ids = ids.iter().copied();
        let seen: Vec<i64> = ids.filter(|id| self.unread.is_unread(*id)).collect();
        if seen.is_empty() {
            return Task::none();
        }
        self.seen.unconfirmed.extend(&seen);
        self.unread.apply(Change::Read(seen));
        self.keep_unread();
        self.tell_seen()
    }

    /// Go on after the server said anew what is unread, which it can have done
    /// before it was told.
    pub(super) fn see_again(&mut self) -> Task<Message> {
        let seen = self.seen.unconfirmed.iter().copied().collect();
        self.unread.apply(Change::Read(seen));
        self.keep_unread();
        self.tell_seen()
    }

    /// Go on once the server has answered, or it is time to try again.
    pub fn update_seen(&mut self, message: Message) -> Task<Message> {
        const PAUSE: Duration = Duration::from_secs(5);

        match message {
            Message::Told(Ok(())) => {
                for id in std::mem::take(&mut self.seen.told) {
                    self.seen.unconfirmed.remove(&id);
                }
                self.seen.is_telling = false;
                self.tell_seen()
            }
            Message::Told(Err(error)) => {
                tracing::debug!("The server is told again what was seen: {error}");
                let slept = async { tokio::time::sleep(PAUSE).await };
                Task::perform(slept, |()| Message::Retry)
            }
            Message::Retry => {
                self.seen.is_telling = false;
                self.tell_seen()
            }
        }
    }

    /// Tell the server what was seen, one request at a time.
    fn tell_seen(&mut self) -> Task<Message> {
        if self.seen.is_telling || self.seen.unconfirmed.is_empty() {
            return Task::none();
        }
        let ids: Vec<i64> = self.seen.unconfirmed.iter().copied().collect();
        self.seen.told.clone_from(&ids);
        self.seen.is_telling = true;
        let client = self.client.clone();
        let told = async move { api::flag::read_messages(&client, &ids).await };
        Task::perform(told, Message::Told)
    }
}
