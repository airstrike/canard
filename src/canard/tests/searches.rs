//! Tests of the message search, against a fake server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::api::search::Scope;
use canard_client::event_queue::{Event, Signal};

use super::harness::{draw, finish, receive, session, visit};
use super::*;
use crate::panes::search;

const DRAFTING: i64 = 2;
const BUOY_LOG: i64 = 11;
const NARROW: (f32, f32) = (900.0, 900.0);
/// The position of the search field in a wide window, and in a narrow one.
const IN_HEADER: (f32, f32) = (1050.0, testing::TITLE_BAR + 25.0);
const IN_PANEL: (f32, f32) = (750.0, testing::TITLE_BAR + 73.0);
const OLDER: &str = "You're Viewing Older Messages";

fn say(message: search::Message) -> Message {
    panes(panes::Message::Search(message))
}

/// Type this text into the search field and press Enter.
async fn find(canard: &mut Canard, words: &str) {
    finish(canard, say(search::Message::Type(words.into()))).await;
    finish(canard, say(search::Message::Submit)).await;
}

fn state(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// Click what `target` finds in a window of this size, and handle everything
/// that follows.
async fn press_in(canard: &mut Canard, target: &'static str, size: (f32, f32)) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), size);
        testing::wait(&mut ui);
        ui.click(target).unwrap();
        ui.into_messages().collect()
    };
    for message in messages {
        finish(canard, message).await;
    }
}

/// Click the button for the members list. It is found by its position, because
/// groups in the rail have the same icon.
async fn press_members(canard: &mut Canard) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        testing::click(&mut ui, WINDOW.0 - 258.0, IN_HEADER.1);
        ui.into_messages().collect()
    };
    assert!(!messages.is_empty());
    for message in messages {
        finish(canard, message).await;
    }
}

/// All texts in a window of this size.
fn words(canard: &Canard, size: (f32, f32)) -> Vec<String> {
    let mut ui = testing::view(canard.view(), size);
    testing::wait(&mut ui);
    testing::words(&mut ui)
}

/// Whether there is an empty search field at this position.
fn has_field(canard: &Canard, size: (f32, f32), (x, y): (f32, f32)) -> bool {
    let mut ui = testing::view(canard.view(), size);
    testing::wait(&mut ui);
    testing::click(&mut ui, x, y);
    ui.typewrite("s");
    let mut messages = ui.into_messages();
    messages.any(|message| match message {
        Message::Org {
            msg: org::Message::Panes(panes::Message::Header(panes::header::Message::Search(typed))),
            ..
        }
        | Message::Org {
            msg: org::Message::Panes(panes::Message::Search(typed)),
            ..
        } => matches!(typed, search::Message::Type(words) if words == "s"),
        _ => false,
    })
}

fn has(canard: &Canard, size: (f32, f32), text: &str) -> bool {
    words(canard, size).iter().any(|words| words.contains(text))
}

/// The ids of the messages in the logbook that mention an otter, newest first.
async fn otters(canard: &Canard) -> Vec<i64> {
    let client = canard.orgs[0].client.clone();
    let page = api::search::search(&client, &Scope::Channels, "otter pillow", None).await;
    let found = page.unwrap().found.into_iter();
    found.map(|found| found.message.id).collect()
}

fn spot(place: &chat::Place) -> chat::Spot {
    let place = place.clone();
    let pane = chat::Pane::Main;
    chat::Spot { place, pane }
}

fn go_to(id: i64) -> Message {
    let place = chat::Place::topic(BUOY_LOG, "");
    say(search::Message::Choose { place, id })
}

#[tokio::test]
async fn results_replace_the_members_until_the_search_is_closed() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, DRAFTING).await;
    assert!(has(&canard, WINDOW, "Offline"));
    assert!(has_field(&canard, WINDOW, IN_HEADER));

    find(&mut canard, "otter pillow").await;
    assert!(has(&canard, WINDOW, "#buoy-log"));
    assert!(!has(&canard, WINDOW, "Offline"));

    press_in(&mut canard, testing::symbol("x"), WINDOW).await;
    assert!(has(&canard, WINDOW, "Offline"), "as they were");
    assert!(!has(&canard, WINDOW, "#buoy-log"));
    assert!(has_field(&canard, WINDOW, IN_HEADER), "the field is empty");

    // The button for the members list also closes the results and shows the
    // members again.
    find(&mut canard, "otter pillow").await;
    press_members(&mut canard).await;
    assert!(has(&canard, WINDOW, "Offline"));
}

#[tokio::test]
async fn escape_closes_a_search_and_leaves_hidden_members_hidden() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, DRAFTING).await;
    press_members(&mut canard).await;
    assert!(!has(&canard, WINDOW, "Offline"));
    find(&mut canard, "otter pillow").await;
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.tap_key(keyboard::key::Named::Escape);
        ui.into_messages().collect()
    };
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert!(!has(&canard, WINDOW, "#buoy-log"));
    assert!(!has(&canard, WINDOW, "Offline"));
}

#[tokio::test]
async fn a_search_can_find_nothing_or_fail() {
    let (server, mut canard) = session().await;
    visit(&mut canard, DRAFTING).await;
    find(&mut canard, "zyzzyva").await;
    assert!(has(&canard, WINDOW, "No results"));

    drop(server);
    find(&mut canard, "otter").await;
    assert!(!has(&canard, WINDOW, "No results"));
    assert!(has(&canard, WINDOW, "Couldn't load results."));
    assert!(has(&canard, WINDOW, "Retry"));
}

#[tokio::test]
async fn more_results_load_at_the_end_of_the_list() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, DRAFTING).await;
    find(&mut canard, "battery").await;
    let tall = (1200.0, 30_000.0);
    let count = |canard: &Canard| {
        let words = words(canard, tall).into_iter();
        words.filter(|words| words.starts_with('#')).count()
    };
    assert_eq!(count(&canard), 25);
    draw(&mut canard, tall).await;
    assert!(count(&canard) > 100);
}

#[tokio::test]
async fn a_result_opens_among_the_messages_around_it() {
    let (_server, mut canard) = session().await;
    let old = *otters(&canard).await.last().unwrap();
    visit(&mut canard, DRAFTING).await;
    find(&mut canard, "otter pillow").await;
    finish(&mut canard, go_to(old)).await;
    let place = state(&canard).conversation_in(chat::Pane::Main).unwrap();
    assert_eq!(place, chat::Place::topic(BUOY_LOG, ""));
    let ids = |canard: &Canard| {
        let messages = state(canard).chat.passage_messages().iter();
        messages.map(|message| message.id).collect::<Vec<_>>()
    };
    let around = ids(&canard);
    assert!(around.contains(&old));
    assert!(around.len() <= 51);
    assert!(has(&canard, WINDOW, OLDER));
    assert!(has(&canard, WINDOW, "#buoy-log"), "the results stay");

    // Newer messages can be loaded from there.
    let near = chat::Message::Near(chat::Part::Newer);
    finish(&mut canard, chat(near)).await;
    let more = ids(&canard);
    assert!(more.len() > around.len());
    assert!(more.starts_with(&around));

    // A new message doesn't show while older messages are open.
    let newest = *more.last().unwrap();
    let mut message = fixture::message(newest + 100_000, 8, "", canard.now, "Just now");
    message.stream_id = Some(BUOY_LOG);
    receive(&mut canard, Signal::Dispatch(Event::Message(message))).await;
    assert!(!has(&canard, WINDOW, "Just now"));

    press_in(&mut canard, "Jump to Present", WINDOW).await;
    assert!(!has(&canard, WINDOW, OLDER));
    assert!(has(&canard, WINDOW, "Just now"));
    assert!(ids(&canard).is_empty());
}

#[tokio::test]
async fn scrolling_down_from_a_result_reaches_the_latest_message() {
    let (_server, mut canard) = session().await;
    let old = *otters(&canard).await.last().unwrap();
    visit(&mut canard, BUOY_LOG).await;
    finish(&mut canard, go_to(old)).await;
    for _ in 0..12 {
        let near = chat::Message::Near(chat::Part::Newer);
        finish(&mut canard, chat(near)).await;
    }
    assert!(
        !has(&canard, WINDOW, OLDER),
        "nothing is between any longer"
    );
    let known = state(&canard)
        .chat
        .messages(&chat::Base::Channel(BUOY_LOG))
        .iter();
    let known = known.filter(|message| message.topic.is_empty());
    let known: Vec<i64> = known.map(|message| message.id).collect();
    let since = known.iter().position(|id| *id == old).unwrap();
    let client = canard.orgs[0].client.clone();
    let narrow = api::message::topic_narrow(&client, BUOY_LOG, "");
    let range = api::message::Range {
        anchor: api::message::Anchor::Message(old),
        ..api::message::Range::oldest(&narrow, 1000)
    };
    let all = api::message::get(&client, range).await;
    let all: Vec<i64> = all.unwrap().messages.iter().map(|it| it.id).collect();
    assert_eq!(known[since..], all, "there is no gap");
}

#[tokio::test]
async fn the_message_of_a_result_is_highlighted_for_a_moment() {
    let (_server, mut canard) = session().await;
    let old = *otters(&canard).await.last().unwrap();
    visit(&mut canard, BUOY_LOG).await;
    let client = canard.orgs[0].client.clone();
    let place = chat::Place::topic(BUOY_LOG, "");
    let panes = canard.orgs[0].panes.as_mut().unwrap();
    let task = panes.chat.go_to(spot(&place), old, Some(&client));
    let answer = testing::finish(task).await.remove(0);
    let marking = canard.update(chat(answer));
    assert_eq!(state(&canard).chat.marked(), Some(old));
    for message in testing::finish(marking).await {
        finish(&mut canard, message).await;
    }
    assert_eq!(state(&canard).chat.marked(), None);
}

#[tokio::test]
async fn a_late_response_does_not_reopen_a_passage() {
    let (_server, mut canard) = session().await;
    let found = otters(&canard).await;
    visit(&mut canard, BUOY_LOG).await;
    let client = canard.orgs[0].client.clone();
    let place = chat::Place::topic(BUOY_LOG, "");
    let panes = canard.orgs[0].panes.as_mut().unwrap();
    let last = *found.last().unwrap();
    let first = panes.chat.go_to(spot(&place), found[0], Some(&client));
    let second = panes.chat.go_to(spot(&place), last, Some(&client));
    for task in [second, first] {
        for answer in testing::finish(task).await {
            let _ = canard.update(chat(answer));
        }
    }
    let messages = state(&canard).chat.passage_messages();
    assert!(messages.iter().any(|message| message.id == last));
    assert!(messages.iter().all(|message| message.id != found[0]));
}

#[tokio::test]
async fn changes_reach_the_messages_around_a_result() {
    const TEXT: &str = "A walrus, on a second look";

    let (_server, mut canard) = session().await;
    let old = *otters(&canard).await.last().unwrap();
    visit(&mut canard, BUOY_LOG).await;
    finish(&mut canard, go_to(old)).await;
    let event = Event::UpdateMessage {
        message_id: old,
        content: Some(TEXT.into()),
        rendered_content: None,
        topic: None,
        message_ids: Vec::new(),
        new_stream_id: None,
        stream_id: Some(BUOY_LOG),
        old_topic: None,
        is_whole_topic: false,
    };
    receive(&mut canard, Signal::Dispatch(event)).await;
    let message = state(&canard).chat.message(old).unwrap();
    assert_eq!(message.content, TEXT);
    let message_ids = vec![old];
    let event = Event::DeleteMessage { message_ids };
    receive(&mut canard, Signal::Dispatch(event)).await;
    assert!(state(&canard).chat.message(old).is_none());
}

/// The event for a message whose content or topic was changed.
fn updated(id: i64, ids: &[i64], content: Option<&str>, topic: Option<&str>) -> Signal {
    Signal::Dispatch(Event::UpdateMessage {
        message_id: id,
        content: content.map(str::to_owned),
        rendered_content: content.map(|words| format!("<p>{words}</p>")),
        topic: topic.map(str::to_owned),
        message_ids: ids.to_vec(),
        new_stream_id: None,
        stream_id: Some(BUOY_LOG),
        old_topic: topic.map(|_| String::new()),
        is_whole_topic: topic.is_some(),
    })
}

/// The conversation and message that each result opens.
fn choices(canard: &Canard) -> Vec<(chat::Place, i64)> {
    let found = state(canard).search.found();
    let lead = |it: &canard_model::message::Message| {
        let place = chat::Place::topic(it.stream_id.unwrap(), &it.topic);
        (place, it.id)
    };
    found.map(lead).collect()
}

#[tokio::test]
async fn results_follow_what_happens_to_their_messages() {
    let (_server, mut canard) = session().await;
    let found = otters(&canard).await;
    assert!(found.len() > 1);
    visit(&mut canard, DRAFTING).await;
    find(&mut canard, "otter pillow").await;

    let moved = updated(found[0], &found, None, Some("Otters"));
    receive(&mut canard, moved).await;
    let place = chat::Place::topic(BUOY_LOG, "Otters");
    let expected: Vec<_> = found.iter().map(|id| (place.clone(), *id)).collect();
    assert_eq!(choices(&canard), expected);
    assert!(has(&canard, WINDOW, "#buoy-log \u{203a} Otters"));

    let edited = updated(found[0], &[], Some("A walrus, no otter"), None);
    receive(&mut canard, edited).await;
    assert!(has(&canard, WINDOW, "A walrus"));

    let message_ids = vec![found[0]];
    let deleted = Event::DeleteMessage { message_ids };
    receive(&mut canard, Signal::Dispatch(deleted)).await;
    assert!(!has(&canard, WINDOW, "A walrus"));
    assert_eq!(choices(&canard), expected[1..]);
}

#[tokio::test]
async fn changes_are_applied_to_an_older_response() {
    let (_server, mut canard) = session().await;
    let found = otters(&canard).await;
    visit(&mut canard, DRAFTING).await;
    finish(
        &mut canard,
        say(search::Message::Type("otter pillow".into())),
    )
    .await;
    let task = canard.update(say(search::Message::Submit));
    let answers = testing::finish(task).await;

    let moved = updated(found[0], &found, None, Some("Otters"));
    receive(&mut canard, moved).await;
    let edited = updated(found[0], &[], Some("A walrus"), None);
    receive(&mut canard, edited).await;
    let message_ids = vec![found[1]];
    let deleted = Event::DeleteMessage { message_ids };
    receive(&mut canard, Signal::Dispatch(deleted)).await;

    for answer in answers {
        finish(&mut canard, answer).await;
    }
    let choices = choices(&canard);
    assert_eq!(choices.len(), found.len() - 1);
    let place = chat::Place::topic(BUOY_LOG, "Otters");
    assert!(
        choices
            .iter()
            .all(|(there, id)| *there == place && *id != found[1])
    );
    assert!(has(&canard, WINDOW, "A walrus"));
}

#[tokio::test]
async fn a_message_that_was_edited_since_it_was_read_shows_its_new_text() {
    const TEXT: &str = "A walrus, on a second look";

    let (server, mut canard) = session().await;
    let old = *otters(&canard).await.last().unwrap();
    visit(&mut canard, DRAFTING).await;
    finish(&mut canard, go_to(old)).await;
    assert!(!has(&canard, WINDOW, TEXT));
    visit(&mut canard, DRAFTING).await;
    // The author edits the message.
    let author = {
        let org = &canard.orgs[0];
        let page = api::message::by_ids(&org.client, &[old]).await.unwrap();
        let author = org.users.iter().find(|it| it.id == page[0].sender_id);
        let author = author.unwrap();
        let key = format!("fa4e{:028x}", author.id);
        canard_client::Client::new(server.url(), &author.email, key)
    };
    api::message::edit(&author, old, TEXT).await.unwrap();
    receive(&mut canard, updated(old, &[], Some(TEXT), None)).await;
    finish(&mut canard, go_to(old)).await;
    let content = |canard: &Canard| {
        let panes = state(canard);
        panes.chat.message(old).unwrap().content.clone()
    };
    assert_eq!(content(&canard), TEXT);
    assert!(has(&canard, WINDOW, TEXT));

    // A response can be older than an edit that arrived before it.
    const LATER: &str = "Only a buoy";
    visit(&mut canard, DRAFTING).await;
    let task = canard.update(go_to(old));
    let answers = testing::finish(task).await;
    receive(&mut canard, updated(old, &[], Some(LATER), None)).await;
    for answer in answers {
        finish(&mut canard, answer).await;
    }
    assert_eq!(content(&canard), LATER);
    assert!(has(&canard, WINDOW, LATER));
}

#[tokio::test]
async fn a_narrow_window_has_an_icon_that_opens_the_field() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, DRAFTING).await;
    assert!(!has_field(&canard, NARROW, IN_PANEL));
    press_in(&mut canard, testing::symbol("search"), NARROW).await;
    assert!(has_field(&canard, NARROW, IN_PANEL));
    find(&mut canard, "otter pillow").await;
    assert!(has(&canard, NARROW, "#buoy-log"));

    // In a narrow window, the results close when one is opened, but they are
    // kept.
    let newest = otters(&canard).await[0];
    finish(&mut canard, go_to(newest)).await;
    assert!(!has(&canard, NARROW, "#buoy-log"));
    press_in(&mut canard, testing::symbol("search"), NARROW).await;
    assert!(has(&canard, NARROW, "#buoy-log"));
}

#[tokio::test]
async fn a_topic_beside_its_channel_and_a_search_take_turns() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, BUOY_LOG).await;
    find(&mut canard, "otter pillow").await;
    let storm = chat::Message::SelectTopic("Storm of the 9th".into());
    finish(&mut canard, chat(storm)).await;
    assert!(!state(&canard).search.is_shown(window::Room::Beside));
    let open = search::Message::Open(window::Room::Beside);
    finish(&mut canard, say(open)).await;
    assert_eq!(state(&canard).chat.pane(), chat::Pane::Main);
    assert!(has_field(&canard, WINDOW, IN_HEADER));
}

/// Saves pictures of the header and of a search.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = session().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        for scale in [1_u8, 2] {
            let (view, theme) = (canard.view(), canard.theme());
            let picture = testing::picture(view, size, None, &theme, f32::from(scale));
            let path = folder.join(format!("{name}@{scale}x.png"));
            let (width, height) = (picture.width, picture.height);
            let format = image::ColorType::Rgba8;
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        }
    };
    let wide = (1400.0, 900.0);
    visit(&mut canard, DRAFTING).await;
    draw(&mut canard, wide).await;
    save("header", &canard, wide);
    save("header-narrow", &canard, NARROW);
    find(&mut canard, "trim").await;
    save("results", &canard, wide);
    find(&mut canard, "zyzzyva").await;
    save("none", &canard, wide);
    find(&mut canard, "otter pillow").await;
    let oldest = *otters(&canard).await.last().unwrap();
    let opened = canard.update(go_to(oldest));
    for message in testing::finish(opened).await {
        // The message is still highlighted.
        let _ = canard.update(message);
    }
    save("opened", &canard, wide);
    let open = search::Message::Open(window::Room::Over);
    finish(&mut canard, say(open)).await;
    save("results-narrow", &canard, NARROW);
}
