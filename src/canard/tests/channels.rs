//! Tests of channels that change while they are open, against a fake server.

use canard_client::event_queue::{Event, Signal, channel};

use super::harness::{finish, patch, receive, session, visit};
use super::*;
use crate::panes::context::{self, Target};

const GENERAL: i64 = 2;
const HELP: i64 = 6;

fn context(message: context::Message) -> Message {
    panes(panes::Message::Context(message))
}

/// Click the last text with these words, and handle everything that follows.
async fn press_last(canard: &mut Canard, words: &str) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        testing::click_last(&mut ui, words);
        ui.into_messages().collect()
    };
    for message in messages {
        finish(canard, message).await;
    }
}

async fn rename(canard: &Canard, id: i64, name: &str) {
    let client = &canard.orgs[0].client;
    patch(client, &format!("streams/{id}"), &[("new_name", name)]).await;
}

fn name(canard: &Canard, id: i64) -> String {
    let streams = canard.orgs[0].streams.iter();
    let mut names = streams.filter(|it| it.id == id).map(|it| it.name.clone());
    names.next().unwrap()
}

/// The channels that the user is subscribed to, according to the server.
async fn joined(canard: &Canard) -> Vec<i64> {
    let client = &canard.orgs[0].client;
    let streams = canard_client::api::stream::list_subscribed(client).await;
    streams.unwrap().iter().map(|stream| stream.id).collect()
}

fn renamed(stream_id: i64, name: &str) -> Signal {
    Signal::Dispatch(Event::Channel {
        stream_id,
        change: channel::Change::Name(name.into()),
    })
}

#[tokio::test]
async fn a_new_name_of_a_channel_shows_everywhere() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let target = context::Message::Open(Target::Channel(GENERAL));
    finish(&mut canard, context(target)).await;
    press_last(&mut canard, "Leave Channel").await;
    receive(&mut canard, renamed(GENERAL, "aardvarks")).await;
    assert!(shows(&canard, "aardvarks"));
    assert!(shows(&canard, "Are you sure you want to leave aardvarks?"));
    let streams = &canard.orgs[0].streams;
    assert_eq!(streams[0].name, "aardvarks", "they are sorted");
    canard.orgs[0].persist();
    let kept = crate::cache::load(&canard.orgs[0].account).unwrap();
    assert_eq!(kept.streams[0].name, "aardvarks");
}

#[tokio::test]
async fn a_channel_is_left_that_has_another_name_by_now() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let old = name(&canard, GENERAL);
    let target = context::Message::Open(Target::Channel(GENERAL));
    finish(&mut canard, context(target)).await;
    press_last(&mut canard, "Leave Channel").await;
    // Now another channel has the name that is shown in the dialog.
    rename(&canard, GENERAL, "aardvarks").await;
    rename(&canard, HELP, &old).await;
    press_last(&mut canard, "Leave Channel").await;
    let joined = joined(&canard).await;
    assert!(!joined.contains(&GENERAL) && joined.contains(&HELP));
}
