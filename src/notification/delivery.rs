//! Shows notifications through the operating system.
//!
//! Each system has its own file with the same functions. Tests use a stand-in
//! that shows nothing and never asks for permission.

use std::fmt;

use tokio::sync::mpsc;
use ui::runtime::Task;

#[cfg(all(not(test), target_os = "macos"))]
#[path = "delivery/macos.rs"]
mod system;
#[cfg(all(not(test), windows))]
#[path = "delivery/windows.rs"]
mod system;
#[cfg(all(not(test), unix, not(target_os = "macos")))]
#[path = "delivery/linux.rs"]
mod system;
#[cfg(test)]
#[path = "delivery/stand_in.rs"]
pub mod system;

/// Whether the system can show a count on the app icon.
pub const HAS_BADGE: bool = cfg!(target_os = "macos");

/// A notification for the system to show. All texts are plain text.
#[derive(Clone, PartialEq, Eq)]
pub struct Notice {
    /// The id of the notification. A new one with the same key replaces it.
    pub key: String,
    /// The same for all notifications of a conversation.
    pub group: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub body: String,
    pub has_sound: bool,
}

/// The content of notifications must not appear in logs.
impl fmt::Debug for Notice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Notice")
    }
}

/// An event from the system.
#[derive(Clone, PartialEq, Eq)]
pub enum Event {
    /// The notification with this key was clicked.
    Opened(String),
    /// Whether notifications can be shown, or why not.
    Checked(Result<(), Trouble>),
}

impl fmt::Debug for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Opened(_) => formatter.write_str("Opened"),
            Self::Checked(result) => formatter.debug_tuple("Checked").field(result).finish(),
        }
    }
}

/// The reason why no notifications can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "each system has its own trouble")
)]
pub enum Trouble {
    /// The app doesn't run from its app bundle, which macOS requires.
    Unpackaged,
    /// The user turned them off in the system settings.
    Refused,
    /// The system has no service for notifications, or it failed.
    Broken,
}

impl Trouble {
    /// The explanation for the settings.
    pub fn words(self) -> &'static str {
        match self {
            Self::Unpackaged => "Notifications only work in the packaged app.",
            Self::Refused => "Notifications are turned off in your system settings.",
            Self::Broken => "Notifications don't work on this computer.",
        }
    }
}

/// Sends the events of the system to the app. It can be used from any thread.
#[derive(Debug, Clone)]
pub struct Teller(mpsc::UnboundedSender<Event>);

impl Teller {
    fn tell(&self, event: Event) {
        // Sending fails when the app is quitting. That doesn't matter.
        let _ = self.0.send(event);
    }
}

/// The connection to the notifications of the system.
pub struct Delivery {
    pub system: system::System,
    trouble: Option<Trouble>,
}

impl Delivery {
    /// Connect to the system, without asking the user for permission. The task
    /// runs as long as the app and returns the events.
    pub fn start() -> (Self, Task<Event>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        let system = system::System::start(Teller(sender));
        let delivery = Self {
            trouble: system.trouble(),
            system,
        };
        (delivery, listen(receiver))
    }

    /// Why no notifications can be shown, if that is known.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble
    }

    /// Store the result of a check whether notifications can be shown.
    pub fn check(&mut self, result: Result<(), Trouble>) {
        self.trouble = result.err();
    }

    /// Ask the user for permission, if the system requires it.
    pub fn ask(&mut self) {
        self.system.ask();
    }

    /// Show a notification. The first one also asks for permission.
    pub fn show(&mut self, notice: Notice) {
        self.system.show(notice);
    }

    /// Remove notifications that were shown.
    pub fn withdraw(&mut self, keys: &[String]) {
        if !keys.is_empty() {
            self.system.withdraw(keys);
        }
    }

    /// Show a count on the app icon, or remove it if it is 0.
    pub fn count(&mut self, count: usize) {
        self.system.count(count);
    }
}

fn listen(receiver: mpsc::UnboundedReceiver<Event>) -> Task<Event> {
    Task::sip(
        sipper::sipper(async move |mut output| {
            let mut receiver = receiver;
            while let Some(event) = receiver.recv().await {
                output.send(event).await;
            }
            std::future::pending::<sipper::Never>().await
        }),
        |event| event,
        |never| match never {},
    )
}
