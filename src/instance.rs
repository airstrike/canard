//! Keeps a single Canard running on Windows and Linux. If the user starts it
//! again, the new process asks the running one to show its window, and ends.
//! macOS never starts an app twice.
//!
//! "Canard Dev" counts as another app. Debug builds are left out, so that one
//! can run beside the installed app with another home folder.

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "instance/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "instance/windows.rs"]
mod system;

use std::sync::Arc;

use tokio::sync::Notify;
use ui::runtime::Task;

/// The running Canard.
pub struct Instance {
    /// Notified when the user starts Canard again.
    started: Arc<Notify>,
}

impl Instance {
    /// Become the running Canard. `None` if there is one already: it shows its
    /// window now, and this process has to end.
    pub fn start() -> Option<Self> {
        let started = Arc::<Notify>::default();
        #[cfg(not(target_os = "macos"))]
        if cfg!(not(debug_assertions)) {
            match system::claim(crate::edition::ID, started.clone()) {
                Ok(Claim::Granted) => {}
                Ok(Claim::Taken) => return None,
                // Start anyway: a second window is better than no window.
                Err(error) => tracing::warn!("Another Canard may be running: {error}"),
            }
        }
        Some(Self { started })
    }

    /// Sends each time the user starts Canard again. The task runs as long as
    /// the app.
    pub fn starts(&self) -> Task<()> {
        let started = self.started.clone();
        Task::sip(
            sipper::sipper(async move |mut output| -> sipper::Never {
                loop {
                    started.notified().await;
                    output.send(()).await;
                }
            }),
            |()| (),
            |never| match never {},
        )
    }
}

/// Whether this process got the name of the app, which only one can have.
#[cfg(not(target_os = "macos"))]
#[derive(Debug, PartialEq, Eq)]
enum Claim {
    Granted,
    /// Another process has it, and was asked to show its window.
    Taken,
}
