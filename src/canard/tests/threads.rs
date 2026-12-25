//! Tests of threads in a chat: where they show, and how they are opened,
//! started and moved, against a fake server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::{Event, Signal, topic};
use canard_model::stream::topics;
use canard_model::topic::Visibility;
use ui::runtime::keyboard::key::Named;

use super::harness::{draw, finish, receive, session, visit};
use super::*;
use crate::panes::chat::{Pane, Place, composer};
use crate::panes::{forum, thread};

const ANNOUNCEMENTS: i64 = 1;
const GENERAL: i64 = 2;
const ENGINEERING: i64 = 4;
const RANDOM: i64 = 12;

/// The client of another user on the same server.
fn neighbour(canard: &Canard, id: i64, name: &str) -> Client {
    let url = canard.orgs[0].client.base_url();
    let key = format!("fa4e{id:028x}");
    Client::new(url, format!("{name}@tidepool.test"), key.as_str())
}

/// Send a message as another user, and let the app handle the event.
async fn say(canard: &mut Canard, by: &Client, stream_id: i64, topic: &str, words: &str) -> i64 {
    let id = api::message::send(by, stream_id, topic, words)
        .await
        .unwrap();
    let client = &canard.orgs[0].client;
    let sent = api::message::newest_of_topic(client, stream_id, topic).await;
    let sent = sent.unwrap().unwrap();
    assert_eq!(sent.id, id);
    receive(canard, Signal::Dispatch(Event::Message(sent))).await;
    id
}

/// Handle a message for the list of threads or for a new thread.
async fn threads(canard: &mut Canard, message: thread::Message) {
    finish(canard, panes(panes::Message::Threads(message))).await;
}

fn state(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// The event for messages that were moved to another topic.
fn moved(ids: &[i64], from: &str, to: (i64, &str), is_whole: bool) -> Signal {
    Signal::Dispatch(Event::UpdateMessage {
        message_id: ids[0],
        content: None,
        rendered_content: None,
        topic: Some(to.1.into()),
        message_ids: ids.to_vec(),
        new_stream_id: (to.0 != GENERAL).then_some(to.0),
        stream_id: Some(GENERAL),
        old_topic: Some(from.into()),
        is_whole_topic: is_whole,
    })
}

/// The texts in a window of this size.
fn words(canard: &Canard, size: (f32, f32)) -> Vec<String> {
    let mut ui = testing::view(canard.view(), size);
    testing::words(&mut ui)
}

fn times(canard: &Canard, text: &str) -> usize {
    let words = words(canard, WINDOW);
    words.iter().filter(|it| *it == text).count()
}

/// The vertical position of this text.
fn height(canard: &Canard, text: &'static str) -> f32 {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.find(text).unwrap().bounds().y
}

fn in_pane(pane: Pane, message: chat::Message) -> Message {
    panes(panes::route(pane)(message))
}

/// Type a text in a pane, and press Enter if `is_sent`. With an empty text, the
/// draft stays as it is.
async fn write(canard: &mut Canard, pane: Pane, words: &str, is_sent: bool) {
    let paste = text_editor::Edit::Paste(words.to_owned().into());
    let typed = composer::Message::Typed(text_editor::Action::Edit(paste));
    finish(canard, in_pane(pane, chat::Message::Composer(typed))).await;
    if is_sent {
        let place = state(canard).conversation_in(pane).unwrap();
        let submit = composer::Message::Submit(place);
        finish(canard, in_pane(pane, chat::Message::Composer(submit))).await;
    }
}

/// The content of the newest message in a topic on the server. `None` if the
/// topic has none.
async fn newest(canard: &Canard, topic: &str) -> Option<String> {
    let client = &canard.orgs[0].client;
    let newest = api::message::newest_of_topic(client, GENERAL, topic).await;
    newest.unwrap().map(|message| message.content)
}

/// An app with the chat of a channel open, where another user started the
/// thread "boats". Returns the ids of its two messages.
async fn boats() -> (fake::Server, Canard, Client, Vec<i64>) {
    let (server, mut canard) = session().await;
    let other = neighbour(&canard, 11, "odalys");
    visit(&mut canard, GENERAL).await;
    let mut ids = Vec::new();
    for words in ["Who has oars?", "I need two."] {
        ids.push(say(&mut canard, &other, GENERAL, "boats", words).await);
    }
    (server, canard, other, ids)
}

/// Click this text, and handle everything that follows. `above` selects the
/// last match, which is in a layer above the rest.
async fn press_on(canard: &mut Canard, words: &'static str, above: bool) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        if above {
            testing::click_last(&mut ui, words);
        } else {
            ui.click(words).unwrap();
        }
        ui.into_messages().collect()
    };
    for message in messages {
        finish(canard, message).await;
    }
}

#[tokio::test]
async fn a_thread_shows_where_it_began_and_follows_what_is_written_in_it() {
    let (_server, mut canard, other, _) = boats().await;
    say(&mut canard, &other, GENERAL, "", "Lunch is ready.").await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "2 Messages"), 1);
    assert!(height(&canard, "started a thread:") < height(&canard, "Lunch is ready."));

    say(&mut canard, &other, GENERAL, "boats", "Found them!").await;
    assert_eq!(times(&canard, "started a thread:"), 1, "it stays one");
    assert_eq!(times(&canard, "3 Messages"), 1);
    assert_eq!(times(&canard, "Found them!"), 1, "on the card alone");
    assert_eq!(times(&canard, "I need two."), 0);
    assert!(height(&canard, "Found them!") < height(&canard, "Lunch is ready."));
}

#[tokio::test]
async fn a_thread_that_loses_messages_shows_what_is_left() {
    let (_server, mut canard, _, ids) = boats().await;
    let wren = canard.orgs[0].client.clone();
    for (id, count) in [(ids[1], 1), (ids[0], 0)] {
        api::message::delete(&wren, id).await.unwrap();
        let message_ids = vec![id];
        let deleted = Event::DeleteMessage { message_ids };
        receive(&mut canard, Signal::Dispatch(deleted)).await;
        assert_eq!(times(&canard, "I need two."), 0);
        assert_eq!(times(&canard, "1 Message"), count);
        assert_eq!(times(&canard, "Who has oars?"), count);
        assert_eq!(times(&canard, "started a thread:"), count);
    }

    // The same with a new server.
    let (_server, mut canard, _, ids) = boats().await;
    let wren = canard.orgs[0].client.clone();
    api::message::delete(&wren, ids[0]).await.unwrap();
    let message_ids = vec![ids[0]];
    let deleted = Event::DeleteMessage { message_ids };
    receive(&mut canard, Signal::Dispatch(deleted)).await;
    assert_eq!(times(&canard, "1 Message"), 1);
    assert_eq!(times(&canard, "I need two."), 1);
}

#[tokio::test]
async fn a_thread_that_is_resolved_or_joins_another_is_still_there_once() {
    let (_server, mut canard, other, ids) = boats().await;
    let resolved = "\u{2714} boats";
    api::message::rename_topic(&other, ids[1], resolved)
        .await
        .unwrap();
    let signal = moved(&ids, "boats", (GENERAL, resolved), true);
    receive(&mut canard, signal).await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "2 Messages"), 1);
    assert_eq!(times(&canard, "boats"), 0);

    let ship = say(&mut canard, &other, GENERAL, "ships", "A big one").await;
    assert_eq!(times(&canard, "started a thread:"), 2);
    api::message::rename_topic(&other, ship, resolved)
        .await
        .unwrap();
    let signal = moved(&[ship], "ships", (GENERAL, resolved), true);
    receive(&mut canard, signal).await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "3 Messages"), 1);
    assert_eq!(times(&canard, "A big one"), 1);
}

#[tokio::test]
async fn a_thread_that_gets_an_older_start_moves_there() {
    let (_server, mut canard, other, ids) = boats().await;
    say(&mut canard, &other, GENERAL, "", "Lunch is ready.").await;
    let ship = say(&mut canard, &other, GENERAL, "ships", "A big one").await;
    assert!(height(&canard, "A big one") > height(&canard, "Lunch is ready."));
    api::message::rename_topic(&other, ids[1], "ships")
        .await
        .unwrap();
    receive(&mut canard, moved(&ids, "boats", (GENERAL, "ships"), true)).await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert!(height(&canard, "A big one") < height(&canard, "Lunch is ready."));
    assert!(ship > ids[1]);
}

#[tokio::test]
async fn opening_a_channel_asks_for_no_more_than_what_is_in_view() {
    let (server, mut canard) = session().await;
    let other = neighbour(&canard, 11, "odalys");
    let _ = server.requests();
    visit(&mut canard, ENGINEERING).await;
    let requests = server.requests();
    let count = |requests: &[String], path: &str| {
        let is_it = |it: &&String| it.starts_with("GET") && it.ends_with(path);
        requests.iter().filter(is_it).count()
    };
    // One request for the chat, which is empty, and one for the start of each
    // of the three threads.
    assert_eq!(count(&requests, "/messages"), 1 + 3, "{requests:?}");
    assert!(count(&requests, "/topics") <= 1);
    assert_eq!(times(&canard, "started a thread:"), 3);

    // Opening a channel again doesn't send any requests.
    visit(&mut canard, GENERAL).await;
    let _ = server.requests();
    visit(&mut canard, ENGINEERING).await;
    assert_eq!(count(&server.requests(), "/messages"), 0);

    // The start of an older thread is only loaded when the user scrolls that
    // far.
    for index in 0..30 {
        let topic = format!("idea {index}");
        api::message::send(&other, RANDOM, &topic, "First")
            .await
            .unwrap();
    }
    for index in 0..60 {
        let words = format!("line {index}");
        api::message::send(&other, RANDOM, "", &words)
            .await
            .unwrap();
    }
    let client = canard.orgs[0].client.clone();
    let mut canard = harness::signed_in(&client).await;
    let _ = server.requests();
    visit(&mut canard, RANDOM).await;
    let number = count(&server.requests(), "/messages");
    assert_eq!(number, 1, "the chat alone");
    let older = chat::Message::Near(chat::Part::Older);
    finish(&mut canard, chat(older)).await;
    let number = count(&server.requests(), "/messages");
    assert_eq!(number, 1, "what came before in the chat");
    let viewport = ui::component::conversation::Viewport {
        is_at_end: false,
        rows: vec![crate::panes::chat::START],
    };
    let page = state(&canard).chat.extent(&Place::topic(RANDOM, ""));
    let last = page.last;
    finish(
        &mut canard,
        chat(chat::Message::Scrolled { viewport, last }),
    )
    .await;
    let number = count(&server.requests(), "/messages");
    // One of the messages contains a link, so there is one more request for the
    // rendered message.
    assert_eq!(number, 33 + 1, "one for each");
    assert_eq!(
        thread::started(state(&canard), RANDOM, &"".into()).len(),
        33
    );
}

#[tokio::test]
async fn a_message_goes_where_its_composer_says_whatever_happens_to_the_thread() {
    let (_server, mut canard, other, ids) = boats().await;
    write(&mut canard, Pane::Main, "to the chat", true).await;
    assert_eq!(newest(&canard, "").await.as_deref(), Some("to the chat"));
    finish(
        &mut canard,
        chat(chat::Message::SelectTopic("boats".into())),
    )
    .await;
    write(&mut canard, Pane::Main, "a draft for the chat", false).await;
    write(&mut canard, Pane::Beside, "to the thread", true).await;
    assert_eq!(newest(&canard, "").await.as_deref(), Some("to the chat"));
    assert_eq!(
        newest(&canard, "boats").await.as_deref(),
        Some("to the thread")
    );

    // The thread is renamed while it has a draft and another conversation is
    // open.
    write(&mut canard, Pane::Beside, "to the ships", false).await;
    api::message::rename_topic(&other, ids[1], "ships")
        .await
        .unwrap();
    receive(&mut canard, moved(&ids, "boats", (GENERAL, "ships"), true)).await;
    visit(&mut canard, ENGINEERING).await;
    write(&mut canard, Pane::Main, "for engineering", false).await;
    visit(&mut canard, GENERAL).await;
    threads(&mut canard, thread::Message::Open("ships".into())).await;
    assert_eq!(state(&canard).chat.pane(), Pane::Main);
    write(&mut canard, Pane::Main, "!", true).await;
    assert_eq!(
        newest(&canard, "ships").await.as_deref(),
        Some("to the ships!")
    );
    assert_ne!(
        newest(&canard, "boats").await.as_deref(),
        Some("to the ships!")
    );
    visit(&mut canard, GENERAL).await;
    write(&mut canard, Pane::Main, "", true).await;
    assert_eq!(
        newest(&canard, "").await.as_deref(),
        Some("a draft for the chat")
    );
}

#[tokio::test]
async fn after_a_restart_each_pane_writes_where_it_says() {
    let (_server, canard, _, _) = boats().await;
    let client = canard.orgs[0].client.clone();
    drop(canard);
    for pane in [Pane::Main, Pane::Beside] {
        let mut canard = harness::signed_in(&client).await;
        let place = Place::topic(GENERAL, "boats");
        let spot = chat::Spot { place, pane };
        let restored = canard.orgs[0]
            .panes
            .as_mut()
            .unwrap()
            .restore(spot, &client);
        for message in testing::finish(restored).await {
            finish(&mut canard, panes(message)).await;
        }
        let words = format!("again, {pane:?}");
        write(&mut canard, pane, &words, true).await;
        assert_eq!(newest(&canard, "boats").await, Some(words));
        if pane == Pane::Beside {
            write(&mut canard, Pane::Main, "to all", true).await;
            assert_eq!(newest(&canard, "").await.as_deref(), Some("to all"));
        }
    }
}

/// Type the name and the first message of a new thread, and press Enter.
async fn start(canard: &mut Canard, name: &str, words: &str) {
    let forum = |message| thread::Message::Forum(message);
    threads(canard, forum(forum::Message::Title(name.into()))).await;
    let all = text_editor::Action::SelectAll;
    threads(canard, forum(forum::Message::Write(all))).await;
    let paste = text_editor::Edit::Paste(words.to_owned().into());
    let typed = text_editor::Action::Edit(paste);
    threads(canard, forum(forum::Message::Write(typed))).await;
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click(&mut ui, 1000.0, WINDOW.1 - 36.0);
        let _ = ui.tap_key(Named::Enter);
        ui.into_messages().collect()
    };
    for message in messages {
        finish(canard, message).await;
    }
}

#[tokio::test]
async fn a_new_thread_needs_a_name_of_its_own() {
    let (_server, mut canard, _, _) = boats().await;
    threads(&mut canard, thread::Message::Compose).await;
    let chat = newest(&canard, "").await;
    let boats = newest(&canard, "boats").await;
    for (name, problem) in [
        (" ", "Enter a name for the thread."),
        ("Boats", "A thread with this name already exists."),
        ("general chat", "This name can't be used. Choose another."),
        ("(No topic)", "This name can't be used. Choose another."),
    ] {
        start(&mut canard, name, "Anyone?").await;
        assert!(shows(&canard, problem), "{name}");
        assert!(shows(&canard, "Thread Name"));
        assert_eq!(newest(&canard, "").await, chat);
        assert_eq!(newest(&canard, "boats").await, boats);
    }

    // The draft is kept when the new thread is closed.
    threads(&mut canard, thread::Message::Leave).await;
    assert!(!shows(&canard, "Thread Name"));
    write(&mut canard, Pane::Main, "to the chat", true).await;
    assert_eq!(newest(&canard, "").await.as_deref(), Some("to the chat"));
    threads(&mut canard, thread::Message::Compose).await;
    let draft = state(&canard).forum.draft(GENERAL).unwrap();
    assert_eq!(draft.content().text().trim(), "Anyone?");
    start(&mut canard, "Oars", "Anyone?").await;
    assert_eq!(newest(&canard, "Oars").await.as_deref(), Some("Anyone?"));
    assert_eq!(newest(&canard, "").await.as_deref(), Some("to the chat"));
    // The pane shows the created thread.
    assert_eq!(
        state(&canard).chat.topic(Pane::Beside),
        Some(&"Oars".into())
    );
    assert!(!shows(&canard, "Thread Name"));
    write(&mut canard, Pane::Beside, "Two of them", true).await;
    assert_eq!(
        newest(&canard, "Oars").await.as_deref(),
        Some("Two of them")
    );
}

#[tokio::test]
async fn where_a_thread_opens_depends_on_where_it_was_chosen() {
    let (_server, mut canard, _, ids) = boats().await;
    let pane = |canard: &Canard| {
        let panes = state(canard);
        assert_eq!(panes.chat.selected_topic.as_ref(), Some(&"boats".into()));
        panes.chat.pane()
    };
    press_on(&mut canard, "I need two.", false).await;
    assert_eq!(pane(&canard), Pane::Beside, "its card");

    // The row in the list of threads, which opens below the header.
    press_on(&mut canard, "threads", false).await;
    assert!(shows(&canard, "Create"));
    press_on(&mut canard, "boats", true).await;
    assert_eq!(pane(&canard), Pane::Main, "the list");
    assert!(!shows(&canard, "Create"));

    let boats = Place::topic(GENERAL, "boats");
    let from_elsewhere = [
        panes::Message::Visit(boats.clone()),
        panes::Message::GoTo {
            place: boats,
            id: ids[0],
        },
    ];
    for message in from_elsewhere {
        visit(&mut canard, ENGINEERING).await;
        finish(&mut canard, panes(message.clone())).await;
        assert_eq!(pane(&canard), Pane::Main, "from another channel");
        visit(&mut canard, GENERAL).await;
        finish(&mut canard, panes(message)).await;
        assert_eq!(pane(&canard), Pane::Beside, "with its chat open");
        finish(&mut canard, panes(panes::Message::Escape)).await;
        assert_eq!(state(&canard).chat.selected_topic, None);
    }
}

#[tokio::test]
async fn the_list_groups_threads_and_finds_them_by_name() {
    let (_server, mut canard, other, _) = boats().await;
    say(&mut canard, &other, GENERAL, "Friday soup", "Leek?").await;
    threads(&mut canard, thread::Message::List(true)).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "2 active threads"));
    write(&mut canard, Pane::Main, "", false).await;
    threads(&mut canard, thread::Message::Find("SOUP".into())).await;
    assert!(shows(&canard, "1 active thread"));
    threads(&mut canard, thread::Message::Find("xyz".into())).await;
    assert!(shows(&canard, "No threads found."));

    // Threads that the user wrote in are listed first, and old ones last.
    threads(&mut canard, thread::Message::Open("boats".into())).await;
    write(&mut canard, Pane::Main, "Me too", true).await;
    let own = api::message::newest_of_topic(&canard.orgs[0].client, GENERAL, "boats").await;
    let own = own.unwrap().unwrap();
    receive(&mut canard, Signal::Dispatch(Event::Message(own))).await;
    threads(&mut canard, thread::Message::List(true)).await;
    let joined = height(&canard, "1 joined thread");
    assert!(joined < height(&canard, "1 other active thread"));
    canard.now += 40 * 24 * 60 * 60;
    assert!(shows(&canard, "older threads"));
    assert!(shows(&canard, "Started by"));
    assert!(!shows(&canard, "1 joined thread"));
}

#[tokio::test]
async fn the_list_is_closed_with_escape_and_a_press_outside() {
    let (_server, mut canard, _, _) = boats().await;
    let is_listed = |canard: &Canard| state(canard).threads.is_listed();
    for is_key in [true, false] {
        press_on(&mut canard, "threads", false).await;
        assert!(is_listed(&canard));
        let messages: Vec<_> = {
            let mut ui = testing::view(canard.view(), (1600.0, 1100.0));
            if is_key {
                let _ = ui.tap_key(Named::Escape);
            } else {
                testing::click(&mut ui, 400.0, 900.0);
            }
            ui.into_messages().collect()
        };
        for message in messages {
            finish(&mut canard, message).await;
        }
        assert!(!is_listed(&canard), "{is_key}");
        assert_eq!(state(&canard).chat.selected_topic, None);
    }
    // Enter opens the first result.
    threads(&mut canard, thread::Message::List(true)).await;
    threads(&mut canard, thread::Message::Find("boa".into())).await;
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        // The search field is to the right of the title.
        let title = ui.find("Threads").unwrap().bounds();
        testing::click(&mut ui, title.x + 160.0, title.center_y());
        let _ = ui.tap_key(Named::Enter);
        ui.into_messages().collect()
    };
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert_eq!(state(&canard).chat.topic(Pane::Main), Some(&"boats".into()));
}

#[tokio::test]
async fn a_channel_with_posts_has_no_list_of_threads() {
    let (_server, mut canard) = session().await;
    let policy = topics::Policy::DisableEmptyTopic;
    canard.orgs[0].streams[0].topics_policy = Some(policy);
    let id = canard.orgs[0].streams[0].id;
    visit(&mut canard, ENGINEERING).await;
    let has_button = |canard: &Canard| {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.find(testing::symbol("spool")).is_ok()
    };
    assert!(has_button(&canard));
    visit(&mut canard, id).await;
    assert!(!has_button(&canard));
}

#[tokio::test]
async fn reading_the_chat_leaves_its_threads_unread() {
    let (_server, mut canard, _, _) = boats().await;
    finish(&mut canard, Message::Focused(true)).await;
    draw(&mut canard, WINDOW).await;
    let org = &canard.orgs[0];
    assert!(!org.tally(&Place::topic(GENERAL, "")).is_unread);
    assert!(org.tally(&Place::topic(GENERAL, "boats")).is_unread);
}

#[tokio::test]
async fn reading_a_thread_leaves_the_chat_and_other_threads_unread() {
    let (_server, mut canard, other, _) = boats().await;
    say(&mut canard, &other, GENERAL, "Friday soup", "Leek?").await;
    threads(&mut canard, thread::Message::Open("boats".into())).await;
    finish(&mut canard, Message::Focused(true)).await;
    draw(&mut canard, WINDOW).await;
    let is_unread = |name: &str| {
        let place = Place::topic(GENERAL, name);
        canard.orgs[0].tally(&place).is_unread
    };
    assert!(!is_unread("boats"));
    assert!(is_unread(""));
    assert!(is_unread("Friday soup"));
}

#[tokio::test]
async fn marking_a_channel_as_read_covers_its_threads() {
    let (server, mut canard, _, _) = boats().await;
    let client = canard.orgs[0].client.clone();
    let _ = server.requests();
    let target = panes::context::Target::Channel(GENERAL);
    let open = panes::context::Message::Open(target);
    finish(&mut canard, panes(panes::Message::Context(open))).await;
    press_on(&mut canard, "Mark as Read", false).await;
    for topic in ["", "boats"] {
        let newest = api::message::newest_of_topic(&client, GENERAL, topic).await;
        let newest = newest.unwrap().unwrap();
        assert!(newest.flags.iter().any(|flag| flag == "read"), "{topic:?}");
    }
}

#[tokio::test]
async fn a_mention_in_a_thread_shows_below_its_channel() {
    let (_server, mut canard, _, _) = boats().await;
    visit(&mut canard, ENGINEERING).await;
    let mut mention = fixture::message(900_000, 11, "old barge", 1_000, "You there?");
    mention.stream_id = Some(GENERAL);
    mention.flags = vec!["mentioned".into()];
    receive(&mut canard, Signal::Dispatch(Event::Message(mention))).await;
    let barge = Place::topic(GENERAL, "old barge");
    assert_eq!(canard.orgs[0].tally(&barge).mentions, 1);
    assert_eq!(times(&canard, "old barge"), 1, "in the sidebar");
}

#[tokio::test]
async fn a_muted_thread_keeps_its_card_without_a_mark() {
    let (_server, mut canard, _, _) = boats().await;
    let place = Place::topic(GENERAL, "boats");
    assert!(canard.orgs[0].tally(&place).is_unread);
    let mute = topic::Preference {
        stream_id: GENERAL,
        topic: "boats".into(),
        visibility: Visibility::Muted,
    };
    receive(&mut canard, Signal::Dispatch(Event::Topic(mute))).await;
    assert!(!canard.orgs[0].tally(&place).is_unread);
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "2 Messages"), 1);
}

#[tokio::test]
async fn an_older_server_has_a_chat_or_posts_by_what_is_there() {
    let (server, client) = fixture::server().await;
    server.set("old", "true").unwrap();
    let mut canard = harness::signed_in(&client).await;
    // A channel with several topics shows them as posts.
    visit(&mut canard, RANDOM).await;
    assert!(shows(&canard, "New Post"));
    assert!(!shows(&canard, "Welcome to #random!"));
    // A channel with one unnamed topic shows it as a chat.
    visit(&mut canard, GENERAL).await;
    assert!(!shows(&canard, "New Post"));
    write(&mut canard, Pane::Main, "to the chat", true).await;
    let narrow = api::message::channel_narrow(GENERAL);
    let page = api::message::get(&client, api::message::Range::newest(&narrow, 1)).await;
    let newest = page.unwrap().messages.pop().unwrap();
    assert_eq!(newest.content, "to the chat");
    assert!(
        api::message::is_unnamed(newest.topic.as_str()),
        "in the chat"
    );
    // The channel stays a chat while it is open, even if a thread is added.
    let other = neighbour(&canard, 11, "odalys");
    say(&mut canard, &other, GENERAL, "boats", "Who has oars?").await;
    assert_eq!(times(&canard, "started a thread:"), 1);
}

#[tokio::test]
async fn the_menu_of_a_thread_moves_it_beside_the_chat_and_in_its_place() {
    let (_server, mut canard, _, _) = boats().await;
    let open = chat::Message::SelectTopic("boats".into());
    finish(&mut canard, chat(open)).await;
    for (item, other, pane) in [
        ("Open in Full View", "Open in Split View", Pane::Main),
        ("Open in Split View", "Open in Full View", Pane::Beside),
    ] {
        let messages: Vec<_> = {
            let mut ui = testing::view(canard.view(), (1600.0, 1100.0));
            ui.click(testing::symbol("ellipsis")).unwrap();
            let words = testing::words(&mut ui);
            for words_of in ["Mute Thread", "Edit Thread", "Copy Link"] {
                assert!(words.iter().any(|it| it == words_of), "{words:?}");
            }
            assert!(!words.iter().any(|it| it == other || it.contains("opic")));
            ui.click(item).unwrap();
            ui.into_messages().collect()
        };
        for message in messages {
            finish(&mut canard, message).await;
        }
        assert_eq!(state(&canard).chat.topic(pane), Some(&"boats".into()));
    }
}

/// Saves pictures of the views with threads.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = session().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    let choose = appearance::Message::Choose(choice);
    canard.appearance.update(choose);
    let write = |name: &str, picture: testing::Picture| {
        let path = folder.join(format!("{name}-{theme}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        let (view, theme) = (canard.view(), canard.theme());
        write(name, testing::picture(view, size, None, &theme, 1.0));
    };
    let wide = (1705.0, 1154.0);
    let menu = |name: &str, canard: &Canard| {
        let mut ui = testing::view(canard.view(), wide);
        ui.click(testing::symbol("ellipsis")).unwrap();
        write(name, ui.snapshot(&canard.theme()));
    };
    let odalys = neighbour(&canard, 11, "odalys");
    let bram = neighbour(&canard, 12, "bram");
    let messages = [
        (
            &odalys,
            "timer plug",
            "This one switches off at eight, and it was cheap.",
        ),
        (&bram, "timer plug", "Does it survive the workshop, though?"),
        (&odalys, "timer plug", "It survived the last one."),
        (&bram, "", "Bread is on the table downstairs."),
        (&bram, "Friday soup", "Leek or tomato?"),
    ];
    visit(&mut canard, GENERAL).await;
    threads(&mut canard, thread::Message::List(true)).await;
    draw(&mut canard, wide).await;
    save("list-empty", &canard, wide);
    threads(&mut canard, thread::Message::List(false)).await;
    for (client, topic, words) in messages {
        say(&mut canard, client, GENERAL, topic, words).await;
    }
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, wide).await;
    save("chat", &canard, wide);
    save("chat-narrow", &canard, (760.0, 900.0));
    let open = chat::Message::SelectTopic("timer plug".into());
    finish(&mut canard, chat(open)).await;
    draw(&mut canard, wide).await;
    save("beside", &canard, wide);
    save("beside-narrow", &canard, (760.0, 900.0));
    menu("menu-beside", &canard);
    visit(&mut canard, GENERAL).await;
    threads(&mut canard, thread::Message::List(true)).await;
    draw(&mut canard, wide).await;
    save("list", &canard, wide);
    threads(&mut canard, thread::Message::Open("timer plug".into())).await;
    draw(&mut canard, wide).await;
    save("full", &canard, wide);
    menu("menu-full", &canard);
    threads(&mut canard, thread::Message::Compose).await;
    draw(&mut canard, wide).await;
    save("new", &canard, wide);
    save("new-narrow", &canard, (760.0, 900.0));
    visit(&mut canard, ENGINEERING).await;
    draw(&mut canard, wide).await;
    save("threads-only", &canard, wide);
    threads(&mut canard, thread::Message::List(true)).await;
    draw(&mut canard, wide).await;
    save("list-many", &canard, wide);
    visit(&mut canard, ANNOUNCEMENTS).await;
    draw(&mut canard, wide).await;
    save("announcements-chat", &canard, wide);
    let mut streams = canard.orgs[0].streams.iter_mut();
    let announcements = streams.find(|it| it.id == ANNOUNCEMENTS).unwrap();
    announcements.topics_policy = Some(topics::Policy::DisableEmptyTopic);
    visit(&mut canard, ANNOUNCEMENTS).await;
    draw(&mut canard, wide).await;
    save("announcements-posts", &canard, wide);
    visit(&mut canard, RANDOM).await;
    threads(&mut canard, thread::Message::List(true)).await;
    draw(&mut canard, wide).await;
    canard.now += 40 * 24 * 60 * 60;
    save("list-old", &canard, wide);
}
