//! Typing notices: who is typing, and telling others that the signed-in user
//! is.

use std::time::Instant;

use canard_client::event_queue::typing::{Notice, Op, Policy};
use canard_client::{Client, api};
use canard_model::{message, place};
use ui::runtime::Task;

use super::chat::{Place, Spot};
use crate::org::Org;
use crate::panes::delivery::To;
use crate::panes::relocation::Topic;

/// Timers that ran out.
#[derive(Debug, Clone)]
pub enum Message {
    /// The typing notice with this number expired without a new one.
    Expired(u64),
    /// Nothing was typed since the key press with this number.
    Paused(u64),
}

/// Someone who is typing.
#[derive(Debug)]
struct Typist {
    number: u64,
    user_id: i64,
    place: place::Place,
}

/// The last typing notice that was sent, until typing stops.
#[derive(Debug)]
struct Sent {
    to: To,
    at: Instant,
}

/// Who is typing where, and what the signed-in user sent about their own
/// typing.
#[derive(Debug, Default)]
pub struct State {
    /// How long typing notices are valid, and which ones may be sent.
    pub policy: Policy,
    typists: Vec<Typist>,
    /// How many typing notices were received. Numbers the notices.
    received: u64,
    sent: Option<Sent>,
    /// How many key presses were counted. Numbers the key presses.
    keys: u64,
    /// Where the last key was pressed. It can differ from the open place,
    /// because two conversations can be open side by side, each with a text
    /// field.
    at: Option<Spot>,
    /// Whether a key was pressed since the last call of `follow`.
    is_pressed: bool,
}

impl State {
    /// Handle a typing notice from the server. Notices of `me`, the signed-in
    /// user, are ignored.
    pub fn handle(&mut self, notice: Notice, me: i64) -> Task<Message> {
        let Notice {
            sender_id,
            place,
            op,
        } = notice;
        self.forget(sender_id, &place);
        if op != Op::Start || sender_id == me {
            return Task::none();
        }
        self.received += 1;
        let number = self.received;
        self.typists.push(Typist {
            number,
            user_id: sender_id,
            place,
        });
        let wait = self.policy.expiry;
        let expired = async move { tokio::time::sleep(wait).await };
        Task::perform(expired, move |()| Message::Expired(number))
    }

    /// Handle a new message. Its sender is no longer typing in that place.
    pub fn receive(&mut self, message: &message::Message) {
        if let Some(place) = message.place() {
            self.forget(message.sender_id, &place);
        }
    }

    /// Forget who is typing, when a new connection starts.
    pub fn reset(&mut self, policy: Policy) {
        self.policy = policy;
        self.typists.clear();
    }

    fn forget(&mut self, user_id: i64, place: &place::Place) {
        self.typists
            .retain(|it| it.user_id != user_id || it.place != *place);
    }

    /// Who is typing in a place, in the order they started.
    pub fn people(&self, place: &Place) -> Vec<i64> {
        let mut people = Vec::new();
        for typist in self.typists.iter().filter(|it| is_in(place, &it.place)) {
            if !people.contains(&typist.user_id) {
                people.push(typist.user_id);
            }
        }
        people
    }

    /// Record a key press that changed the text at this spot.
    pub fn press(&mut self, at: Spot) {
        self.at = Some(at);
        self.is_pressed = true;
    }

    /// Where the last key was pressed.
    pub fn at(&self) -> Option<&Spot> {
        self.at.as_ref()
    }

    /// Whether `follow` may have a notice to send.
    pub fn is_due(&self) -> bool {
        self.is_pressed || self.sent.is_some()
    }

    /// Send the typing notices that are due. `to` is the recipient of the text
    /// that is being written, or `None` if there is no text.
    pub fn follow(&mut self, to: Option<To>, client: &Client) -> Task<Message> {
        let is_pressed = std::mem::take(&mut self.is_pressed);
        let mut tasks = Vec::new();
        if let Some(sent) = self.sent.take_if(|sent| Some(&sent.to) != to.as_ref()) {
            tasks.push(send(client, sent.to, Op::Stop));
        }
        let to = to.filter(|to| is_pressed && self.is_allowed(to));
        if let Some(to) = to {
            self.keys += 1;
            let key = self.keys;
            let is_known = |sent: &Sent| sent.at.elapsed() < self.policy.interval;
            if !self.sent.as_ref().is_some_and(is_known) {
                tasks.push(send(client, to.clone(), Op::Start));
                let at = Instant::now();
                self.sent = Some(Sent { to, at });
            }
            let wait = self.policy.pause;
            let paused = async move { tokio::time::sleep(wait).await };
            tasks.push(Task::perform(paused, move |()| Message::Paused(key)));
        }
        Task::batch(tasks)
    }

    /// Whether the settings allow typing notices for this recipient. A direct
    /// conversation with oneself gets none.
    fn is_allowed(&self, to: &To) -> bool {
        match to {
            To::Topic(_) => self.policy.is_sent_in_channels,
            To::Direct(people) => self.policy.is_sent_direct && people.ids().len() > 1,
        }
    }

    /// React to a message.
    pub fn update(&mut self, message: Message, client: Option<&Client>) -> Task<Message> {
        match message {
            Message::Expired(number) => {
                self.typists.retain(|it| it.number != number);
                Task::none()
            }
            Message::Paused(key) if key == self.keys => match (self.sent.take(), client) {
                (Some(sent), Some(client)) => send(client, sent.to, Op::Stop),
                _ => Task::none(),
            },
            Message::Paused(_) => Task::none(),
        }
    }
}

/// Whether someone who types in `typed` is typing in the open `place`. Topic
/// names are case-insensitive.
fn is_in(place: &Place, typed: &place::Place) -> bool {
    match (place, typed) {
        (Place::Channel(id), place::Place::Topic { stream_id, .. }) => id == stream_id,
        (Place::Topic(open), place::Place::Topic { stream_id, topic }) => {
            open.stream_id == *stream_id && open.name.to_lowercase() == topic.to_lowercase()
        }
        (Place::Direct(open), place::Place::Direct(people)) => open == people,
        _ => false,
    }
}

fn send(client: &Client, to: To, op: Op) -> Task<Message> {
    let client = client.clone();
    let place = match to {
        To::Topic(Topic { stream_id, name }) => place::Place::Topic {
            stream_id,
            topic: name,
        },
        To::Direct(people) => place::Place::Direct(people),
    };
    let sent = async move {
        // A lost typing notice does no harm, so it is only logged for
        // debugging.
        if let Err(error) = api::typing::send(&client, &place, op).await {
            tracing::debug!("Others were not told of typing: {error}");
        }
    };
    Task::future(sent).discard()
}

/// The names of those who are typing in a place, and the text that follows
/// them.
pub fn words(state: &State, place: &Place, org: &Org) -> Option<(String, &'static str)> {
    let people = state.people(place);
    let name = |id: &i64| org.name_of(*id).unwrap_or("Someone");
    match people.iter().map(name).collect::<Vec<_>>().as_slice() {
        [] => None,
        [one] => Some(((*one).to_owned(), "is typing\u{2026}")),
        [one, other] => Some((format!("{one} and {other}"), "are typing\u{2026}")),
        [one, other, last] => Some((format!("{one}, {other}, and {last}"), "are typing\u{2026}")),
        _ => Some(("Several people".to_owned(), "are typing\u{2026}")),
    }
}
