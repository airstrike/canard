//! The listening server.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::organization::Organization;
use crate::{Community, Conditions, Error, api, control};

/// One community, being served. Dropping it stops the server.
#[derive(Debug)]
pub struct Server {
    shared: Shared,
    url: String,
    listening: JoinHandle<()>,
}

/// What every request works with.
#[derive(Debug, Clone)]
pub struct Shared(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    organization: Mutex<Organization>,
    conditions: watch::Sender<Conditions>,
    /// Marked changed whenever there may be new events.
    events: watch::Sender<()>,
    /// The task that sends messages on a timer.
    chatter: Mutex<Option<JoinHandle<()>>>,
    beat: Duration,
    /// What was asked for, as the method and the path.
    requests: Mutex<Vec<String>>,
}

impl Server {
    /// Serve a community at this port of the loopback address, or at any
    /// free one if it is 0.
    pub async fn start(community: Community, port: u16) -> io::Result<Self> {
        Self::beating(community, port, Duration::from_secs(50)).await
    }

    /// The same, with a sign of life sent to idle clients this often.
    pub async fn beating(community: Community, port: u16, beat: Duration) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let url = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let shared = Shared(Arc::new(Inner {
            organization: Mutex::new(community.organization(&url)),
            conditions: watch::Sender::default(),
            events: watch::Sender::default(),
            chatter: Mutex::default(),
            beat,
            requests: Mutex::default(),
        }));
        let router = api::router(shared.clone()).merge(control::router(shared.clone()));
        let listening = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                tracing::error!("the server stopped: {error}");
            }
        });
        Ok(Self {
            shared,
            url,
            listening,
        })
    }

    /// The address to sign in to.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Change one thing about how the server behaves, with the names and
    /// values of the control requests.
    pub fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        control::set(&self.shared, name, value)
    }

    /// The requests since this was last asked, each as its method, a space and
    /// its path. After those that are answered with 304 comes `unchanged` with
    /// the path.
    pub fn requests(&self) -> Vec<String> {
        let requests = self.shared.0.requests.lock();
        std::mem::take(&mut requests.unwrap_or_else(PoisonError::into_inner))
    }

    /// Forget every event queue, so that clients have to register again.
    pub fn expire_queues(&self) {
        self.shared
            .change(|organization| organization.queues.clear());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.replace_chatter(None);
        self.listening.abort();
    }
}

impl Shared {
    /// Note what is asked for.
    pub fn note(&self, request: String) {
        let requests = self.0.requests.lock();
        requests
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
    }

    /// Look at the organization.
    pub fn read<T>(&self, look: impl FnOnce(&Organization) -> T) -> T {
        look(&self.lock())
    }

    /// Change the organization, then wake the clients waiting for events.
    pub fn change<T>(&self, change: impl FnOnce(&mut Organization) -> T) -> T {
        let result = change(&mut self.lock());
        self.0.events.send_replace(());
        result
    }

    /// Change something no waiting client needs to hear about.
    pub fn poll<T>(&self, change: impl FnOnce(&mut Organization) -> T) -> T {
        change(&mut self.lock())
    }

    /// Get told when there may be new events.
    pub fn events(&self) -> watch::Receiver<()> {
        self.0.events.subscribe()
    }

    /// The conditions, to read, change or watch.
    pub fn conditions(&self) -> &watch::Sender<Conditions> {
        &self.0.conditions
    }

    /// How often idle clients get a sign of life.
    pub fn beat(&self) -> Duration {
        self.0.beat
    }

    /// Stop the timed messages, and start these instead.
    pub fn replace_chatter(&self, chatter: Option<JoinHandle<()>>) {
        let mut current = self
            .0
            .chatter
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(previous) = std::mem::replace(&mut *current, chatter) {
            previous.abort();
        }
    }

    fn lock(&self) -> MutexGuard<'_, Organization> {
        self.0
            .organization
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
