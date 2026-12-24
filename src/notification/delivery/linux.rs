//! Notifications on Linux, through the notification service on the session bus.
//!
//! The service has no groups. So each conversation has a single notification,
//! which is replaced when a new message arrives.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use super::{Event, Notice, Teller, Trouble};

pub struct System {
    teller: Teller,
    /// Sends to the thread that talks to the service. `None` before the first
    /// notification.
    worker: Option<mpsc::Sender<Order>>,
}

enum Order {
    Show(Notice),
    Withdraw(Vec<String>),
}

impl System {
    pub fn start(teller: Teller) -> Self {
        Self {
            teller,
            worker: None,
        }
    }

    /// Whether there is a service is only known after the first notification.
    pub fn trouble(&self) -> Option<Trouble> {
        None
    }

    /// Linux requires no permission.
    pub fn ask(&mut self) {}

    pub fn show(&mut self, notice: Notice) {
        self.order(Order::Show(notice));
    }

    pub fn withdraw(&mut self, keys: &[String]) {
        if self.worker.is_some() {
            self.order(Order::Withdraw(keys.to_vec()));
        }
    }

    /// Linux desktops have no common way to show a count.
    pub fn count(&mut self, _count: usize) {}

    fn order(&mut self, order: Order) {
        let worker = self.worker.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            let teller = self.teller.clone();
            thread::spawn(move || {
                if work(&receiver, &teller).is_err() {
                    tracing::warn!("There is no notification service on the session bus");
                    teller.tell(Event::Checked(Err(Trouble::Broken)));
                }
            });
            sender
        });
        if worker.send(order).is_err() {
            // The thread has ended because the service failed. The next
            // notification starts a new one.
            self.worker = None;
        }
    }
}

/// The notifications that are shown: the id from the service, with the key and
/// the group.
type Shown = Arc<Mutex<HashMap<u32, (String, String)>>>;

fn work(orders: &mpsc::Receiver<Order>, teller: &Teller) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let service = Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )?;
    let abilities: Vec<String> = service.call("GetCapabilities", &())?;
    let has_markup = abilities.iter().any(|it| it == "body-markup");
    let shown = Shown::default();
    listen(service.clone(), shown.clone(), teller.clone());

    for order in orders {
        match order {
            Order::Show(notice) => {
                let title = match &notice.subtitle {
                    Some(subtitle) => format!("{} ({subtitle})", notice.title),
                    None => notice.title,
                };
                let body = if has_markup {
                    escape(&notice.body)
                } else {
                    notice.body
                };
                let sound = if notice.has_sound {
                    ("sound-name", Value::from("message-new-instant"))
                } else {
                    ("suppress-sound", Value::from(true))
                };
                let hints = HashMap::from([
                    ("category", Value::from("im.received")),
                    ("desktop-entry", Value::from("canard")),
                    sound,
                ]);
                let earlier = {
                    let shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                    let mut shown = shown.iter();
                    shown.find_map(|(id, (_, group))| (*group == notice.group).then_some(*id))
                };
                // A click on the notification invokes the action with this
                // name.
                let actions = ["default", "Open"];
                let id: u32 = service.call(
                    "Notify",
                    &(
                        "Canard",
                        earlier.unwrap_or_default(),
                        "",
                        title.as_str(),
                        body.as_str(),
                        &actions[..],
                        hints,
                        -1_i32,
                    ),
                )?;
                let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                shown.insert(id, (notice.key, notice.group));
                teller.tell(Event::Checked(Ok(())));
            }
            Order::Withdraw(keys) => {
                let gone: Vec<u32> = {
                    let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                    let gone = shown.extract_if(|_, (key, _)| keys.contains(key));
                    gone.map(|(id, _)| id).collect()
                };
                for id in gone {
                    // This fails if the user already closed it.
                    let _: zbus::Result<()> = service.call("CloseNotification", &(id,));
                }
            }
        }
    }
    Ok(())
}

/// Listen for clicks, on a separate thread because waiting blocks it.
fn listen(service: Proxy<'static>, shown: Shown, teller: Teller) {
    thread::spawn(move || {
        let Ok(signals) = service.receive_all_signals() else {
            return;
        };
        for signal in signals {
            let header = signal.header();
            let name = header.member().map(|name| name.as_str());
            match name {
                Some("ActionInvoked") => {
                    let Ok((id, _action)) = signal.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                    // The signals of other apps arrive here too.
                    if let Some((key, _)) = shown.get(&id) {
                        teller.tell(Event::Opened(key.clone()));
                    }
                }
                Some("NotificationClosed") => {
                    if let Ok((id, _reason)) = signal.body().deserialize::<(u32, u32)>() {
                        let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                        shown.remove(&id);
                    }
                }
                _ => {}
            }
        }
    });
}

/// Escape text for a service that interprets markup.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
