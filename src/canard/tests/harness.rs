//! Helpers for tests with an app that is signed in to a fake server.

use std::collections::VecDeque;
use std::time::Duration;

use canard_client::event_queue::Signal;

use super::*;

/// A new fake server, and an app that is signed in to it.
pub async fn session() -> (fake::Server, Canard) {
    let (server, client) = fixture::server().await;
    let canard = signed_in(&client).await;
    (server, canard)
}

/// An app that is signed in to a server that is already running.
pub async fn signed_in(client: &Client) -> Canard {
    fixture::prepare(&account(client));
    added(client).await
}

fn account(client: &Client) -> session::Account {
    session::Account {
        server_url: client.base_url().to_owned(),
        email: client.email().to_owned(),
        ..fixture::account()
    }
}

/// An app to which the account was just added, unless there are saved files for
/// it.
pub async fn added(client: &Client) -> Canard {
    let account = account(client);
    let mut org = org::Org::new(org::Id(0), account);
    org.client = client.clone();
    let mut canard = canard(vec![org]);
    connect(&mut canard, 0).await;
    canard
}

/// An app that is signed in to both fake organizations.
pub async fn pair() -> ([fake::Server; 2], Canard) {
    let (tidepool, mut canard) = session().await;
    let allotment = fake::Server::start(fake::Community::Allotment, 0).await;
    let allotment = allotment.unwrap();
    let account = session::Account {
        server_url: allotment.url().to_owned(),
        email: "wren@allotment.test".into(),
        api_key: fixture::KEY.into(),
    };
    fixture::prepare(&account);
    canard.orgs.push(org::Org::new(org::Id(1), account));
    connect(&mut canard, 1).await;
    ([tidepool, allotment], canard)
}

/// Connect the organization at this position to its server.
async fn connect(canard: &mut Canard, position: usize) {
    let now = std::time::SystemTime::now();
    let now = now.duration_since(std::time::UNIX_EPOCH).unwrap();
    canard.now = now.as_secs().cast_signed();
    let org = &canard.orgs[position];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(canard, connected.unwrap()).await;
    // `finish` waits for timers too, so those for typing notifications are made
    // short.
    if let Some(panes) = &mut canard.orgs[position].panes {
        panes.typing.policy.pause = Duration::from_millis(1);
        panes.typing.policy.expiry = Duration::from_millis(1);
    }
}

/// Send a request to the server that the app itself never sends.
pub async fn patch(client: &Client, path: &str, fields: &[(&str, &str)]) {
    let url = format!("{}/api/v1/{path}", client.base_url());
    let request = reqwest::Client::new().patch(url).form(fields);
    let request = request.basic_auth(client.email(), Some(fixture::KEY));
    let answer = request.send().await.unwrap();
    assert!(answer.status().is_success());
}

/// Handle a message, and all messages from the tasks that follow.
pub async fn finish(canard: &mut Canard, message: Message) {
    let mut messages = VecDeque::from([message]);
    while let Some(message) = messages.pop_front() {
        let task = canard.update(message);
        messages.extend(testing::finish(task).await);
    }
}

/// Handle a signal from the event queue of the first organization.
pub async fn receive(canard: &mut Canard, signal: Signal) {
    let id = canard.orgs[0].id;
    finish(canard, Message::EventQueue { id, signal }).await;
}

/// Draw the window several times, so that everything that is visible gets
/// loaded.
pub async fn draw(canard: &mut Canard, size: (f32, f32)) {
    for _ in 0..6 {
        let messages: Vec<_> = {
            let mut ui = testing::view(canard.view(), size);
            testing::redraw(&mut ui);
            ui.into_messages().collect()
        };
        for message in messages {
            finish(canard, message).await;
        }
    }
}

/// Open a channel, and handle everything that follows.
pub async fn visit(canard: &mut Canard, stream_id: i64) {
    let select = sidebar::Message::Select(stream_id);
    finish(canard, panes(panes::Message::Sidebar(select))).await;
}
