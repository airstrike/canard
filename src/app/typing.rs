//! Who is typing, and letting others know that the signed-in person is.

use std::time::Instant;

use canard_client::event_queue::typing::{Notice, Op, Policy};
use canard_client::{Client, api};
use canard_model::{message, place};
use ui::runtime::Task;

use super::chat::{Place, Spot};
use crate::app::delivery::To;
use crate::app::relocation::Topic;
use crate::org::Org;

/// What happens after a while.
#[derive(Debug, Clone)]
pub enum Message {
    /// Nothing more was heard of the typing with this number.
    Expired(u64),
    /// Nothing was typed since the key with this number.
    Paused(u64),
}

/// Someone who types.
#[derive(Debug)]
struct Typist {
    number: u64,
    user_id: i64,
    place: place::Place,
}

/// What others were told.
#[derive(Debug)]
struct Told {
    to: To,
    at: Instant,
}

/// Who is typing where.
#[derive(Debug, Default)]
pub struct State {
    /// How long notices hold, and which ones may be sent.
    pub policy: Policy,
    typists: Vec<Typist>,
    /// How many notices were heard.
    heard: u64,
    told: Option<Told>,
    /// How many keys were pressed.
    keys: u64,
    /// Where the last of them was, which is not always where the person is:
    /// two conversations can be written in at once.
    at: Option<Spot>,
    /// Whether one was since the last look at what is written.
    is_pressed: bool,
}

impl State {
    /// Take in that someone types, or stopped. `me` is the signed-in person,
    /// who knows that of themselves.
    pub fn hear(&mut self, notice: Notice, me: i64) -> Task<Message> {
        let Notice {
            sender_id,
            place,
            op,
        } = notice;
        self.forget(sender_id, &place);
        if op != Op::Start || sender_id == me {
            return Task::none();
        }
        self.heard += 1;
        let number = self.heard;
        self.typists.push(Typist {
            number,
            user_id: sender_id,
            place,
        });
        let wait = self.policy.expiry;
        let expired = async move { tokio::time::sleep(wait).await };
        Task::perform(expired, move |()| Message::Expired(number))
    }

    /// Take in a message, after which its sender is not typing it any longer.
    pub fn receive(&mut self, message: &message::Message) {
        if let Some(place) = message.place() {
            self.forget(message.sender_id, &place);
        }
    }

    /// Start over with the connection.
    pub fn reset(&mut self, policy: Policy) {
        self.policy = policy;
        self.typists.clear();
    }

    fn forget(&mut self, user_id: i64, place: &place::Place) {
        self.typists
            .retain(|it| it.user_id != user_id || it.place != *place);
    }

    /// Who types in a place, the first of them first.
    pub fn people(&self, place: &Place) -> Vec<i64> {
        let mut people = Vec::new();
        for typist in self.typists.iter().filter(|it| is_in(place, &it.place)) {
            if !people.contains(&typist.user_id) {
                people.push(typist.user_id);
            }
        }
        people
    }

    /// Take in that a key was pressed that changed what is written at a spot.
    pub fn press(&mut self, at: Spot) {
        self.at = Some(at);
        self.is_pressed = true;
    }

    /// Where the last key was pressed.
    pub fn at(&self) -> Option<&Spot> {
        self.at.as_ref()
    }

    /// Whether there may be something to tell.
    pub fn is_due(&self) -> bool {
        self.is_pressed || self.told.is_some()
    }

    /// Tell the others. What is being written goes `to` them, if anything is.
    pub fn follow(&mut self, to: Option<To>, client: &Client) -> Task<Message> {
        let is_pressed = std::mem::take(&mut self.is_pressed);
        let mut tasks = Vec::new();
        if let Some(told) = self.told.take_if(|told| Some(&told.to) != to.as_ref()) {
            tasks.push(tell(client, told.to, Op::Stop));
        }
        let to = to.filter(|to| is_pressed && self.is_told(to));
        if let Some(to) = to {
            self.keys += 1;
            let key = self.keys;
            let is_known = |told: &Told| told.at.elapsed() < self.policy.interval;
            if !self.told.as_ref().is_some_and(is_known) {
                tasks.push(tell(client, to.clone(), Op::Start));
                let at = Instant::now();
                self.told = Some(Told { to, at });
            }
            let wait = self.policy.pause;
            let paused = async move { tokio::time::sleep(wait).await };
            tasks.push(Task::perform(paused, move |()| Message::Paused(key)));
        }
        Task::batch(tasks)
    }

    /// Whether the person lets these know, and they are not alone.
    fn is_told(&self, to: &To) -> bool {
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
            Message::Paused(key) if key == self.keys => match (self.told.take(), client) {
                (Some(told), Some(client)) => tell(client, told.to, Op::Stop),
                _ => Task::none(),
            },
            Message::Paused(_) => Task::none(),
        }
    }
}

/// Whether what is typed in one place is seen in another. It is the same topic
/// however it is capitalized.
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

fn tell(client: &Client, to: To, op: Op) -> Task<Message> {
    let client = client.clone();
    let place = match to {
        To::Topic(Topic { stream_id, name }) => place::Place::Topic {
            stream_id,
            topic: name,
        },
        To::Direct(people) => place::Place::Direct(people),
    };
    let told = async move {
        // Nobody misses it if it does not arrive.
        if let Err(error) = api::typing::send(&client, &place, op).await {
            tracing::debug!("Others were not told of typing: {error}");
        }
    };
    Task::future(told).discard()
}

/// Who types in a place, in words: the names, and what they do.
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
