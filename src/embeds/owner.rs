//! The owner of the cache's files, on its own thread. It also decides who may
//! visit an address, so that nobody visits it twice at the same time.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::{io, thread};

use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use super::entry::Entry;
use super::store::{Limit, Store};

/// What the cache asks of the owner. Requests are handled in the order in which
/// they were sent.
#[derive(Debug)]
pub enum Request {
    /// Look up the entry of an address.
    Get {
        address: String,
        now: i64,
        reply: oneshot::Sender<Found>,
    },
    /// Save an entry, unless the cache was cleared after `generation`.
    Put {
        entry: Box<Entry>,
        generation: u64,
        now: i64,
        reply: oneshot::Sender<()>,
    },
    /// Measure the files, in bytes.
    Size {
        now: i64,
        reply: oneshot::Sender<u64>,
    },
    /// Cancel all refreshes and delete everything.
    Clear {
        reply: oneshot::Sender<io::Result<()>>,
    },
    /// Wait for the turn to visit an address.
    Turn {
        address: String,
        reply: oneshot::Sender<Turn>,
    },
    /// Get the turn for a task that refreshes an address in the background. If
    /// the address is being visited already, `reply` is dropped.
    Refresh {
        address: String,
        task: AbortHandle,
        reply: oneshot::Sender<Turn>,
    },
    /// A turn is over. Only sent when a [`Turn`] is dropped.
    Release { address: String },
    /// Cancel all refreshes.
    Stop,
    /// List the addresses that are being refreshed.
    #[cfg(test)]
    Refreshes { reply: oneshot::Sender<Vec<String>> },
}

/// An entry, if there is one, and the generation of the store at that time.
#[derive(Debug)]
pub struct Found {
    pub entry: Option<Entry>,
    pub generation: u64,
}

/// The right to visit an address. When it is dropped, for whatever reason, the
/// next one who waits gets the turn.
#[derive(Debug)]
pub struct Turn {
    address: String,
    requests: mpsc::UnboundedSender<Request>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let address = std::mem::take(&mut self.address);
        // Without an owner, nobody waits for a turn.
        let _ = self.requests.send(Request::Release { address });
    }
}

/// An address whose turn is taken.
#[derive(Debug)]
struct Visit {
    /// The task that has the turn, if it is a refresh.
    refresh: Option<AbortHandle>,
    /// Those who wait for the turn, in order.
    waiting: VecDeque<oneshot::Sender<Turn>>,
}

#[derive(Debug)]
struct Owner {
    store: Store,
    visits: HashMap<String, Visit>,
    /// For new turns. It is weak, so that the thread ends with the last cache.
    requests: mpsc::WeakUnboundedSender<Request>,
}

/// Start the owner of the files in a folder. If its thread can't start, every
/// request fails.
pub fn start(folder: PathBuf, limit: Limit) -> mpsc::UnboundedSender<Request> {
    let (requests, mut received) = mpsc::unbounded_channel();
    let mut owner = Owner {
        store: Store::new(folder, limit),
        visits: HashMap::new(),
        requests: requests.downgrade(),
    };
    let thread = thread::Builder::new().name("previews".into());
    let started = thread.spawn(move || {
        while let Some(request) = received.blocking_recv() {
            owner.handle(request);
        }
    });
    if let Err(error) = started {
        tracing::warn!("There are no link previews: {error}");
    }
    requests
}

impl Owner {
    /// Replies to those who gave up are dropped.
    fn handle(&mut self, request: Request) {
        match request {
            Request::Get {
                address,
                now,
                reply,
            } => {
                let entry = self.store.get(&address, now);
                let generation = self.store.generation;
                let _ = reply.send(Found { entry, generation });
            }
            Request::Put {
                entry,
                generation,
                now,
                reply,
            } => {
                self.store.put(*entry, generation, now);
                let _ = reply.send(());
            }
            Request::Size { now, reply } => {
                let _ = reply.send(self.store.size(now));
            }
            Request::Clear { reply } => {
                self.stop();
                let _ = reply.send(self.store.clear());
            }
            Request::Turn { address, reply } => match self.visits.get_mut(&address) {
                Some(visit) => visit.waiting.push_back(reply),
                None => self.begin(address, None, reply),
            },
            Request::Refresh {
                address,
                task,
                reply,
            } => {
                if !self.visits.contains_key(&address) {
                    self.begin(address, Some(task), reply);
                }
            }
            Request::Release { address } => self.release(address),
            Request::Stop => self.stop(),
            #[cfg(test)]
            Request::Refreshes { reply } => {
                let visits = self.visits.iter();
                let refreshes = visits.filter(|(_, visit)| visit.refresh.is_some());
                let _ = reply.send(refreshes.map(|(address, _)| address.clone()).collect());
            }
        }
    }

    /// Give the first turn for an address that nobody visits.
    fn begin(
        &mut self,
        address: String,
        refresh: Option<AbortHandle>,
        reply: oneshot::Sender<Turn>,
    ) {
        let visit = Visit {
            refresh,
            waiting: VecDeque::new(),
        };
        self.visits.insert(address.clone(), visit);
        self.give(address, reply);
    }

    /// Give the turn to the next one who waits.
    fn release(&mut self, address: String) {
        let Some(visit) = self.visits.get_mut(&address) else {
            return;
        };
        visit.refresh = None;
        match visit.waiting.pop_front() {
            Some(next) => self.give(address, next),
            None => {
                self.visits.remove(&address);
            }
        }
    }

    /// If the receiver gave up, before or after this, the turn is dropped. That
    /// releases it like any other turn.
    fn give(&self, address: String, reply: oneshot::Sender<Turn>) {
        // Without a cache, nobody waits for a turn.
        if let Some(requests) = self.requests.upgrade() {
            let _ = reply.send(Turn { address, requests });
        }
    }

    /// Cancel all refreshes. Each one releases its turn when it ends.
    fn stop(&self) {
        let refreshes = self.visits.values();
        for task in refreshes.filter_map(|visit| visit.refresh.as_ref()) {
            task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeds::store::FILES;

    #[tokio::test]
    async fn a_turn_passes_over_those_who_gave_up() {
        let requests = start(crate::directory::cache().join("turns"), FILES);
        let ask = || {
            let (reply, turn) = oneshot::channel();
            let address = "a".into();
            requests.send(Request::Turn { address, reply }).unwrap();
            turn
        };
        let first = ask().await.unwrap();
        let (early, late, last) = (ask(), ask(), ask());
        // One gives up while the turn is taken.
        drop(early);
        drop(first);
        // The other gives up after the turn was sent, but before receiving it.
        // Two replies are enough for the owner to pass over the first one.
        for _ in 0..2 {
            let (reply, size) = oneshot::channel();
            requests.send(Request::Size { now: 0, reply }).unwrap();
            size.await.unwrap();
        }
        drop(late);
        last.await.unwrap();
    }
}
