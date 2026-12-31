//! The icon in the menu bar of macOS. It is off by default. While it is shown,
//! Canard keeps running after its window was closed.
//!
//! Tests use a stand-in that shows nothing. So do Windows and Linux, which have
//! no icon yet.

mod setting;

#[cfg(all(not(test), target_os = "macos"))]
#[path = "tray/macos.rs"]
mod system;
#[cfg(any(test, not(target_os = "macos")))]
#[path = "tray/stand_in.rs"]
mod system;

use tokio::sync::mpsc;
use ui::runtime::{self, Task};

use self::setting::Settings;

/// Whether Canard can show the icon on this system.
pub const HAS_ICON: bool = cfg!(any(test, target_os = "macos"));

/// A message about the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// The app has started. macOS accepts an icon only after that.
    Started,
    /// Show the icon, or remove it.
    Show(bool),
    /// Bring the window to the front, or open it. The user clicked the icon,
    /// "Open" in its menu, or the icon of Canard in the Dock.
    Open,
    /// Quit, even if a window is open.
    Quit,
}

/// The setting for the icon, and the icon itself.
pub struct State {
    settings: Settings,
    sender: Sender,
    /// The icon, while it is shown.
    icon: Option<system::Icon>,
}

impl State {
    /// Load the setting. The task runs as long as the app, and returns the
    /// clicks on the icon.
    pub fn start() -> (Self, Task<Message>) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let clicks = Task::stream(sipper::sipper(async move |mut output| {
            while let Some(message) = receiver.recv().await {
                output.send(message).await;
            }
        }));
        let state = Self {
            settings: Settings::load(),
            sender: Sender(sender),
            icon: None,
        };
        (state, Task::done(Message::Started).chain(clicks))
    }

    /// Whether the icon is shown. Only then does Canard keep running without a
    /// window.
    pub fn is_shown(&self) -> bool {
        self.icon.is_some()
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Started => self.apply(),
            Message::Show(is_on) => {
                self.settings.is_on = is_on;
                self.settings.save();
                self.apply();
            }
            // The app opens the window.
            Message::Open => {}
            Message::Quit => return runtime::exit(),
        }
        Task::none()
    }

    /// Show or remove the icon, as the setting says.
    fn apply(&mut self) {
        let shown = self.icon.take();
        self.icon = self
            .settings
            .is_on
            .then(|| {
                shown.or_else(|| {
                    system::Icon::show(self.sender.clone())
                        .inspect_err(|error| tracing::error!("The icon was not added: {error}"))
                        .ok()
                })
            })
            .flatten();
    }
}

/// Sends the clicks to the app. It can be used from any thread.
#[derive(Debug, Clone)]
struct Sender(mpsc::UnboundedSender<Message>);

impl Sender {
    fn send(&self, message: Message) {
        // Sending fails when the app is quitting. That doesn't matter.
        let _ = self.0.send(message);
    }
}
