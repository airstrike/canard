//! Tests of changes on the server while the app is disconnected, against a fake
//! server.

use canard_client::event_queue::{Event, Signal};
use canard_client::{Client, api};
use ui::content::text_editor;

use super::harness::{finish, patch, receive, session, visit};
use super::*;
use crate::panes::relocation::Topic;
use crate::panes::search;

const GENERAL: i64 = 2;
const HELP: i64 = 6;

/// An app with a topic open in a pane. The topic has one message, and a draft
/// of an answer.
async fn reading(pane: chat::Pane) -> (fake::Server, Canard, Client, i64) {
    let (server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
    let id = id.unwrap();
    visit(&mut canard, GENERAL).await;
    let open = match pane {
        chat::Pane::Main => panes::Message::Sidebar(sidebar::Message::SelectTopic {
            stream_id: GENERAL,
            topic: "boats".into(),
        }),
        chat::Pane::Beside => panes::Message::Chat(chat::Message::SelectTopic("boats".into())),
    };
    finish(&mut canard, panes(open)).await;
    finish(&mut canard, write(pane, typed("an answer"))).await;
    (server, canard, client, id)
}

fn write(pane: chat::Pane, message: chat::composer::Message) -> Message {
    let message = chat::Message::Composer(message);
    panes(match pane {
        chat::Pane::Main => panes::Message::Chat(message),
        chat::Pane::Beside => panes::Message::Beside(message),
    })
}

fn typed(words: &str) -> chat::composer::Message {
    let paste = text_editor::Edit::Paste(std::sync::Arc::new(words.to_owned()));
    chat::composer::Message::Typed(text_editor::Action::Edit(paste))
}

/// Connect to the server again, after the event queue expired.
async fn reconnect(canard: &mut Canard) {
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(canard, connected.unwrap()).await;
}

fn state(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// Move a message, or its whole topic, to another topic, which can be in
/// another channel. `mode` is Zulip's `propagate_mode`.
async fn move_to(client: &Client, id: i64, mode: &str, to: (i64, &str)) {
    let (channel, topic) = to;
    let channel = channel.to_string();
    let fields = [
        ("propagate_mode", mode),
        ("stream_id", &channel),
        ("topic", topic),
    ];
    patch(client, &format!("messages/{id}"), &fields).await;
}

/// The content of the newest message in a topic. `None` if the topic has none.
async fn newest(client: &Client, stream_id: i64, topic: &str) -> Option<String> {
    let newest = api::message::newest_of_topic(client, stream_id, topic).await;
    newest.unwrap().map(|message| message.content)
}

#[tokio::test]
async fn a_topic_that_was_renamed_meanwhile_is_still_open_with_its_draft() {
    for pane in [chat::Pane::Main, chat::Pane::Beside] {
        let (_server, mut canard, client, id) = reading(pane).await;
        api::message::rename_topic(&client, id, "ships")
            .await
            .unwrap();
        reconnect(&mut canard).await;

        let panes = state(&canard);
        let ships = chat::Place::topic(GENERAL, "ships");
        assert_eq!(
            panes.spot(),
            Some(chat::Spot {
                place: ships.clone(),
                pane
            })
        );
        assert_eq!(panes.chat.composer.text(&ships).text().trim(), "an answer");
        assert_eq!(panes.chat.message(id).unwrap().topic, "ships".into());

        let submit = chat::composer::Message::Submit(ships);
        finish(&mut canard, write(pane, submit)).await;
        assert_eq!(newest(&client, GENERAL, "boats").await, None);
        assert_eq!(
            newest(&client, GENERAL, "ships").await.unwrap(),
            "an answer"
        );
    }
}

#[tokio::test]
async fn a_topic_that_went_to_another_channel_meanwhile_is_open_there() {
    for pane in [chat::Pane::Main, chat::Pane::Beside] {
        let (_server, mut canard, client, id) = reading(pane).await;
        move_to(&client, id, "change_all", (HELP, "ships")).await;
        reconnect(&mut canard).await;

        let panes = state(&canard);
        let ships = chat::Place::topic(HELP, "ships");
        assert_eq!(
            panes.spot(),
            Some(chat::Spot {
                place: ships.clone(),
                pane
            })
        );
        assert_eq!(panes.chat.composer.text(&ships).text().trim(), "an answer");
    }
}

#[tokio::test]
async fn a_topic_that_only_lost_a_message_meanwhile_stays_open() {
    let pane = chat::Pane::Main;
    let (_server, mut canard, client, id) = reading(pane).await;
    let other = api::message::send(&client, GENERAL, "boats", "all aboard").await;
    let other = other.unwrap();
    reconnect(&mut canard).await;
    move_to(&client, other, "change_one", (GENERAL, "ships")).await;
    reconnect(&mut canard).await;

    let panes = state(&canard);
    let boats = chat::Place::topic(GENERAL, "boats");
    assert_eq!(panes.place(), Some(boats));
    assert_eq!(panes.chat.message(id).unwrap().topic, "boats".into());
}

#[tokio::test]
async fn search_results_are_loaded_again_after_a_reconnect() {
    let (_server, mut canard, client, id) = reading(chat::Pane::Main).await;
    let say = |message| panes(panes::Message::Search(message));
    finish(&mut canard, say(search::Message::Type("ahoy".into()))).await;
    finish(&mut canard, say(search::Message::Submit)).await;
    let topics = |canard: &Canard| -> Vec<String> {
        let found = state(canard).search.found();
        found.map(|it| it.topic.to_string()).collect()
    };
    assert_eq!(topics(&canard), ["boats"]);
    visit(&mut canard, HELP).await;
    api::message::send(&client, GENERAL, "tea", "ahoy")
        .await
        .unwrap();
    move_to(&client, id, "change_one", (GENERAL, "ships")).await;
    reconnect(&mut canard).await;
    assert_eq!(topics(&canard), ["tea", "ships"]);
}

#[tokio::test]
async fn a_draft_follows_a_topic_that_is_not_open() {
    let (_server, mut canard, client, id) = reading(chat::Pane::Main).await;
    visit(&mut canard, HELP).await;
    api::message::rename_topic(&client, id, "ships")
        .await
        .unwrap();
    reconnect(&mut canard).await;
    let ships = chat::Place::topic(GENERAL, "ships");
    let draft = state(&canard).chat.composer.text(&ships).text();
    assert_eq!(draft.trim(), "an answer");
}

/// Open a topic of the channel, and type a draft there.
async fn write_in(canard: &mut Canard, topic: &str, words: &str) {
    let select = chat::Message::SelectTopic(topic.into());
    finish(canard, panes(panes::Message::Chat(select))).await;
    finish(canard, write(chat::Pane::Beside, typed(words))).await;
}

/// An app with a draft in each of these topics, which have one message each.
async fn writing(topics: &[&str]) -> (fake::Server, Canard, Client, Vec<i64>) {
    let (server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let mut ids = Vec::new();
    for topic in topics {
        let id = api::message::send(&client, GENERAL, topic, topic).await;
        ids.push(id.unwrap());
    }
    visit(&mut canard, GENERAL).await;
    for topic in topics {
        write_in(&mut canard, topic, &format!("for {topic}")).await;
    }
    (server, canard, client, ids)
}

fn draft_in(canard: &Canard, topic: &str) -> String {
    let place = chat::Place::topic(GENERAL, topic);
    let text = state(canard).chat.composer.text(&place).text();
    text.trim().to_owned()
}

#[tokio::test]
async fn topics_that_took_the_names_of_others_meanwhile_keep_their_drafts() {
    // The first topic is renamed, and the second one gets its name. This is
    // tested with both alphabetical orders.
    for [first, second, free] in [["b", "a", "c"], ["b", "c", "a"]] {
        let (_server, mut canard, client, ids) = writing(&[first, second]).await;
        api::message::rename_topic(&client, ids[0], free)
            .await
            .unwrap();
        api::message::rename_topic(&client, ids[1], first)
            .await
            .unwrap();
        reconnect(&mut canard).await;
        assert_eq!(draft_in(&canard, free), format!("for {first}"));
        assert_eq!(draft_in(&canard, first), format!("for {second}"));
        assert_eq!(draft_in(&canard, second), "");
        let open = state(&canard).place();
        assert_eq!(open, Some(chat::Place::topic(GENERAL, first)));
        let chat = &state(&canard).chat;
        assert_eq!(chat.message(ids[0]).unwrap().topic, free.into());
        assert_eq!(chat.message(ids[1]).unwrap().topic, first.into());
    }
}

#[tokio::test]
async fn topics_that_changed_places_meanwhile_do_not_mix_their_drafts() {
    let (_server, mut canard, client, ids) = writing(&["boats", "ships"]).await;
    for (id, topic) in [(0, "other"), (1, "boats"), (0, "ships")] {
        api::message::rename_topic(&client, ids[id], topic)
            .await
            .unwrap();
    }
    reconnect(&mut canard).await;
    // The app can't tell whether the whole topic was moved, so the drafts stay.
    assert_eq!(draft_in(&canard, "boats"), "for boats");
    assert_eq!(draft_in(&canard, "ships"), "for ships");
    let open = state(&canard).place();
    assert_eq!(open, Some(chat::Place::topic(GENERAL, "ships")));
}

#[tokio::test]
async fn a_topic_that_lost_its_ends_meanwhile_stays_open_with_its_draft() {
    let (_server, mut canard, client, id) = reading(chat::Pane::Main).await;
    let mut ids = vec![id];
    for number in 0..5 {
        let words = format!("{number}");
        let id = api::message::send(&client, GENERAL, "boats", &words).await;
        ids.push(id.unwrap());
    }
    reconnect(&mut canard).await;
    for index in [0, 1, 4, 5] {
        move_to(&client, ids[index], "change_one", (GENERAL, "ships")).await;
    }
    reconnect(&mut canard).await;
    let boats = chat::Place::topic(GENERAL, "boats");
    assert_eq!(state(&canard).place(), Some(boats));
    assert_eq!(draft_in(&canard, "boats"), "an answer");
    assert_eq!(draft_in(&canard, "ships"), "");
}

#[tokio::test]
async fn a_new_topic_with_the_old_name_is_not_the_one_that_was_renamed() {
    let (_server, mut canard, client, id) = reading(chat::Pane::Main).await;
    api::message::rename_topic(&client, id, "ships")
        .await
        .unwrap();
    let new = api::message::send(&client, GENERAL, "boats", "another").await;
    reconnect(&mut canard).await;
    assert_eq!(draft_in(&canard, "ships"), "an answer");
    assert_eq!(draft_in(&canard, "boats"), "");
    let ships = chat::Place::topic(GENERAL, "ships");
    assert_eq!(state(&canard).place(), Some(ships));
    let chat = &state(&canard).chat;
    assert_eq!(chat.message(new.unwrap()).unwrap().topic, "boats".into());
    assert_eq!(chat.message(id).unwrap().topic, "ships".into());
}

#[tokio::test]
async fn a_message_that_failed_stays_when_its_topic_goes_out_of_reach() {
    let (server, mut canard, client, id) = reading(chat::Pane::Main).await;
    server.set("sends", "once").unwrap();
    let submit = chat::composer::Message::Submit(chat::Place::topic(GENERAL, "boats"));
    finish(&mut canard, write(chat::Pane::Main, submit)).await;
    finish(&mut canard, write(chat::Pane::Main, typed("a draft"))).await;
    assert!(shows(&canard, "Retry"));
    api::stream::leave(&client, HELP).await.unwrap();
    canard.orgs[0].streams.retain(|stream| stream.id != HELP);
    let moved = Event::UpdateMessage {
        message_id: id,
        content: None,
        rendered_content: None,
        topic: None,
        message_ids: vec![id],
        new_stream_id: Some(HELP),
        stream_id: Some(GENERAL),
        old_topic: Some("boats".into()),
        is_whole_topic: true,
    };
    receive(&mut canard, Signal::Dispatch(moved)).await;
    assert!(shows(&canard, "an answer"), "the failed one is in sight");
    let boats = chat::Place::topic(GENERAL, "boats");
    assert_eq!(state(&canard).place(), Some(boats));
    assert_eq!(draft_in(&canard, "boats"), "a draft");
    // Both messages are sent to the topic that the header and the composer
    // show.
    server.set("sends", "ok").unwrap();
    push(&mut canard, "Retry").await;
    let sent = newest(&client, GENERAL, "boats").await;
    assert_eq!(sent.as_deref(), Some("an answer"));
}

/// Click a button, and handle everything that follows.
async fn push(canard: &mut Canard, words: &'static str) {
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

#[tokio::test]
async fn a_retry_finds_what_arrived_before_its_topic_was_renamed() {
    let (server, mut canard, client, id) = reading(chat::Pane::Main).await;
    server.set("sends", "lost").unwrap();
    let submit = chat::composer::Message::Submit(chat::Place::topic(GENERAL, "boats"));
    finish(&mut canard, write(chat::Pane::Main, submit)).await;
    api::message::rename_topic(&client, id, "ships")
        .await
        .unwrap();
    // The app doesn't know about the new name yet.
    push(&mut canard, "Retry").await;
    assert_eq!(newest(&client, GENERAL, "boats").await, None);
    assert_eq!(
        newest(&client, GENERAL, "ships").await.unwrap(),
        "an answer"
    );
}

/// Move a whole topic from the forum to another channel, and let the app handle
/// the event. If `is_lost`, the user is not subscribed to that channel.
async fn move_live(canard: &mut Canard, client: &Client, id: i64, to: Topic, is_lost: bool) {
    move_to(client, id, "change_all", (to.stream_id, to.name.as_str())).await;
    if is_lost {
        api::stream::leave(client, to.stream_id).await.unwrap();
        let streams = &mut canard.orgs[0].streams;
        streams.retain(|it| it.id != to.stream_id);
    }
    let moved = Event::UpdateMessage {
        message_id: id,
        content: None,
        rendered_content: None,
        topic: Some(to.name),
        message_ids: vec![id],
        new_stream_id: Some(to.stream_id),
        stream_id: Some(HELP),
        old_topic: Some("boats".into()),
        is_whole_topic: true,
    };
    receive(canard, Signal::Dispatch(moved)).await;
}

/// An app with a post of a forum open in a pane, with a message that failed to
/// send and a draft.
async fn in_a_post(pane: chat::Pane) -> (fake::Server, Canard, Client, i64) {
    let (server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let id = api::message::send(&client, HELP, "boats", "ahoy").await;
    visit(&mut canard, HELP).await;
    let topic = "boats".into();
    let open = match pane {
        chat::Pane::Main => panes::Message::Sidebar(sidebar::Message::SelectTopic {
            stream_id: HELP,
            topic,
        }),
        chat::Pane::Beside => panes::Message::Chat(chat::Message::SelectTopic(topic)),
    };
    finish(&mut canard, panes(open)).await;
    server.set("sends", "once").unwrap();
    let submit = chat::composer::Message::Submit(chat::Place::topic(HELP, "boats"));
    finish(&mut canard, write(pane, typed("an answer"))).await;
    finish(&mut canard, write(pane, submit)).await;
    finish(&mut canard, write(pane, typed("a draft"))).await;
    (server, canard, client, id.unwrap())
}

/// Whether the open channel shows its posts.
fn shows_posts(canard: &Canard) -> bool {
    let org = &canard.orgs[0];
    let panes = state(canard);
    let open = org.streams.iter().find(|it| it.id == HELP).unwrap();
    assert_eq!(panes.sidebar.channel(), Some(HELP));
    panes.lists(org, open)
}

#[tokio::test]
async fn whoever_reads_a_topic_goes_along_to_another_channel() {
    for pane in [chat::Pane::Main, chat::Pane::Beside] {
        let (_server, mut canard, client, id) = in_a_post(pane).await;
        let to = Topic::new(GENERAL, "ships");
        move_live(&mut canard, &client, id, to, false).await;
        let ships = chat::Place::topic(GENERAL, "ships");
        let spot = chat::Spot { place: ships, pane };
        assert_eq!(state(&canard).spot(), Some(spot));
        assert_eq!(draft_in(&canard, "ships"), "a draft");
        assert!(shows(&canard, "ahoy"));
        assert!(shows(&canard, "an answer"));
        push(&mut canard, "Retry").await;
        let sent = newest(&client, GENERAL, "ships").await;
        assert_eq!(sent.unwrap(), "an answer");
    }
}

#[tokio::test]
async fn what_was_written_for_a_post_that_went_out_of_reach_stays_with_it() {
    for (pane, is_open) in [
        (chat::Pane::Main, true),
        (chat::Pane::Beside, true),
        (chat::Pane::Main, false),
    ] {
        let (_server, mut canard, client, id) = in_a_post(pane).await;
        if !is_open {
            visit(&mut canard, 12).await;
        }
        let to = Topic::new(GENERAL, "boats");
        move_live(&mut canard, &client, id, to, true).await;
        let boats = chat::Place::topic(HELP, "boats");
        if is_open {
            assert_eq!(state(&canard).place(), Some(boats.clone()));
        } else {
            visit(&mut canard, HELP).await;
            assert!(shows_posts(&canard));
            let select = sidebar::Message::SelectTopic {
                stream_id: HELP,
                topic: "boats".into(),
            };
            finish(&mut canard, panes(panes::Message::Sidebar(select))).await;
        }
        let draft = state(&canard).chat.composer.text(&boats).text();
        assert_eq!(draft.trim(), "a draft");
        assert!(shows(&canard, "an answer") && shows(&canard, "Retry"));
    }
}
