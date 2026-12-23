//! What the signed-in person does not want to hear of: channels, and topics.

use std::collections::HashMap;

use canard_client::error::Error;
use canard_client::event_queue::topic::Preference;
use canard_client::{Client, api};
use canard_model::topic::Visibility;
use ui::runtime::Task;

use super::Org;
use crate::app::chat::Place;
use crate::app::relocation::Topic;

/// What the server said to a choice.
#[derive(Debug, Clone)]
pub struct Answer {
    place: Place,
    result: Result<(), Error>,
}

/// What was chosen for topics, and what is on its way to the server.
#[derive(Default)]
pub struct State {
    topics: HashMap<Place, Visibility>,
    pending: HashMap<Place, Pending>,
}

/// A choice that the server has not answered yet. What is chosen meanwhile
/// waits, so that the server gets one after the other.
struct Pending {
    sent: Visibility,
    wanted: Visibility,
    /// What the server has, as far as it said.
    known: Visibility,
    /// Whether the server said so since it was asked.
    is_heard: bool,
}

impl State {
    /// Start over with what the server says at the start of a connection.
    pub fn reset(&mut self, topics: Vec<Preference>) {
        self.pending.clear();
        self.topics = topics
            .into_iter()
            .map(|topic| {
                let place = Place::topic(topic.stream_id, &topic.topic);
                (key(&place), topic.visibility)
            })
            .collect();
    }

    /// Whether a topic is muted, in a channel that is or is not.
    pub fn is_topic_muted(&self, stream_id: i64, topic: &str, is_channel_muted: bool) -> bool {
        let chosen = self.topics.get(&key(&Place::topic(stream_id, topic)));
        chosen
            .copied()
            .unwrap_or_default()
            .is_muted(is_channel_muted)
    }

    /// Take in what the server has now. Returns it if it is to be shown.
    fn hear(&mut self, place: &Place, value: Visibility) -> Option<Visibility> {
        match self.pending.get_mut(place) {
            Some(pending) => {
                pending.known = value;
                pending.is_heard = true;
                None
            }
            None => Some(value),
        }
    }
}

/// Topics have the same name however it is capitalized.
fn key(place: &Place) -> Place {
    match place.as_topic() {
        Some(topic) => Place::topic(topic.stream_id, &topic.name.to_lowercase()),
        None => place.clone(),
    }
}

impl Org {
    /// Whether the signed-in person does not want to hear of a place.
    pub fn is_muted(&self, place: &Place) -> bool {
        match place {
            Place::Channel(id) => self.is_channel_muted(*id),
            Place::Topic(topic) => {
                let id = topic.stream_id;
                let is_channel_muted = self.is_channel_muted(id);
                self.muting
                    .is_topic_muted(id, &topic.name, is_channel_muted)
            }
            // Zulip has no way to say so.
            Place::Direct(_) => false,
        }
    }

    /// Choose how much to hear of a place. It shows at once.
    pub fn choose(&mut self, place: Place, wanted: Visibility) -> Task<Answer> {
        let known = self.chosen(&place);
        self.show(&place, wanted);
        if let Some(pending) = self.muting.pending.get_mut(&key(&place)) {
            pending.wanted = wanted;
            return Task::none();
        }
        self.send(place, wanted, known)
    }

    /// Go on once the server has answered a choice for this place.
    pub fn finish_mute(&mut self, Answer { place, result }: Answer) -> Task<Answer> {
        let Some(pending) = self.muting.pending.remove(&key(&place)) else {
            return Task::none();
        };
        let Pending {
            sent,
            wanted,
            known,
            is_heard,
        } = pending;
        match result {
            Ok(()) if wanted != sent => return self.send(place, wanted, sent),
            Ok(()) => self.show(&place, if is_heard { known } else { sent }),
            Err(error) => {
                tracing::warn!("Failed to change what is heard of a place: {error}");
                self.show(&place, known);
            }
        }
        self.persist();
        Task::none()
    }

    /// Take in that a channel or a topic was muted, or is heard of again.
    pub fn hear_mute(&mut self, place: &Place, value: Visibility) {
        if let Some(value) = self.muting.hear(&key(place), value) {
            self.show(place, value);
        }
    }

    fn send(&mut self, place: Place, value: Visibility, known: Visibility) -> Task<Answer> {
        let pending = Pending {
            sent: value,
            wanted: value,
            known,
            is_heard: false,
        };
        self.muting.pending.insert(key(&place), pending);
        let request = request(self.client.clone(), place.clone(), value);
        Task::perform(request, move |result| Answer {
            place: place.clone(),
            result,
        })
    }

    fn is_channel_muted(&self, id: i64) -> bool {
        let stream = self.streams.iter().find(|stream| stream.id == id);
        stream.is_some_and(|stream| stream.is_muted)
    }

    /// What was chosen for this place itself.
    pub fn chosen(&self, place: &Place) -> Visibility {
        match place {
            Place::Topic(_) => {
                let chosen = self.muting.topics.get(&key(place));
                chosen.copied().unwrap_or_default()
            }
            Place::Channel(id) => Visibility::muting(self.is_channel_muted(*id), false),
            Place::Direct(_) => Visibility::default(),
        }
    }

    fn show(&mut self, place: &Place, value: Visibility) {
        if place.as_topic().is_some() {
            self.muting.topics.insert(key(place), value);
            return;
        }
        let mut streams = self.streams.iter_mut();
        if let Some(stream) = streams.find(|stream| Some(stream.id) == place.stream_id()) {
            stream.is_muted = value == Visibility::Muted;
        }
    }
}

async fn request(client: Client, place: Place, value: Visibility) -> Result<(), Error> {
    match place {
        Place::Topic(Topic { stream_id, name }) => {
            api::stream::set_visibility(&client, stream_id, &name, value).await
        }
        Place::Channel(id) => api::stream::mute(&client, id, value == Visibility::Muted).await,
        Place::Direct(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, OPEN};
    use canard_client::event_queue::{Event, channel};
    use ui::testing;

    /// Mute a place, or let it be heard of again.
    fn toggle(org: &mut Org, place: Place) -> Task<Answer> {
        let is_muted = !org.is_muted(&place);
        let topic = place.as_topic();
        let within = topic.is_some_and(|topic| org.is_channel_muted(topic.stream_id));
        org.choose(place, Visibility::muting(is_muted, within))
    }

    fn places() -> [Place; 2] {
        [Place::channel(OPEN), Place::topic(OPEN, "Night Shift")]
    }

    /// Say that someone changed a place in another client.
    fn change(org: &mut Org, place: &Place, is_muted: bool) {
        let event = match place.name() {
            Some(topic) => Event::Topic(Preference {
                stream_id: OPEN,
                topic: topic.to_lowercase(),
                visibility: Visibility::muting(is_muted, false),
            }),
            None => Event::Channel {
                stream_id: OPEN,
                change: channel::Change::Muted(is_muted),
            },
        };
        let _ = org.handle_event(event);
    }

    fn refusal() -> Result<(), Error> {
        Err(Error::Api {
            msg: "No".into(),
            code: None,
        })
    }

    fn answer(place: &Place, result: Result<(), Error>) -> Answer {
        Answer {
            place: place.clone(),
            result,
        }
    }

    #[tokio::test]
    async fn the_server_learns_what_is_muted() {
        const RANDOM: i64 = 12;

        let (_server, client) = fixture::server().await;
        let mut org = fixture::org();
        org.streams.push(fixture::channel(RANDOM, "random", ""));
        org.client = client.clone();
        for place in [Place::topic(RANDOM, "ferries"), Place::channel(RANDOM)] {
            let task = toggle(&mut org, place.clone());
            assert!(org.is_muted(&place), "it shows before the server answers");
            for answer in testing::finish(task).await {
                assert!(answer.result.is_ok(), "{:?}", answer.result);
                let _ = org.finish_mute(answer);
            }
            assert!(org.is_muted(&place));
        }
        let channels = api::stream::list_subscribed(&client).await.unwrap();
        assert!(channels.iter().any(|it| it.id == RANDOM && it.is_muted));
    }

    #[test]
    fn a_choice_that_the_server_refuses_is_taken_back() {
        for place in places() {
            let mut org = fixture::org();
            let _ = toggle(&mut org, place.clone());
            assert!(org.is_muted(&place));
            let _ = org.finish_mute(answer(&place, refusal()));
            assert!(!org.is_muted(&place));
        }
    }

    #[test]
    fn another_client_mutes_and_a_refusal_goes_back_to_that() {
        for place in places() {
            let mut org = fixture::org();
            change(&mut org, &place, true);
            assert!(org.is_muted(&place));
            change(&mut org, &place, false);
            assert!(!org.is_muted(&place));

            let _ = toggle(&mut org, place.clone());
            let _ = toggle(&mut org, place.clone());
            change(&mut org, &place, true);
            assert!(!org.is_muted(&place), "the last press counts");
            let _ = org.finish_mute(answer(&place, refusal()));
            assert!(org.is_muted(&place));
        }
    }

    #[test]
    fn a_second_press_waits_for_the_answer_to_the_first() {
        let place = Place::channel(OPEN);
        let mut org = fixture::org();
        for _ in 0..2 {
            let _ = toggle(&mut org, place.clone());
        }
        assert_eq!(org.muting.pending[&place].sent, Visibility::Muted);
        let _ = org.finish_mute(answer(&place, Ok(())));
        assert_eq!(org.muting.pending[&place].sent, Visibility::Inherit);
        let _ = org.finish_mute(answer(&place, Ok(())));
        assert!(org.muting.pending.is_empty() && !org.is_muted(&place));
    }

    #[test]
    fn a_topic_is_heard_of_in_a_muted_channel() {
        let [channel, topic] = places();
        let mut org = fixture::org();
        let _ = toggle(&mut org, channel);
        assert!(org.is_muted(&topic));
        let _ = toggle(&mut org, topic.clone());
        assert!(!org.is_muted(&topic));
        assert_eq!(org.chosen(&topic), Visibility::Unmuted);
    }
}
