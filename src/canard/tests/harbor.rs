//! The app of someone who is signed in to a server of their own.

use std::collections::VecDeque;
use std::time::Duration;

use canard_client::event_queue::Signal;

use super::*;

/// Someone who just signed in to a server of their own.
pub async fn harbor() -> (fake::Server, Canard) {
    let (server, client) = fixture::server().await;
    let canard = signed_in(&client).await;
    (server, canard)
}

/// The same with a server that is there already.
pub async fn signed_in(client: &Client) -> Canard {
    fixture::settle(&account(client));
    added(client).await
}

fn account(client: &Client) -> session::Account {
    session::Account {
        server_url: client.base_url().to_owned(),
        email: client.email().to_owned(),
        ..fixture::account()
    }
}

/// Someone whose account is new to Canard, unless something is kept of it.
pub async fn added(client: &Client) -> Canard {
    let account = account(client);
    let mut org = org::Org::new(org::Id(0), account);
    org.client = client.clone();
    let mut canard = canard(vec![org]);
    connect(&mut canard, 0).await;
    canard
}

/// Someone who is signed in to both communities.
pub async fn neighbours() -> ([fake::Server; 2], Canard) {
    let (tidepool, mut canard) = harbor().await;
    let allotment = fake::Server::start(fake::Community::Allotment, 0).await;
    let allotment = allotment.unwrap();
    let account = session::Account {
        server_url: allotment.url().to_owned(),
        email: "wren@allotment.test".into(),
        api_key: fixture::KEY.into(),
    };
    fixture::settle(&account);
    canard.orgs.push(org::Org::new(org::Id(1), account));
    connect(&mut canard, 1).await;
    ([tidepool, allotment], canard)
}

/// Have the organization at this position hear from its server.
async fn connect(canard: &mut Canard, position: usize) {
    let now = std::time::SystemTime::now();
    let now = now.duration_since(std::time::UNIX_EPOCH).unwrap();
    canard.now = now.as_secs().cast_signed();
    let org = &canard.orgs[position];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    settle(canard, connected.unwrap()).await;
    // `settle` waits for what a pause ends, too.
    if let Some(app) = &mut canard.orgs[position].app {
        app.typing.policy.pause = Duration::from_millis(1);
        app.typing.policy.expiry = Duration::from_millis(1);
    }
}

/// Ask the server for something that the app itself never does.
pub async fn patch(client: &Client, path: &str, fields: &[(&str, &str)]) {
    let url = format!("{}/api/v1/{path}", client.base_url());
    let request = reqwest::Client::new().patch(url).form(fields);
    let request = request.basic_auth(client.email(), Some(fixture::KEY));
    let answer = request.send().await.unwrap();
    assert!(answer.status().is_success());
}

/// Apply a message, and then all that its tasks publish.
pub async fn settle(canard: &mut Canard, message: Message) {
    let mut messages = VecDeque::from([message]);
    while let Some(message) = messages.pop_front() {
        let task = canard.update(message);
        messages.extend(testing::finish(task).await);
    }
}

/// Take in what the server says.
pub async fn hear(canard: &mut Canard, signal: Signal) {
    let id = canard.orgs[0].id;
    settle(canard, Message::EventQueue { id, signal }).await;
}

/// Look at the window a few times, so that everything in it loads.
pub async fn look(canard: &mut Canard, size: (f32, f32)) {
    for _ in 0..6 {
        let messages: Vec<_> = {
            let mut ui = testing::view(canard.view(), size);
            testing::redraw(&mut ui);
            ui.into_messages().collect()
        };
        for message in messages {
            settle(canard, message).await;
        }
    }
}

/// Open a channel, and wait for what that loads.
pub async fn visit(canard: &mut Canard, stream_id: i64) {
    let select = stream::Message::Select(stream_id);
    settle(canard, app(app::Message::Stream(select))).await;
}
