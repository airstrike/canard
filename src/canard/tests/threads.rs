//! Threads of a chat: where they show, open, start and go, against a server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::{Event, Signal, topic};
use canard_model::stream::topics;
use canard_model::topic::Visibility;
use ui::runtime::keyboard::key::Named;

use super::harbor::{harbor, hear, look, settle, visit};
use super::*;
use crate::app::chat::{Pane, Place, composer};
use crate::app::{forum, thread};

const ANNOUNCEMENTS: i64 = 1;
const GENERAL: i64 = 2;
const ENGINEERING: i64 = 4;
const RANDOM: i64 = 12;

/// Someone else at the same server.
fn neighbour(canard: &Canard, id: i64, name: &str) -> Client {
    let url = canard.orgs[0].client.base_url();
    let key = format!("fa4e{id:028x}");
    Client::new(url, format!("{name}@tidepool.test"), key.as_str())
}

/// Have someone else write, and hear of it.
async fn say(canard: &mut Canard, by: &Client, stream_id: i64, topic: &str, words: &str) -> i64 {
    let id = api::message::send(by, stream_id, topic, words)
        .await
        .unwrap();
    let client = &canard.orgs[0].client;
    let sent = api::message::newest_of_topic(client, stream_id, topic).await;
    let sent = sent.unwrap().unwrap();
    assert_eq!(sent.id, id);
    hear(canard, Signal::Dispatch(Event::Message(sent))).await;
    id
}

/// Do something with the list of threads or a new one.
async fn threads(canard: &mut Canard, message: thread::Message) {
    settle(canard, app(app::Message::Threads(message))).await;
}

fn state(canard: &Canard) -> &app::App {
    canard.orgs[0].app.as_ref().unwrap()
}

/// The messages with these ids have another place now.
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

/// The words in a window of this size.
fn words(canard: &Canard, size: (f32, f32)) -> Vec<String> {
    let mut ui = testing::view(canard.view(), size);
    testing::words(&mut ui)
}

fn times(canard: &Canard, text: &str) -> usize {
    let words = words(canard, WINDOW);
    words.iter().filter(|it| *it == text).count()
}

/// How far down these words are.
fn height(canard: &Canard, text: &'static str) -> f32 {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.find(text).unwrap().bounds().y
}

fn in_pane(pane: Pane, message: chat::Message) -> Message {
    app(app::route(pane)(message))
}

/// Type in a pane, unless that is empty, and press Enter if it `is_sent`.
async fn write(canard: &mut Canard, pane: Pane, words: &str, is_sent: bool) {
    let paste = text_editor::Edit::Paste(words.to_owned().into());
    let typed = composer::Message::Typed(text_editor::Action::Edit(paste));
    settle(canard, in_pane(pane, chat::Message::Composer(typed))).await;
    if is_sent {
        let place = state(canard).conversation_in(pane).unwrap();
        let submit = composer::Message::Submit(place);
        settle(canard, in_pane(pane, chat::Message::Composer(submit))).await;
    }
}

/// The last message of a topic on the server, if it has any.
async fn newest(canard: &Canard, topic: &str) -> Option<String> {
    let client = &canard.orgs[0].client;
    let newest = api::message::newest_of_topic(client, GENERAL, topic).await;
    newest.unwrap().map(|message| message.content)
}

/// Someone in the chat of a channel where someone else started a thread,
/// "boats". Returns the ids of its two messages.
async fn boats() -> (fake::Server, Canard, Client, Vec<i64>) {
    let (server, mut canard) = harbor().await;
    let other = neighbour(&canard, 11, "odalys");
    visit(&mut canard, GENERAL).await;
    let mut ids = Vec::new();
    for words in ["Who has oars?", "I need two."] {
        ids.push(say(&mut canard, &other, GENERAL, "boats", words).await);
    }
    (server, canard, other, ids)
}

/// Press these words, and wait for what follows. They are the last ones where
/// they are `above` the rest.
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
        settle(canard, message).await;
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
        hear(&mut canard, Signal::Dispatch(deleted)).await;
        assert_eq!(times(&canard, "I need two."), 0);
        assert_eq!(times(&canard, "1 Message"), count);
        assert_eq!(times(&canard, "Who has oars?"), count);
        assert_eq!(times(&canard, "started a thread:"), count);
    }

    // The same from the start.
    let (_server, mut canard, _, ids) = boats().await;
    let wren = canard.orgs[0].client.clone();
    api::message::delete(&wren, ids[0]).await.unwrap();
    let message_ids = vec![ids[0]];
    let deleted = Event::DeleteMessage { message_ids };
    hear(&mut canard, Signal::Dispatch(deleted)).await;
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
    hear(&mut canard, signal).await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "2 Messages"), 1);
    assert_eq!(times(&canard, "boats"), 0);

    let ship = say(&mut canard, &other, GENERAL, "ships", "A big one").await;
    assert_eq!(times(&canard, "started a thread:"), 2);
    api::message::rename_topic(&other, ship, resolved)
        .await
        .unwrap();
    let signal = moved(&[ship], "ships", (GENERAL, resolved), true);
    hear(&mut canard, signal).await;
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
    hear(&mut canard, moved(&ids, "boats", (GENERAL, "ships"), true)).await;
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert!(height(&canard, "A big one") < height(&canard, "Lunch is ready."));
    assert!(ship > ids[1]);
}

#[tokio::test]
async fn opening_a_channel_asks_for_no_more_than_what_is_in_view() {
    let (server, mut canard) = harbor().await;
    let other = neighbour(&canard, 11, "odalys");
    let _ = server.requests();
    visit(&mut canard, ENGINEERING).await;
    let asked = server.requests();
    let count = |asked: &[String], path: &str| {
        let is_it = |it: &&String| it.starts_with("GET") && it.ends_with(path);
        asked.iter().filter(is_it).count()
    };
    // The chat, which is empty, and the start of each of three threads.
    assert_eq!(count(&asked, "/messages"), 1 + 3, "{asked:?}");
    assert!(count(&asked, "/topics") <= 1);
    assert_eq!(times(&canard, "started a thread:"), 3);

    // One that is open already asks for nothing again.
    visit(&mut canard, GENERAL).await;
    let _ = server.requests();
    visit(&mut canard, ENGINEERING).await;
    assert_eq!(count(&server.requests(), "/messages"), 0);

    // A thread from long before what is in view waits for that.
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
    let mut canard = harbor::signed_in(&client).await;
    let _ = server.requests();
    visit(&mut canard, RANDOM).await;
    let asked = count(&server.requests(), "/messages");
    assert_eq!(asked, 1, "the chat alone");
    let older = chat::Message::Near(chat::Part::Older);
    settle(&mut canard, chat(older)).await;
    let asked = count(&server.requests(), "/messages");
    assert_eq!(asked, 1, "what came before in the chat");
    let sight = ui::component::conversation::Sight {
        is_at_end: false,
        rows: vec![crate::app::chat::START],
    };
    let page = state(&canard).chat.extent(&Place::topic(RANDOM, ""));
    let last = page.last;
    settle(&mut canard, chat(chat::Message::Scrolled { sight, last })).await;
    let asked = count(&server.requests(), "/messages");
    // One of them has a link, and the server is asked what it made of that.
    assert_eq!(asked, 33 + 1, "one for each");
    assert_eq!(thread::started(state(&canard), RANDOM, "").len(), 33);
}

#[tokio::test]
async fn a_message_goes_where_its_composer_says_whatever_happens_to_the_thread() {
    let (_server, mut canard, other, ids) = boats().await;
    write(&mut canard, Pane::Main, "to the chat", true).await;
    assert_eq!(newest(&canard, "").await.as_deref(), Some("to the chat"));
    settle(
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

    // It is renamed while something is written, and someone looks elsewhere.
    write(&mut canard, Pane::Beside, "to the ships", false).await;
    api::message::rename_topic(&other, ids[1], "ships")
        .await
        .unwrap();
    hear(&mut canard, moved(&ids, "boats", (GENERAL, "ships"), true)).await;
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
        let mut canard = harbor::signed_in(&client).await;
        let place = Place::topic(GENERAL, "boats");
        let spot = chat::Spot { place, pane };
        let restored = canard.orgs[0].app.as_mut().unwrap().restore(spot, &client);
        for message in testing::finish(restored).await {
            settle(&mut canard, app(message)).await;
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

/// Write the name and the first message of a new thread, and press Enter.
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
        settle(canard, message).await;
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

    // What is written stays when it is put away.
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
    // It is the thread now.
    assert_eq!(state(&canard).chat.topic(Pane::Beside), Some("Oars"));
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
        let app = state(canard);
        assert_eq!(app.chat.selected_topic.as_deref(), Some("boats"));
        app.chat.pane()
    };
    press_on(&mut canard, "I need two.", false).await;
    assert_eq!(pane(&canard), Pane::Beside, "its card");

    // Its place in the list, which hangs from the header.
    press_on(&mut canard, "threads", false).await;
    assert!(shows(&canard, "Create"));
    press_on(&mut canard, "boats", true).await;
    assert_eq!(pane(&canard), Pane::Main, "the list");
    assert!(!shows(&canard, "Create"));

    let boats = Place::topic(GENERAL, "boats");
    let from_elsewhere = [
        app::Message::Visit(boats.clone()),
        app::Message::GoTo {
            place: boats,
            id: ids[0],
        },
    ];
    for message in from_elsewhere {
        visit(&mut canard, ENGINEERING).await;
        settle(&mut canard, app(message.clone())).await;
        assert_eq!(pane(&canard), Pane::Main, "from another channel");
        visit(&mut canard, GENERAL).await;
        settle(&mut canard, app(message)).await;
        assert_eq!(pane(&canard), Pane::Beside, "with its chat open");
        settle(&mut canard, app(app::Message::Escape)).await;
        assert_eq!(state(&canard).chat.selected_topic, None);
    }
}

#[tokio::test]
async fn the_list_groups_threads_and_finds_them_by_name() {
    let (_server, mut canard, other, _) = boats().await;
    say(&mut canard, &other, GENERAL, "Friday soup", "Leek?").await;
    threads(&mut canard, thread::Message::List(true)).await;
    look(&mut canard, WINDOW).await;
    assert!(shows(&canard, "2 active threads"));
    write(&mut canard, Pane::Main, "", false).await;
    threads(&mut canard, thread::Message::Find("SOUP".into())).await;
    assert!(shows(&canard, "1 active thread"));
    threads(&mut canard, thread::Message::Find("xyz".into())).await;
    assert!(shows(&canard, "No threads found."));

    // Those one wrote in come first, and those from long ago last.
    threads(&mut canard, thread::Message::Open("boats".into())).await;
    write(&mut canard, Pane::Main, "Me too", true).await;
    let own = api::message::newest_of_topic(&canard.orgs[0].client, GENERAL, "boats").await;
    let own = own.unwrap().unwrap();
    hear(&mut canard, Signal::Dispatch(Event::Message(own))).await;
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
            settle(&mut canard, message).await;
        }
        assert!(!is_listed(&canard), "{is_key}");
        assert_eq!(state(&canard).chat.selected_topic, None);
    }
    // Enter opens the first that is found.
    threads(&mut canard, thread::Message::List(true)).await;
    threads(&mut canard, thread::Message::Find("boa".into())).await;
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        // The field is to the right of the title.
        let title = ui.find("Threads").unwrap().bounds();
        testing::click(&mut ui, title.x + 160.0, title.center_y());
        let _ = ui.tap_key(Named::Enter);
        ui.into_messages().collect()
    };
    for message in messages {
        settle(&mut canard, message).await;
    }
    assert_eq!(state(&canard).chat.topic(Pane::Main), Some("boats"));
}

#[tokio::test]
async fn a_channel_with_posts_has_no_list_of_threads() {
    let (_server, mut canard) = harbor().await;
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
    settle(&mut canard, Message::Focused(true)).await;
    look(&mut canard, WINDOW).await;
    let org = &canard.orgs[0];
    assert!(!org.tally(&Place::topic(GENERAL, "")).is_unread);
    assert!(org.tally(&Place::topic(GENERAL, "boats")).is_unread);
}

#[tokio::test]
async fn reading_a_thread_leaves_the_chat_and_other_threads_unread() {
    let (_server, mut canard, other, _) = boats().await;
    say(&mut canard, &other, GENERAL, "Friday soup", "Leek?").await;
    threads(&mut canard, thread::Message::Open("boats".into())).await;
    settle(&mut canard, Message::Focused(true)).await;
    look(&mut canard, WINDOW).await;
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
    let target = app::context::Target::Channel(GENERAL);
    let open = app::context::Message::Open(target);
    settle(&mut canard, app(app::Message::Context(open))).await;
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
    hear(&mut canard, Signal::Dispatch(Event::Message(mention))).await;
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
    hear(&mut canard, Signal::Dispatch(Event::Topic(mute))).await;
    assert!(!canard.orgs[0].tally(&place).is_unread);
    assert_eq!(times(&canard, "started a thread:"), 1);
    assert_eq!(times(&canard, "2 Messages"), 1);
}

#[tokio::test]
async fn an_older_server_has_a_chat_or_posts_by_what_is_there() {
    let (server, client) = fixture::server().await;
    server.set("old", "true").unwrap();
    let mut canard = harbor::signed_in(&client).await;
    // Several topics are posts.
    visit(&mut canard, RANDOM).await;
    assert!(shows(&canard, "New Post"));
    assert!(!shows(&canard, "Welcome to #random!"));
    // One without a name is the chat.
    visit(&mut canard, GENERAL).await;
    assert!(!shows(&canard, "New Post"));
    write(&mut canard, Pane::Main, "to the chat", true).await;
    let narrow = api::message::channel_narrow(GENERAL);
    let page = api::message::get(&client, api::message::Range::newest(&narrow, 1)).await;
    let newest = page.unwrap().messages.pop().unwrap();
    assert_eq!(newest.content, "to the chat");
    assert!(api::message::is_unnamed(&newest.topic), "in the chat");
    // It stays that while it is open, also with a thread.
    let other = neighbour(&canard, 11, "odalys");
    say(&mut canard, &other, GENERAL, "boats", "Who has oars?").await;
    assert_eq!(times(&canard, "started a thread:"), 1);
}

#[tokio::test]
async fn the_menu_of_a_thread_moves_it_beside_the_chat_and_in_its_place() {
    let (_server, mut canard, _, _) = boats().await;
    let open = chat::Message::SelectTopic("boats".into());
    settle(&mut canard, chat(open)).await;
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
            settle(&mut canard, message).await;
        }
        assert_eq!(state(&canard).chat.topic(pane), Some("boats"));
    }
}

/// Draw the views with threads.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = harbor().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    let choose = appearance::Message::Choose(choice);
    canard.appearance.update(choose);
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        let (view, theme_) = (canard.view(), canard.theme());
        let picture = testing::picture(view, size, None, &theme_, 1.0);
        let path = folder.join(format!("{name}-{theme}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let wide = (1705.0, 1154.0);
    let menu = |name: &str, canard: &Canard| {
        let mut ui = testing::view(canard.view(), wide);
        ui.click(testing::symbol("ellipsis")).unwrap();
        let picture = ui.snapshot(&canard.theme()).unwrap();
        let path = folder.join(format!("{name}-{theme}.png"));
        assert!(picture.matches_image(path).unwrap());
    };
    let odalys = neighbour(&canard, 11, "odalys");
    let bram = neighbour(&canard, 12, "bram");
    let said = [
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
    look(&mut canard, wide).await;
    save("list-empty", &canard, wide);
    threads(&mut canard, thread::Message::List(false)).await;
    for (client, topic, words) in said {
        say(&mut canard, client, GENERAL, topic, words).await;
    }
    visit(&mut canard, GENERAL).await;
    look(&mut canard, wide).await;
    save("chat", &canard, wide);
    save("chat-narrow", &canard, (760.0, 900.0));
    let open = chat::Message::SelectTopic("timer plug".into());
    settle(&mut canard, chat(open)).await;
    look(&mut canard, wide).await;
    save("beside", &canard, wide);
    save("beside-narrow", &canard, (760.0, 900.0));
    menu("menu-beside", &canard);
    visit(&mut canard, GENERAL).await;
    threads(&mut canard, thread::Message::List(true)).await;
    look(&mut canard, wide).await;
    save("list", &canard, wide);
    threads(&mut canard, thread::Message::Open("timer plug".into())).await;
    look(&mut canard, wide).await;
    save("full", &canard, wide);
    menu("menu-full", &canard);
    threads(&mut canard, thread::Message::Compose).await;
    look(&mut canard, wide).await;
    save("new", &canard, wide);
    save("new-narrow", &canard, (760.0, 900.0));
    visit(&mut canard, ENGINEERING).await;
    look(&mut canard, wide).await;
    save("threads-only", &canard, wide);
    threads(&mut canard, thread::Message::List(true)).await;
    look(&mut canard, wide).await;
    save("list-many", &canard, wide);
    visit(&mut canard, ANNOUNCEMENTS).await;
    look(&mut canard, wide).await;
    save("announcements-chat", &canard, wide);
    let mut streams = canard.orgs[0].streams.iter_mut();
    let news = streams.find(|it| it.id == ANNOUNCEMENTS).unwrap();
    news.topics_policy = Some(topics::Policy::DisableEmptyTopic);
    visit(&mut canard, ANNOUNCEMENTS).await;
    look(&mut canard, wide).await;
    save("announcements-posts", &canard, wide);
    visit(&mut canard, RANDOM).await;
    threads(&mut canard, thread::Message::List(true)).await;
    look(&mut canard, wide).await;
    canard.now += 40 * 24 * 60 * 60;
    save("list-old", &canard, wide);
}
