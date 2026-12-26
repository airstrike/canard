//! Tests of messages from the GitHub integration, which are shown as cards.

use std::path::PathBuf;

use canard_client::event_queue::{Event, Signal};

use super::harness::{draw, finish, receive, session, visit};
use super::views::{choose, state};
use super::*;
use crate::panes::sidebar::layouts::{Layout, View};

/// The channel that the integration posts to, and its topics.
const REPOSITORIES: i64 = 21;
const EVERYTHING: &str = "Everything";
const REQUEST: &str = "gauge-firmware / PR #44 Send late readings in one packet";

fn base() -> chat::Base {
    chat::Base::Channel(REPOSITORIES)
}

async fn select(canard: &mut Canard, topic: &str) {
    let thread = sidebar::Message::SelectTopic {
        stream_id: REPOSITORIES,
        topic: topic.into(),
    };
    finish(canard, panes(panes::Message::Sidebar(thread))).await;
}

/// An app with the topic open that contains every type of event.
async fn start() -> (fake::Server, Canard) {
    let (server, mut canard) = session().await;
    visit(&mut canard, REPOSITORIES).await;
    select(&mut canard, EVERYTHING).await;
    draw(&mut canard, WINDOW).await;
    (server, canard)
}

fn has(canard: &Canard, words: &str) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    testing::words(&mut ui).iter().any(|it| it.contains(words))
}

const CLOSED: &str =
    "[tidepool-workshop/gauge-firmware] Issue closed: #38 The battery lasts only nine days";
const MERGED: &str =
    "[tidepool-workshop/gauge-firmware] Pull request merged: #41 Sleep between readings";

#[tokio::test]
async fn an_event_is_a_card_whose_title_leads_to_github() {
    let (_server, canard) = start().await;
    assert!(shows(&canard, MERGED));
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click(CLOSED).unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    let address = "https://github.com/tidepool-workshop/gauge-firmware/issues/38";
    let is_link = |it: &Message| {
        matches!(
            it,
            Message::Org { msg: org::Message::Panes(panes::Message::Chat(chat::Message::LinkClicked(url))), .. }
                if url == address
        )
    };
    assert!(messages.iter().any(is_link), "{messages:?}");
}

#[tokio::test]
async fn a_card_does_not_depend_on_link_previews_and_has_none() {
    let (server, mut canard) = start().await;
    let previews = appearance::Message::Previews(false);
    let previews = settings::Message::Appearance(previews);
    finish(&mut canard, panes(panes::Message::Settings(previews))).await;
    assert!(shows(&canard, CLOSED));

    // The same text from a user is shown as a normal message, and its links
    // have previews.
    let known = state(&canard).chat.messages(&base());
    let closed = known.last().unwrap().clone();
    let copy = |client: &str, id| canard_model::message::Message {
        id,
        client: client.into(),
        content: closed.content.replace("#38", "#39"),
        ..closed.clone()
    };
    let asks = |server: &fake::Server| {
        let requests = server.requests().into_iter();
        requests.filter(|it| it.contains("/messages")).count()
    };
    let title = CLOSED.replace("#38", "#39");
    server.requests();
    let own = copy("website", closed.id + 1);
    receive(&mut canard, Signal::Dispatch(Event::Message(own))).await;
    assert!(!has(&canard, &title) && asks(&server) > 0);
    let event = copy("ZulipGitHubWebhook", closed.id + 2);
    receive(&mut canard, Signal::Dispatch(Event::Message(event))).await;
    assert!(has(&canard, &title));
    assert_eq!(asks(&server), 0);
}

#[tokio::test]
async fn a_card_changes_with_its_message() {
    let (_server, mut canard) = start().await;
    let closed = state(&canard)
        .chat
        .messages(&base())
        .last()
        .unwrap()
        .clone();
    for (content, is_card) in [
        (closed.content.replace("closed", "reopened"), true),
        ("Never mind.".to_owned(), false),
    ] {
        let event = Event::UpdateMessage {
            message_id: closed.id,
            content: Some(content),
            rendered_content: None,
            topic: None,
            message_ids: Vec::new(),
            new_stream_id: None,
            stream_id: Some(REPOSITORIES),
            old_topic: None,
            is_whole_topic: false,
        };
        receive(&mut canard, Signal::Dispatch(event)).await;
        assert!(!shows(&canard, CLOSED));
        assert_eq!(has(&canard, "Issue reopened: #38"), is_card);
        assert_eq!(has(&canard, "Never mind."), !is_card);
    }
}

#[tokio::test]
async fn cards_are_in_an_unrolled_channel_and_text_is_in_a_list() {
    let (_server, mut canard) = start().await;
    visit(&mut canard, REPOSITORIES).await;
    choose(&mut canard, REPOSITORIES, Some(View::Unrolled)).await;
    draw(&mut canard, WINDOW).await;
    assert!(has(&canard, "Created tag v2.3.0"));
    let list = View::Posts(Layout::List);
    choose(&mut canard, REPOSITORIES, Some(list)).await;
    draw(&mut canard, WINDOW).await;
    assert!(has(&canard, "priyasun pushed 1 commit to branch main."));
}

/// Saves pictures of the whole window, and of the cards in several themes:
/// `PREVIEW=<folder> cargo test -p canard integrations::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    const SIZE: (f32, f32) = (1200.0, 1440.0);

    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (_server, mut canard) = session().await;
    let save = |name: &str, canard: &Canard| {
        let picture = testing::picture(canard.view(), SIZE, None, &canard.theme(), 2.0);
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        let path = folder.join(format!("{name}.png"));
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    visit(&mut canard, REPOSITORIES).await;
    for (name, topic) in [("request", REQUEST), ("everything", EVERYTHING)] {
        select(&mut canard, topic).await;
        draw(&mut canard, SIZE).await;
        save(name, &canard);
    }
    for (name, view) in [
        ("unrolled", View::Unrolled),
        ("list", View::Posts(Layout::List)),
    ] {
        visit(&mut canard, REPOSITORIES).await;
        choose(&mut canard, REPOSITORIES, Some(view)).await;
        draw(&mut canard, SIZE).await;
        save(name, &canard);
    }
    choose(&mut canard, REPOSITORIES, None).await;
    select(&mut canard, EVERYTHING).await;
    draw(&mut canard, SIZE).await;
    for id in [
        "dark",
        "light",
        "paper-light",
        "canard",
        "classic-tokyo-night-storm",
    ] {
        let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(id.into()));
        canard
            .appearance
            .update(appearance::Message::Choose(choice));
        save(id, &canard);
    }
}
