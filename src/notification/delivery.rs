//! Handing notifications to the operating system.
//!
//! Each system has a file of its own with the same few functions. In tests
//! there is a stand-in, so that they show nothing and ask for nothing.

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

/// Whether the system has a place for a count.
pub const HAS_BADGE: bool = cfg!(target_os = "macos");

/// What the system is to show. All of it is plain text.
#[derive(Clone, PartialEq, Eq)]
pub struct Notice {
    /// Names the notification. One with the same name takes its place.
    pub key: String,
    /// The same for all from one conversation.
    pub group: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub body: String,
    pub has_sound: bool,
}

/// What is said about someone is not for logs.
impl fmt::Debug for Notice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Notice")
    }
}

/// What the system says.
#[derive(Clone, PartialEq, Eq)]
pub enum Event {
    /// The notification with this key was clicked.
    Opened(String),
    /// Whether there is anything in the way of notifications.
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

/// Why nothing can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "each system has its own trouble")
)]
pub enum Trouble {
    /// The app does not run from its bundle, which macOS asks for.
    Unpackaged,
    /// The person does not allow it in the settings of the system.
    Refused,
    /// The system has nothing that shows them, or it failed.
    Broken,
}

impl Trouble {
    /// A sentence for the settings.
    pub fn words(self) -> &'static str {
        match self {
            Self::Unpackaged => "Notifications only work in the packaged app.",
            Self::Refused => "Notifications are turned off in your system settings.",
            Self::Broken => "Notifications don't work on this computer.",
        }
    }
}

/// Where the system leaves what it says. It can be used from any thread.
#[derive(Debug, Clone)]
pub struct Teller(mpsc::UnboundedSender<Event>);

impl Teller {
    fn tell(&self, event: Event) {
        // Nobody listens any longer when the app closes.
        let _ = self.0.send(event);
    }
}

/// The way to the system.
pub struct Delivery {
    pub system: system::System,
    trouble: Option<Trouble>,
}

impl Delivery {
    /// Get ready, without asking the person for anything. The task goes on for
    /// as long as the app does.
    pub fn start() -> (Self, Task<Event>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        let system = system::System::start(Teller(sender));
        let delivery = Self {
            trouble: system.trouble(),
            system,
        };
        (delivery, listen(receiver))
    }

    /// Why nothing can be shown, if that is known.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble
    }

    /// Take in whether anything is in the way.
    pub fn check(&mut self, result: Result<(), Trouble>) {
        self.trouble = result.err();
    }

    /// Ask the person to allow notifications, where the system wants that.
    pub fn ask(&mut self) {
        self.system.ask();
    }

    /// Show a notification. The first one asks for permission.
    pub fn show(&mut self, notice: Notice) {
        self.system.show(notice);
    }

    /// Take back what was shown.
    pub fn withdraw(&mut self, keys: &[String]) {
        if !keys.is_empty() {
            self.system.withdraw(keys);
        }
    }

    /// Put a count on the icon of the app, or take it away.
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
