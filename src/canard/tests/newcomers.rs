//! Tests of unread messages in an organization that was just added, against a
//! fake server.

use std::collections::BTreeSet;

use canard_client::api;
use canard_client::event_queue::{Event, Signal, unread};

use super::harness::{added, draw, finish, receive, visit};
use super::*;
use crate::panes::context;

const GENERAL: i64 = 2;
const DESIGN: i64 = 3;

/// A server with an account that is not in Canard yet.
struct Newcomer {
    server: fake::Server,
    client: Client,
    /// The client of another user.
    other: Client,
    /// The unread messages in channels that don't mention the user.
    early: Vec<unread::Message>,
    /// The unread messages in channels that mention the user.
    mentions: BTreeSet<i64>,
}

impl Newcomer {
    async fn new(old: &str) -> Self {
        let (server, client) = fixture::server().await;
        server.set("old", old).unwrap();
        let ines = "ines@tidepool.test";
        let known = api::auth::fetch_api_key(server.url(), ines, &"anything".into()).await;
        let other = Client::new(server.url(), ines, known.unwrap().api_key);
        let narrow = r#"[{"operator": "is", "operand": "unread"}]"#;
        let all = api::message::Range::newest(narrow, 1000);
        let unread = api::message::get(&client, all).await.unwrap().messages;
        let unread = unread.into_iter().filter(|it| it.stream_id.is_some());
        let (mentions, early): (Vec<_>, Vec<_>) =
            unread.partition(|it| it.flags.iter().any(|flag| flag == "mentioned"));
        assert!(!early.is_empty() && !mentions.is_empty());
        let early = early.into_iter().map(|it| unread::Message {
            id: it.id,
            place: it.place().unwrap(),
            is_mention: false,
        });
        Self {
            server,
            client,
            other,
            early: early.collect(),
            mentions: mentions.iter().map(|it| it.id).collect(),
        }
    }

    /// Send a message to a channel as the other user.
    async fn say(&self, stream_id: i64, words: &str) -> i64 {
        let sent = api::message::send(&self.other, stream_id, "boats", words).await;
        sent.unwrap()
    }
}

/// The messages in channels that the app shows as unread.
fn shown(canard: &Canard) -> BTreeSet<i64> {
    let org = &canard.orgs[0];
    let channels = org.streams.iter().map(|it| chat::Place::channel(it.id));
    channels.flat_map(|it| org.unread.after(&it, 0)).collect()
}

/// Connect to the server again.
async fn reconnect(canard: &mut Canard) {
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(canard, connected.unwrap()).await;
}

#[tokio::test]
async fn channels_start_as_read_except_for_what_mentions_the_person() {
    for old in ["false", "true"] {
        let mut newcomer = Newcomer::new(old).await;
        newcomer.say(GENERAL, "@**all** ahoy").await;
        let id = newcomer.say(GENERAL, "@**Wren Halloway** ahoy").await;
        newcomer.mentions.insert(id);
        let canard = added(&newcomer.client).await;
        assert_eq!(shown(&canard), newcomer.mentions, "old: {old}");
        assert_eq!(canard.orgs[0].total().mentions, newcomer.mentions.len());
        assert!(canard.orgs[0].unread.direct() > 0);
        assert!(!has_reported(&newcomer));
    }
}

#[tokio::test]
async fn what_comes_after_the_start_is_unread() {
    let mut newcomer = Newcomer::new("false").await;
    let mut canard = added(&newcomer.client).await;
    newcomer.mentions.insert(newcomer.say(DESIGN, "ahoy").await);
    reconnect(&mut canard).await;
    assert_eq!(shown(&canard), newcomer.mentions);
    newcomer
        .mentions
        .insert(newcomer.say(DESIGN, "@**all** ahoy").await);
    let canard = added(&newcomer.client).await;
    assert_eq!(shown(&canard), newcomer.mentions, "after a restart");
}

#[tokio::test]
async fn an_account_from_an_older_version_starts_as_read_once() {
    let mut newcomer = Newcomer::new("false").await;
    let canard = harness::signed_in(&newcomer.client).await;
    assert!(shown(&canard).len() > newcomer.mentions.len());
    // Earlier versions had the cache, but not this file.
    let account = canard.orgs[0].account.clone();
    org::disk::forget(&account);
    assert!(cache::load(&account).is_some());
    let canard = added(&newcomer.client).await;
    assert_eq!(shown(&canard), newcomer.mentions);
    newcomer.mentions.insert(newcomer.say(DESIGN, "ahoy").await);
    // The file is not in the cache folder, so it stays when the system deletes
    // that.
    cache::forget(&account);
    let canard = added(&newcomer.client).await;
    assert_eq!(shown(&canard), newcomer.mentions);
}

#[tokio::test]
async fn when_an_account_was_added_is_written_down_before_it_connects() {
    let newcomer = Newcomer::new("false").await;
    let account = session::Account {
        server_url: newcomer.client.base_url().to_owned(),
        email: newcomer.client.email().to_owned(),
        ..fixture::account()
    };
    let added_at = || {
        let kept: Option<serde_json::Value> = org::disk::load(org::disk::Folder::Unread, &account);
        kept.and_then(|kept| kept["added"].as_i64())
    };
    let before = jiff::Timestamp::now().as_second();
    let mut first = canard(vec![]);
    let _ = first.sign_in(account.clone());
    let time = added_at();
    assert!(time >= Some(before));
    drop(first);
    let canard = added(&newcomer.client).await;
    assert_eq!(shown(&canard), newcomer.mentions);
    assert_eq!(added_at(), time);
}

#[tokio::test]
async fn signing_in_again_starts_as_read_again() {
    let newcomer = Newcomer::new("false").await;
    let mut canard = added(&newcomer.client).await;
    let id = newcomer.say(DESIGN, "ahoy").await;
    reconnect(&mut canard).await;
    assert!(shown(&canard).contains(&id));
    canard.sign_out(canard.orgs[0].id);
    let canard = added(&newcomer.client).await;
    assert_eq!(shown(&canard), newcomer.mentions);
}

#[tokio::test]
async fn mentions_of_everyone_show_only_while_the_server_does_not_tell_them_apart() {
    let mut newcomer = Newcomer::new("false").await;
    let wild = newcomer.say(DESIGN, "@**all** ahoy").await;
    let direct = newcomer.say(DESIGN, "@**Wren Halloway** ahoy").await;
    newcomer.mentions.insert(direct);
    newcomer.server.set("loads", "fail").unwrap();
    let mut canard = added(&newcomer.client).await;
    assert!(shown(&canard).is_superset(&newcomer.mentions));
    assert!(shown(&canard).contains(&wild));

    newcomer.server.set("loads", "ok").unwrap();
    let boats = sidebar::Message::SelectTopic {
        stream_id: DESIGN,
        topic: "boats".into(),
    };
    finish(&mut canard, panes(panes::Message::Sidebar(boats))).await;
    let line = |canard: &Canard| {
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        panes
            .chat
            .reading
            .line(chat::Pane::Main)
            .map(|line| line.id)
    };
    assert_eq!(line(&canard), Some(wild));
    reconnect(&mut canard).await;
    assert_eq!(shown(&canard), newcomer.mentions);
    assert_eq!(line(&canard), Some(direct));
}

#[tokio::test]
async fn a_hidden_message_that_is_marked_as_unread_shows() {
    let newcomer = Newcomer::new("false").await;
    let mut canard = added(&newcomer.client).await;
    let mut expected = newcomer.mentions.clone();
    let marked = newcomer.early[0].clone();
    expected.insert(marked.id);
    let change = unread::Change::Unread(vec![marked]);
    receive(&mut canard, Signal::Dispatch(Event::Unread(change))).await;
    assert_eq!(shown(&canard), expected);
    reconnect(&mut canard).await;
    assert_eq!(shown(&canard), expected);

    // The same is true after a restart, and for a message that was read and
    // marked as unread in another client.
    let away = newcomer.early.last().unwrap();
    let client = &newcomer.client;
    api::flag::read_messages(client, &[away.id]).await.unwrap();
    let change = unread::Change::Read(vec![away.id]);
    receive(&mut canard, Signal::Dispatch(Event::Unread(change))).await;
    let (stream_id, topic) = topic_of(away);
    api::flag::unread_from(client, stream_id, &topic, away.id)
        .await
        .unwrap();
    let canard = added(client).await;
    assert!(shown(&canard).is_superset(&expected));
    assert!(shown(&canard).contains(&away.id));
}

/// The ids of the unread messages in a channel or topic, according to the
/// server.
async fn unread_there(client: &Client, stream_id: i64, topic: Option<&str>) -> BTreeSet<i64> {
    let mut narrow = vec![
        serde_json::json!({"operator": "stream", "operand": stream_id}),
        serde_json::json!({"operator": "is", "operand": "unread"}),
    ];
    narrow.extend(topic.map(|it| serde_json::json!({"operator": "topic", "operand": it})));
    let narrow = serde_json::Value::from(narrow).to_string();
    let range = api::message::Range::newest(&narrow, 1000);
    let unread = api::message::get(client, range).await.unwrap().messages;
    unread.iter().map(|it| it.id).collect()
}

fn topic_of(message: &unread::Message) -> (i64, String) {
    match &message.place {
        unread::Place::Topic { stream_id, topic } => (*stream_id, topic.to_string()),
        unread::Place::Direct(_) => unreachable!("they are all in channels"),
    }
}

/// An organization that was just added, one of its chats, and the hidden
/// messages in it. None of them mentions the user.
async fn latecomer() -> (Newcomer, Canard, (i64, String), BTreeSet<i64>) {
    let newcomer = Newcomer::new("false").await;
    let mentions: Vec<i64> = newcomer.mentions.iter().copied().collect();
    api::flag::read_messages(&newcomer.client, &mentions)
        .await
        .unwrap();
    let canard = added(&newcomer.client).await;
    assert!(shown(&canard).is_empty());
    let chats = newcomer.early.iter().map(topic_of);
    let chat = chats.filter(|(_, topic)| topic.is_empty()).min().unwrap();
    let hidden = newcomer.early.iter().filter(|it| topic_of(it) == chat);
    let hidden = hidden.map(|it| it.id).collect();
    let _ = newcomer.server.requests();
    (newcomer, canard, chat, hidden)
}

/// Whether the app reported anything as read to the server since the last call.
fn has_reported(newcomer: &Newcomer) -> bool {
    let requests = newcomer.server.requests();
    requests
        .iter()
        .any(|it| it.contains("/flags") || it.contains("/mark_"))
}

#[tokio::test]
async fn what_is_hidden_is_read_once_someone_looks_at_the_end_of_its_chat() {
    let (newcomer, mut canard, (id, topic), hidden) = latecomer().await;
    let client = &newcomer.client;
    // The window has no focus, so nothing is marked as read.
    visit(&mut canard, id).await;
    draw(&mut canard, WINDOW).await;
    assert!(!has_reported(&newcomer));
    assert_eq!(unread_there(client, id, Some(&topic)).await, hidden);

    finish(&mut canard, Message::Focused(true)).await;
    draw(&mut canard, WINDOW).await;
    assert!(unread_there(client, id, Some(&topic)).await.is_empty());
    assert!(shown(&canard).is_empty());
    let is_hidden = |it: &&unread::Message| canard.orgs[0].unread.hidden.is_hidden(it.id);
    let left = newcomer.early.iter().filter(is_hidden).count();
    assert_eq!(left, newcomer.early.len() - hidden.len());
    // It is only reported once.
    let _ = newcomer.server.requests();
    draw(&mut canard, WINDOW).await;
    assert!(!has_reported(&newcomer));
}

#[tokio::test]
async fn what_is_hidden_is_read_only_as_far_as_the_person_came() {
    let (newcomer, mut canard, (id, topic), hidden) = latecomer().await;
    let last = *hidden.first().unwrap();
    let place = chat::Place::topic(id, topic.as_str());
    let read = canard.orgs[0].read(&place, last);
    for message in testing::finish(read).await {
        let _ = canard.orgs[0].update(org::Message::Unread(message), fixture::NOW);
    }
    let left = unread_there(&newcomer.client, id, Some(&topic)).await;
    assert_eq!(left, hidden.into_iter().filter(|it| *it > last).collect());
}

#[tokio::test]
async fn hidden_messages_stay_hidden_if_the_server_was_not_told_that_they_were_read() {
    let (newcomer, mut canard, (id, topic), hidden) = latecomer().await;
    newcomer.server.set("changes", "fail").unwrap();
    let place = chat::Place::topic(id, topic.as_str());
    let read = canard.orgs[0].read(&place, i64::MAX);
    for message in testing::finish(read).await {
        // The app tries again after a pause. The test doesn't wait for that.
        let _ = canard.orgs[0].update(org::Message::Unread(message), fixture::NOW);
    }
    assert_eq!(
        unread_there(&newcomer.client, id, Some(&topic)).await,
        hidden
    );
    let canard = added(&newcomer.client).await;
    assert!(shown(&canard).is_empty());
}

#[tokio::test]
async fn marking_as_read_covers_what_is_hidden() {
    for old in ["false", "true"] {
        let (newcomer, mut canard, (id, topic), hidden) = latecomer().await;
        newcomer.server.set("old", old).unwrap();
        reconnect(&mut canard).await;
        let client = newcomer.client.clone();
        let mark = |read| panes(panes::Message::Context(context::Message::Send(read)));
        let thread = newcomer.early.iter().map(topic_of);
        let thread = thread.filter(|(_, it)| !it.is_empty()).min().unwrap();
        let place = chat::Place::topic(thread.0, thread.1.as_str());
        finish(&mut canard, mark(context::Request::Read(place))).await;
        let left = unread_there(&client, thread.0, Some(&thread.1)).await;
        assert!(left.is_empty(), "a thread, old: {old}");

        let before = unread_there(&client, id, None).await;
        assert!(before.is_superset(&hidden), "{topic} is not read yet");
        let read = context::Request::Read(chat::Place::channel(id));
        finish(&mut canard, mark(read)).await;
        let left = unread_there(&client, id, None).await;
        assert!(left.is_empty(), "a channel, old: {old}");

        finish(&mut canard, mark(context::Request::ReadChannels)).await;
        for stream in canard.orgs[0].streams.clone() {
            let left = unread_there(&client, stream.id, None).await;
            assert!(left.is_empty(), "all channels, old: {old}");
        }
    }
}

#[tokio::test]
async fn opening_an_organization_marks_nothing_as_read() {
    for old in ["false", "true"] {
        let newcomer = Newcomer::new(old).await;
        let mut canard = added(&newcomer.client).await;
        reconnect(&mut canard).await;
        draw(&mut canard, WINDOW).await;
        let _ = added(&newcomer.client).await;
        assert!(!has_reported(&newcomer), "old: {old}");
    }
}
