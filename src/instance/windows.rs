//! On Windows, the running Canard waits for an event with its name. A second
//! one signals it.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::thread;

use tokio::sync::Notify;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::core::{HSTRING, Result};

use super::Claim;

/// Create the event with the name `id`. If another process has it, that one is
/// asked to show its window.
pub fn claim(id: &str, started: Arc<Notify>) -> Result<Claim> {
    // Other users who are signed in to this computer run their own Canard, so
    // the name only counts in this session.
    let name = HSTRING::from(format!("Local\\{id}"));
    // SAFETY: `name` ends with a zero and outlives the call. The event resets
    // itself after each wait.
    let event = unsafe { CreateEventW(None, false, false, &name) }?;
    // SAFETY: this only reads what the call above has set.
    let is_taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: the handle is new, and nothing else closes it.
    let event = unsafe { OwnedHandle::from_raw_handle(event.0) };
    if is_taken {
        // SAFETY: `event` is open.
        unsafe { SetEvent(HANDLE(event.as_raw_handle())) }?;
        return Ok(Claim::Taken);
    }
    // The name is free again when the event closes, so this thread keeps it as
    // long as the process runs.
    thread::spawn(move || {
        // SAFETY: `event` is open.
        while unsafe { WaitForSingleObject(HANDLE(event.as_raw_handle()), INFINITE) }
            == WAIT_OBJECT_0
        {
            started.notify_one();
        }
    });
    Ok(Claim::Granted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_second_canard_wakes_the_first_and_leaves_canard_dev_alone() {
        const MOMENT: Duration = Duration::from_secs(5);

        let canard = format!("canard-tests-{}", std::process::id());
        let [first, second, dev] = [(); 3].map(|()| Arc::<Notify>::default());
        assert_eq!(claim(&canard, first.clone()).unwrap(), Claim::Granted);
        let other = format!("{canard}.dev");
        assert_eq!(claim(&other, dev.clone()).unwrap(), Claim::Granted);
        for _ in 0..2 {
            assert_eq!(claim(&canard, second.clone()).unwrap(), Claim::Taken);
            let woken = tokio::time::timeout(MOMENT, first.notified()).await;
            assert!(woken.is_ok());
        }
        for other in [second, dev] {
            let woken = tokio::time::timeout(Duration::ZERO, other.notified()).await;
            assert!(woken.is_err());
        }
    }
}
