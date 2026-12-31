//! Tests of how Canard's client polls for events, with a server that sends
//! whatever a test tells it to and counts the requests.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::{Query, State};
use axum::routing::{get, post};
use canard_client::Client;
use canard_client::event_queue::{Event, Signal, connect};
use serde_json::{Value, json};
use sipper::Sipper;
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout};

/// How the server responds to a poll.
#[derive(Clone, Copy, PartialEq)]
enum Behavior {
    /// With the events after the last one the client has seen. Without new
    /// events it never responds.
    Proper,
    /// With all events, even those that the client has seen.
    Repeating,
    /// With an empty list of events, immediately.
    Empty,
    /// With an error.
    Failing,
}

struct Script {
    behavior: Behavior,
    events: Vec<Value>,
    registrations: Mutex<usize>,
    /// The `last_event_id` of every poll.
    polls: Mutex<Vec<i64>>,
}

impl Script {
    /// The first five polls, which is enough to detect a loop.
    fn first_polls(&self) -> Vec<i64> {
        self.polls.lock().unwrap().iter().take(5).copied().collect()
    }
}

async fn register(State(script): State<Arc<Script>>) -> Json<Value> {
    *script.registrations.lock().unwrap() += 1;
    Json(json!({
        "result": "success",
        "msg": "",
        "queue_id": "q",
        "last_event_id": -1,
        "realm_new_stream_announcements_stream_id": 7,
        "realm_user_groups": [
            {"id": 11, "name": "role:everyone"},
            {"id": 12, "name": "role:administrators"},
        ],
    }))
}

async fn poll(
    State(script): State<Arc<Script>>,
    Query(fields): Query<HashMap<String, String>>,
) -> Json<Value> {
    let last: i64 = fields["last_event_id"].parse().unwrap();
    script.polls.lock().unwrap().push(last);
    let events: Vec<_> = script
        .events
        .iter()
        .filter(|event| script.behavior == Behavior::Repeating || event["id"].as_i64() > Some(last))
        .cloned()
        .collect();
    match script.behavior {
        Behavior::Proper if events.is_empty() => std::future::pending().await,
        Behavior::Failing => Json(json!({"result": "error", "msg": "Out to lunch"})),
        Behavior::Empty => Json(json!({"result": "success", "msg": "", "events": []})),
        Behavior::Proper | Behavior::Repeating => {
            Json(json!({"result": "success", "msg": "", "events": events}))
        }
    }
}

/// Serve these events, numbered from 0.
async fn serve(behavior: Behavior, mut events: Vec<Value>) -> (Arc<Script>, Client) {
    for (id, event) in events.iter_mut().enumerate() {
        event["id"] = json!(id);
    }
    let script = Arc::new(Script {
        behavior,
        events,
        registrations: Mutex::default(),
        polls: Mutex::default(),
    });
    let router = axum::Router::new()
        .route("/api/v1/register", post(register))
        .route("/api/v1/events", get(poll))
        .with_state(script.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (script, Client::new(url, "wren@tidepool.test", "key"))
}

/// The events that the client passes on within this time.
async fn listen(client: Client, time: Duration) -> Vec<Event> {
    let mut signals = connect(client).pin();
    let mut events = Vec::new();
    let _ = timeout(time, async {
        while let Some(signal) = signals.sip().await {
            if let Signal::Dispatch(event) = signal {
                events.push(event);
            }
        }
    })
    .await;
    events
}

const MOMENT: Duration = Duration::from_millis(1200);

#[tokio::test]
async fn events_that_mean_nothing_to_the_client_are_fetched_once() {
    let unhandled = [
        json!({"type": "stream", "op": "update", "stream_id": 5, "property": "description",
            "value": "Boats"}),
        json!({"type": "subscription", "op": "update", "stream_id": 5, "property": "email_notifications",
            "value": true}),
        json!({"type": "subscription", "op": "peer_add", "stream_ids": [5], "user_ids": [8]}),
        json!({"type": "invented_yesterday"}),
    ];
    for event in unhandled {
        let (script, client) = serve(Behavior::Proper, vec![event.clone()]).await;
        let events = listen(client, Duration::from_millis(400)).await;
        assert!(events.is_empty(), "{event}");
        assert_eq!(script.first_polls(), [-1, 0], "{event}");
    }
}

#[tokio::test]
async fn events_around_an_unhandled_one_arrive_once() {
    let events = vec![
        json!({"type": "heartbeat"}),
        json!({"type": "invented_yesterday"}),
        json!({"type": "heartbeat"}),
        json!({"type": "invented_yesterday"}),
    ];
    let (script, client) = serve(Behavior::Proper, events).await;
    assert_eq!(listen(client, Duration::from_millis(400)).await.len(), 2);
    assert_eq!(script.first_polls(), [-1, 3]);
}

#[tokio::test]
async fn a_server_that_repeats_itself_is_asked_less_and_less() {
    let (script, client) = serve(Behavior::Repeating, vec![json!({"type": "heartbeat"})]).await;
    assert_eq!(listen(client, MOMENT).await.len(), 1);
    let polls = script.polls.lock().unwrap().len();
    assert!((2..=4).contains(&polls), "{polls} polls");
}

#[tokio::test]
async fn a_server_that_answers_with_nothing_is_asked_less_and_less() {
    let (script, client) = serve(Behavior::Empty, Vec::new()).await;
    listen(client, MOMENT).await;
    let polls = script.polls.lock().unwrap().len();
    assert!((2..=4).contains(&polls), "{polls} polls");
}

#[tokio::test]
async fn failing_polls_do_not_make_the_client_register_in_a_loop() {
    let (script, client) = serve(Behavior::Failing, Vec::new()).await;
    listen(client, MOMENT).await;
    // Wait for a request that may already have been sent.
    sleep(Duration::from_millis(50)).await;
    let registrations = *script.registrations.lock().unwrap();
    assert!((2..=4).contains(&registrations), "{registrations}");
}

#[tokio::test]
async fn a_new_subscription_says_whether_the_channel_is_for_announcements() {
    let channel = |id: i64, group: i64| json!({"stream_id": id, "name": "boats", "can_send_message_group": group});
    let added = json!({"type": "subscription", "op": "add",
        "subscriptions": [channel(5, 11), channel(6, 12), channel(7, 11)]});
    let (_script, client) = serve(Behavior::Proper, vec![added]).await;
    let events = listen(client, Duration::from_millis(400)).await;
    let [Event::Subscription { subscriptions, .. }] = events.as_slice() else {
        panic!("expected one subscription event, got {events:?}");
    };
    let announcements: Vec<_> = subscriptions
        .iter()
        .map(|stream| (stream.id, stream.is_announcements))
        .collect();
    assert_eq!(announcements, [(5, false), (6, true), (7, true)]);
}
