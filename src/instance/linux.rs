//! On Linux, the running Canard has its name on the session bus. A second one
//! calls it there.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use tokio::sync::Notify;
use zbus::blocking::Proxy;
use zbus::blocking::connection::Builder;
use zbus::fdo::RequestNameFlags;
use zbus::zvariant::{OwnedValue, Value};

use super::Claim;

/// The interface that desktops use for apps that are started over the bus.
const INTERFACE: &str = "org.freedesktop.Application";

/// Take the name `id` on the session bus. If another process has it, that one
/// is asked to show its window.
pub fn claim(id: &str, started: Arc<Notify>) -> zbus::Result<Claim> {
    claim_on(Builder::session()?, id, started)
}

fn claim_on(bus: Builder<'_>, id: &str, started: Arc<Notify>) -> zbus::Result<Claim> {
    let path = format!("/{}", id.replace('.', "/"));
    let application = Application { started };
    let connection = bus.serve_at(path.as_str(), application)?.build()?;
    // The default flags would take the name from the other process.
    match connection.request_name_with_flags(id, RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => {
            // The name is free again when the connection closes, so it stays
            // open as long as the process runs.
            mem::forget(connection);
            Ok(Claim::Granted)
        }
        Err(zbus::Error::NameTaken) => {
            let running = Proxy::new(&connection, id, path.as_str(), INTERFACE)?;
            let details = HashMap::<&str, Value<'_>>::new();
            running.call::<_, _, ()>("Activate", &(details,))?;
            Ok(Claim::Taken)
        }
        Err(error) => Err(error),
    }
}

/// What the running Canard offers on the bus.
struct Application {
    started: Arc<Notify>,
}

#[zbus::interface(name = "org.freedesktop.Application")]
impl Application {
    fn activate(&self, _details: HashMap<String, OwnedValue>) {
        self.started.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    /// A bus that only this test uses. It ends with the test.
    struct Bus {
        daemon: Child,
        address: String,
    }

    impl Bus {
        fn start() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is installed");
            let mut address = String::new();
            let output = daemon.stdout.take().unwrap();
            BufReader::new(output).read_line(&mut address).unwrap();
            let address = address.trim().to_owned();
            Self { daemon, address }
        }

        fn claim(&self, id: &str, started: &Arc<Notify>) -> Claim {
            let bus = Builder::address(self.address.as_str()).unwrap();
            claim_on(bus, id, started.clone()).unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    #[tokio::test]
    async fn a_second_canard_wakes_the_first_and_leaves_canard_dev_alone() {
        const MOMENT: Duration = Duration::from_secs(5);

        let bus = Bus::start();
        let [first, second, dev] = [(); 3].map(|()| Arc::<Notify>::default());
        assert_eq!(bus.claim("fyi.airstrike.canard", &first), Claim::Granted);
        assert_eq!(bus.claim("fyi.airstrike.canard.dev", &dev), Claim::Granted);
        for _ in 0..2 {
            assert_eq!(bus.claim("fyi.airstrike.canard", &second), Claim::Taken);
            let woken = tokio::time::timeout(MOMENT, first.notified()).await;
            assert!(woken.is_ok());
        }
        for other in [second, dev] {
            let woken = tokio::time::timeout(Duration::ZERO, other.notified()).await;
            assert!(woken.is_err());
        }
    }
}
