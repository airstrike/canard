//! The notification service of the desktop, on the session bus.
//!
//! It has no groups, so that a conversation has one notification, which its
//! newest message takes over.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use super::{Event, Notice, Teller, Trouble};

pub struct System {
    teller: Teller,
    /// The thread that talks to the service, once there was something to say.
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

    /// It shows with the first notification whether there is a service.
    pub fn trouble(&self) -> Option<Trouble> {
        None
    }

    /// Nobody has to allow it.
    pub fn ask(&mut self) {}

    pub fn show(&mut self, notice: Notice) {
        self.order(Order::Show(notice));
    }

    pub fn withdraw(&mut self, keys: &[String]) {
        if self.worker.is_some() {
            self.order(Order::Withdraw(keys.to_vec()));
        }
    }

    /// Desktops have no common place for it.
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
            // The service is gone. The next one tries again.
            self.worker = None;
        }
    }
}

/// What is shown: the id that the service gave, its key and its group.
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
                // The action with this name is a click on the notification.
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
                    // It fails if the person closed it before.
                    let _: zbus::Result<()> = service.call("CloseNotification", &(id,));
                }
            }
        }
    }
    Ok(())
}

/// Hear of clicks on a thread of its own, since waiting blocks it.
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
                    // Those of other apps are heard as well.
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

/// Keep a service that reads markup from finding any.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
