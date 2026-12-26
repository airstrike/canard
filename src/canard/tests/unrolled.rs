//! Tests of the view that shows the messages of all topics of a channel in one
//! conversation, against a fake server.

use std::path::PathBuf;

use canard_client::api::message;
use canard_client::event_queue::{Event, Signal};
use ui::component::{self, destination};
use ui::runtime::event;
use ui::runtime::keyboard::Modifiers;
use ui::runtime::keyboard::key::Named;

use super::harness::{draw, finish, receive, session, visit};
use super::views::{choose, open_menu, press_on, say, state, write};
use super::*;
use crate::panes::chat::{Base, Pane, Place, composer};
use crate::panes::context::{self, Target};
use crate::panes::menu;
use crate::panes::sidebar::layouts::{Fallback, View};

const GENERAL: i64 = 2;
const ENGINEERING: i64 = 4;
const HELP: i64 = 6;

/// An app with a channel in this view. The newest message is in the topic
/// "boats", and the one before it in the chat.
async fn unrolled() -> (fake::Server, Canard) {
    let (server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    say(&mut canard, GENERAL, "", "Lunch is ready.").await;
    say(&mut canard, GENERAL, "boats", "Who has oars?").await;
    choose(&mut canard, GENERAL, Some(View::Unrolled)).await;
    (server, canard)
}

fn topic(name: &str) -> Place {
    Place::topic(GENERAL, name)
}

/// The topic that the next message will be sent to.
fn target(canard: &Canard) -> Place {
    let base = Base::Channel(GENERAL);
    state(canard).chat.destination(Pane::Main, &base)
}

fn draft(canard: &Canard, name: &str) -> String {
    let text = state(canard).chat.composer.text(&topic(name)).text();
    text.trim().to_owned()
}

async fn chat(canard: &mut Canard, message: chat::Message) {
    finish(canard, panes(panes::Message::Chat(message))).await;
}

async fn compose(canard: &mut Canard, message: composer::Message) {
    chat(canard, chat::Message::Composer(message)).await;
}

async fn newest(canard: &Canard, name: &str) -> Option<canard_model::message::Message> {
    let client = &canard.orgs[0].client;
    let newest = message::newest_of_topic(client, GENERAL, name).await;
    newest.unwrap()
}

/// The server reports the newest message of a topic, as it does after the user
/// sends one.
async fn hear_of(canard: &mut Canard, name: &str) {
    let sent = newest(canard, name).await.unwrap();
    receive(canard, Signal::Dispatch(Event::Message(sent))).await;
}

/// Press a key in the search field for topics, which has the focus.
async fn type_in(canard: &mut Canard, key: event::Event) {
    let mut frames = testing::Frames::new(WINDOW);
    frames.send(canard.view(), []);
    frames
        .run(|| canard.view(), destination::focus("message topic"))
        .await;
    for message in frames.send(canard.view(), [key]) {
        finish(canard, message).await;
    }
}

/// The texts in the window, from top to bottom.
fn words(canard: &Canard) -> Vec<String> {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::redraw(&mut ui);
    testing::words(&mut ui)
}

fn reply(message: &canard_model::message::Message) -> chat::Message {
    chat::Message::StartReply(composer::Reply {
        message_id: message.id,
        sender: "Odalys".into(),
        content: message.content.clone(),
        ..Default::default()
    })
}

#[tokio::test]
async fn all_topics_of_a_channel_are_one_conversation_with_their_names() {
    let (_server, mut canard) = unrolled().await;
    say(&mut canard, GENERAL, "boats", "Or a paddle?").await;
    let words = words(&canard);
    let at = |text: &str| words.iter().rposition(|it| it == text).unwrap();
    assert!(at("Lunch is ready.") < at("Who has oars?"));
    assert!(at("Who has oars?") < at("Or a paddle?"));
    let between = &words[at("Lunch is ready.")..at("Or a paddle?")];
    let names = between.iter().filter(|it| *it == "boats").count();
    assert_eq!(names, 1, "once for both: {between:?}");
    assert!(!words.iter().any(|it| it.contains("started a thread")));

    // The topic opens next to the channel, which stays open.
    let open = chat::Message::SelectTopic("boats".into());
    chat(&mut canard, open).await;
    let panes = state(&canard);
    assert_eq!(panes.chat.topic(Pane::Beside), Some(&"boats".into()));
    let main = panes.conversation_in(Pane::Main);
    assert_eq!(main, Some(Place::channel(GENERAL)));
}

#[tokio::test]
async fn the_menus_unroll_a_channel_and_open_the_thread_of_a_message() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    say(&mut canard, GENERAL, "boats", "Who has oars?").await;
    open_menu(&mut canard, GENERAL).await;
    press_on(&mut canard, &["View As", "Unrolled"]).await;
    assert!(shows(&canard, "Posting in"));

    let id = newest(&canard, "boats").await.unwrap().id;
    let part = context::Part::Whole;
    let pane = Pane::Main;
    let open = context::Message::Open(Target::Post { id, pane, part });
    finish(&mut canard, panes(panes::Message::Context(open))).await;
    press_on(&mut canard, &["Open Thread"]).await;
    assert_eq!(
        state(&canard).chat.topic(Pane::Beside),
        Some(&"boats".into())
    );

    choose(&mut canard, GENERAL, None).await;
    assert!(!shows(&canard, "Posting in"));
    let common = menu::Message::ShowAs(Fallback::Unrolled);
    finish(&mut canard, panes(panes::Message::Menu(common))).await;
    assert!(shows(&canard, "Posting in"), "at once");
    visit(&mut canard, HELP).await;
    assert!(shows(&canard, "Posting in"), "also where topics are needed");
}

#[tokio::test]
async fn a_message_goes_to_the_topic_that_is_shown_whatever_arrives() {
    let (_server, mut canard) = unrolled().await;
    assert_eq!(target(&canard), topic("boats"), "the newest");
    say(&mut canard, GENERAL, "", "Soup!").await;
    assert_eq!(target(&canard), topic(""));

    write(&mut canard, Pane::Main, "Save me some").await;
    say(&mut canard, GENERAL, "boats", "Found some.").await;
    assert_eq!(target(&canard), topic(""));
    // An Enter that was pressed before the topic changed doesn't send the
    // draft.
    compose(&mut canard, composer::Message::Submit(topic("boats"))).await;
    assert_eq!(draft(&canard, ""), "Save me some");
    compose(&mut canard, composer::Message::Submit(topic(""))).await;
    assert_eq!(newest(&canard, "").await.unwrap().content, "Save me some");
    assert_eq!(
        newest(&canard, "boats").await.unwrap().content,
        "Found some."
    );
    // The message is shown before the server confirms it, below the name of its
    // topic.
    let before = words(&canard);
    let at = |text: &str| before.iter().rposition(|it| it == text).unwrap();
    let between = &before[at("Found some.")..at("Save me some")];
    assert!(between.contains(&"general chat".to_owned()), "{before:?}");
    hear_of(&mut canard, "").await;
    let after = words(&canard);
    assert_eq!(after.iter().filter(|it| *it == "Save me some").count(), 1);
    assert_eq!(target(&canard), topic(""), "one goes on there");
}

#[tokio::test]
async fn another_topic_is_found_by_its_name_or_made() {
    let (_server, mut canard) = unrolled().await;
    write(&mut canard, Pane::Main, "ahoy").await;
    compose(&mut canard, composer::Message::ChooseTopic).await;
    compose(&mut canard, composer::Message::FindTopic("General".into())).await;
    press_on(&mut canard, &["general chat"]).await;
    assert_eq!(target(&canard), topic(""));
    assert_eq!(draft(&canard, ""), "ahoy");
    assert_eq!(draft(&canard, "boats"), "", "it is written once");

    compose(&mut canard, composer::Message::ChooseTopic).await;
    let made = composer::Message::TopicChosen("ferries".into());
    compose(&mut canard, made).await;
    compose(&mut canard, composer::Message::Submit(topic("ferries"))).await;
    assert_eq!(newest(&canard, "ferries").await.unwrap().content, "ahoy");

    // The arrow keys go through the results, and then to the item that creates
    // a new topic.
    let press = |name| testing::press_named(Modifiers::empty(), name);
    write(&mut canard, Pane::Main, "again").await;
    for (query, downs, chosen) in [
        ("", 1, "boats"),
        ("BOA", 0, "boats"),
        ("boa", 1, "boa"),
        ("Boats", 0, "boats"),
        ("", 0, "boats"),
        ("general", 0, ""),
    ] {
        compose(&mut canard, composer::Message::ChooseTopic).await;
        if !query.is_empty() {
            compose(&mut canard, composer::Message::FindTopic(query.into())).await;
        }
        for name in std::iter::repeat_n(Named::ArrowDown, downs).chain([Named::Enter]) {
            type_in(&mut canard, press(name)).await;
        }
        assert_eq!(target(&canard), topic(chosen), "{query}");
        assert_eq!(draft(&canard, chosen), "again");
    }
    compose(&mut canard, composer::Message::Submit(topic(""))).await;
    chat(&mut canard, chat::Message::WriteTo("ferries".into())).await;

    // Escape only closes the topic list.
    write(&mut canard, Pane::Main, "more").await;
    compose(&mut canard, composer::Message::ChooseTopic).await;
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert!(shows(&canard, "Posting in"));
    assert_eq!(target(&canard), topic("ferries"));
    assert_eq!(draft(&canard, "ferries"), "more");
}

#[tokio::test]
async fn the_topic_field_has_the_focus_while_it_is_open_and_then_the_composer() {
    let (_server, mut canard) = unrolled().await;
    let composer = Pane::Main.text();
    let mut frames = testing::Frames::new(WINDOW);
    frames.send(canard.view(), []);
    let focus = component::composer::focus(composer);
    frames.run(|| canard.view(), focus).await;
    assert!(frames.is_focused(canard.view(), composer));

    compose(&mut canard, composer::Message::ChooseTopic).await;
    frames.send(canard.view(), []);
    let focus = destination::focus("message topic");
    frames.run(|| canard.view(), focus).await;
    let none = Modifiers::empty();
    for letter in "tea".chars() {
        for message in frames.send(canard.view(), [testing::press(none, letter)]) {
            finish(&mut canard, message).await;
        }
    }
    assert!(shows(&canard, "Create \"tea\""));
    assert_eq!(draft(&canard, "boats"), "");

    let escape = testing::press_named(none, Named::Escape);
    for message in frames.send(canard.view(), [escape]) {
        finish(&mut canard, message).await;
    }
    assert!(!shows(&canard, "Create \"tea\""));
    assert_eq!(target(&canard), topic("boats"));
    frames.send(canard.view(), []);
    assert!(frames.is_focused(canard.view(), composer));
}

#[tokio::test]
async fn an_answer_goes_to_the_topic_of_its_message() {
    let (_server, mut canard) = unrolled().await;
    write(&mut canard, Pane::Main, "Coming").await;
    let lunch = newest(&canard, "").await.unwrap();
    chat(&mut canard, reply(&lunch)).await;
    assert_eq!(target(&canard), topic(""));
    assert_eq!(draft(&canard, ""), "Coming");
    compose(&mut canard, composer::Message::Submit(topic(""))).await;
    let sent = newest(&canard, "").await.unwrap().content;
    assert!(
        sent.contains("Lunch is ready.") && sent.ends_with("Coming"),
        "{sent}"
    );
    chat(&mut canard, chat::Message::WriteTo("boats".into())).await;
    assert_eq!(target(&canard), topic("boats"));
}

#[tokio::test]
async fn a_channel_that_needs_topics_offers_no_general_chat() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, HELP).await;
    choose(&mut canard, HELP, Some(View::Unrolled)).await;
    let base = Base::Channel(HELP);
    let target = state(&canard).chat.destination(Pane::Main, &base);
    assert!(target.name().is_some_and(|name| !name.is_empty()));
    for query in ["", "general chat"] {
        compose(&mut canard, composer::Message::ChooseTopic).await;
        compose(&mut canard, composer::Message::FindTopic(query.into())).await;
        let words = words(&canard);
        // The search text is not offered as the name of a new topic.
        let offered = words.iter().filter(|it| *it == "general chat").count();
        assert!(offered <= usize::from(!query.is_empty()), "{words:?}");
    }
}

#[tokio::test]
async fn drafts_stay_with_their_topics_in_every_view() {
    let (_server, mut canard) = unrolled().await;
    write(&mut canard, Pane::Main, "I have oars").await;
    chat(&mut canard, chat::Message::SelectTopic("boats".into())).await;
    assert_eq!(draft(&canard, "boats"), "I have oars");
    finish(&mut canard, panes(panes::Message::Escape)).await;
    choose(&mut canard, GENERAL, None).await;
    assert_eq!(draft(&canard, "boats"), "I have oars");
    assert_eq!(target(&canard), topic(""));
    choose(&mut canard, GENERAL, Some(View::Unrolled)).await;
    say(&mut canard, GENERAL, "", "Soup!").await;

    // When the user returns, the draft is still shown.
    visit(&mut canard, ENGINEERING).await;
    visit(&mut canard, GENERAL).await;
    assert_eq!(target(&canard), topic("boats"));
    assert!(shows(&canard, "I have oars"));
}

#[tokio::test]
async fn an_edit_uses_the_composer_until_it_is_done() {
    let (_server, mut canard) = unrolled().await;
    compose(&mut canard, composer::Message::Submit(topic("boats"))).await;
    chat(&mut canard, chat::Message::WriteTo("tea".into())).await;
    write(&mut canard, Pane::Main, "Green").await;
    compose(&mut canard, composer::Message::Submit(topic("tea"))).await;
    hear_of(&mut canard, "tea").await;
    chat(&mut canard, chat::Message::WriteTo("boats".into())).await;
    write(&mut canard, Pane::Main, "I have oars").await;

    let id = newest(&canard, "tea").await.unwrap().id;
    let edit = context::Message::Edit {
        id,
        pane: Pane::Main,
    };
    finish(&mut canard, panes(panes::Message::Context(edit))).await;
    write(&mut canard, Pane::Main, ", or black").await;
    assert_eq!(target(&canard), topic("tea"));
    // A reply to another message doesn't replace the edit.
    let boats = newest(&canard, "boats").await.unwrap();
    chat(&mut canard, reply(&boats)).await;
    assert_eq!(target(&canard), topic("tea"));
    compose(&mut canard, composer::Message::SaveEdit).await;
    assert_eq!(
        newest(&canard, "tea").await.unwrap().content,
        "Green, or black"
    );
    assert_eq!(target(&canard), topic("boats"));
    assert_eq!(draft(&canard, "boats"), "I have oars");
}

#[tokio::test]
async fn a_message_that_was_not_sent_comes_back_with_its_topic() {
    let (server, mut canard) = unrolled().await;
    server.set("sends", "fail").unwrap();
    write(&mut canard, Pane::Main, "I have oars").await;
    compose(&mut canard, composer::Message::Submit(topic("boats"))).await;
    chat(&mut canard, chat::Message::WriteTo("".into())).await;
    assert!(shows(&canard, "I have oars"));
    let id = (0..9).find(|id| state(&canard).chat.outgoing(*id).is_some());
    let edit = chat::Message::Edit(id.unwrap());
    write(&mut canard, Pane::Main, "Soup").await;
    chat(&mut canard, edit.clone()).await;
    assert_eq!(draft(&canard, ""), "Soup", "nothing is overwritten");
    assert_eq!(draft(&canard, "boats"), "");
    server.set("sends", "ok").unwrap();
    compose(&mut canard, composer::Message::Submit(topic(""))).await;
    chat(&mut canard, edit).await;
    assert_eq!(target(&canard), topic("boats"));
    assert_eq!(draft(&canard, "boats"), "I have oars");
}

/// The event that the topic "boats" was renamed.
fn renamed(id: i64) -> Event {
    Event::UpdateMessage {
        message_id: id,
        message_ids: vec![id],
        content: None,
        rendered_content: None,
        topic: Some("ships".into()),
        new_stream_id: None,
        stream_id: Some(GENERAL),
        old_topic: Some("boats".into()),
        is_whole_topic: true,
    }
}

#[tokio::test]
async fn a_message_on_its_way_is_below_the_name_that_its_topic_has_now() {
    let (server, mut canard) = unrolled().await;
    server.set("sends", "fail").unwrap();
    for (name, text) in [("boats", "I have oars"), ("", "Any soup?")] {
        chat(&mut canard, chat::Message::WriteTo(name.into())).await;
        write(&mut canard, Pane::Main, text).await;
        compose(&mut canard, composer::Message::Submit(topic(name))).await;
    }
    chat(&mut canard, chat::Message::WriteTo("".into())).await;
    let names = |canard: &Canard, name: &str| {
        let words = words(canard);
        let at = |text: &str| words.iter().rposition(|it| it == text).unwrap();
        let first = &words[at("Lunch is ready.")..at("I have oars")];
        let second = &words[at("I have oars")..at("Any soup?")];
        let count = first.iter().filter(|it| *it == name).count();
        (count, second.contains(&"general chat".to_owned()))
    };
    assert_eq!(names(&canard, "boats"), (1, true), "once for both");
    let id = newest(&canard, "boats").await.unwrap().id;
    let client = canard.orgs[0].client.clone();
    message::rename_topic(&client, id, "ships").await.unwrap();
    receive(&mut canard, Signal::Dispatch(renamed(id))).await;
    assert_eq!(names(&canard, "boats"), (0, true));
    assert_eq!(names(&canard, "ships"), (1, true));
}

#[tokio::test]
async fn names_in_messages_open_a_thread_or_a_card() {
    let (_server, mut canard) = unrolled().await;
    write(&mut canard, Pane::Main, "Me").await;
    let link = format!("/#narrow/channel/{GENERAL}-general/topic/boats");
    chat(&mut canard, chat::Message::LinkClicked(link)).await;
    assert_eq!(
        state(&canard).chat.topic(Pane::Beside),
        Some(&"boats".into())
    );
    let main = state(&canard).conversation_in(Pane::Main);
    assert_eq!(main, Some(Place::channel(GENERAL)));
    finish(&mut canard, panes(panes::Message::Escape)).await;

    let edges = component::anchor::Edges::WORD;
    let id = newest(&canard, "boats").await.unwrap().sender_id;
    chat(&mut canard, chat::Message::Profile { id, edges }).await;
    assert!(state(&canard).card.is_some());
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert_eq!(draft(&canard, "boats"), "Me");
}

#[tokio::test]
async fn a_topic_with_another_name_keeps_its_messages_and_what_is_written() {
    let (_server, mut canard) = unrolled().await;
    write(&mut canard, Pane::Main, "I have oars").await;
    let id = newest(&canard, "boats").await.unwrap().id;
    let client = canard.orgs[0].client.clone();
    message::rename_topic(&client, id, "ships").await.unwrap();
    receive(&mut canard, Signal::Dispatch(renamed(id))).await;
    assert_eq!(target(&canard), topic("ships"));
    assert_eq!(draft(&canard, "ships"), "I have oars");
    assert!(shows(&canard, "ships"));
    assert!(!shows(&canard, "boats"));
    assert!(shows(&canard, "Who has oars?"));
}

#[tokio::test]
async fn only_what_was_seen_is_read_in_every_topic() {
    let (_server, mut canard) = unrolled().await;
    finish(&mut canard, Message::Focused(false)).await;
    let words = "One line\n\n".repeat(12);
    for index in 0..12 {
        let name = ["", "boats"][index % 2];
        say(&mut canard, GENERAL, name, &format!("{words}{index}")).await;
    }
    draw(&mut canard, WINDOW).await;
    let unread = |canard: &Canard, name| canard.orgs[0].unread.after(&topic(name), 0).len();
    let before = [unread(&canard, ""), unread(&canard, "boats")];
    finish(&mut canard, Message::Focused(true)).await;
    draw(&mut canard, WINDOW).await;
    for (name, before) in ["", "boats"].into_iter().zip(before) {
        let after = unread(&canard, name);
        assert!(0 < after && after < before, "{name}: {after} of {before}");
        let is_read = |message: &canard_model::message::Message| {
            message.flags.iter().any(|flag| flag == "read")
        };
        assert!(is_read(&newest(&canard, name).await.unwrap()));
    }
    // The app and the server agree on which messages in the channel are read.
    let narrow = message::channel_narrow(GENERAL);
    let range = message::Range::newest(&narrow, 100);
    let page = message::get(&canard.orgs[0].client, range).await.unwrap();
    for message in page.messages {
        let is_read = message.flags.iter().any(|flag| flag == "read");
        let is_known = !canard.orgs[0].unread.is_unread(message.id);
        assert_eq!(is_read, is_known, "{}", message.id);
    }
}

/// Saves pictures of the view: `PREVIEW=/some/folder cargo test
/// unrolled::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (_server, mut canard) = unrolled().await;
    let theme = canard.theme();
    let save = |name: &str, picture: testing::Picture| {
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        let path = folder.join(format!("{name}.png"));
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    say(&mut canard, GENERAL, "boats", "The red ones are too short.").await;
    say(&mut canard, GENERAL, "", "There is soup left.").await;
    draw(&mut canard, WINDOW).await;
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    let line = ui.find("Who has oars?").unwrap().visible_bounds().unwrap();
    drop(ui);
    let at = Some((line.x + 300.0, line.y - 62.0));
    let picture = testing::picture(canard.view(), WINDOW, at, &theme, 1.0);
    save("unrolled", picture);

    for (name, words) in [
        ("tide tables", "Low at six."),
        ("boat repairs", "It floats again."),
        ("tea", "Out of green."),
        ("", "Then it is black."),
    ] {
        say(&mut canard, GENERAL, name, words).await;
    }
    draw(&mut canard, WINDOW).await;
    compose(&mut canard, composer::Message::ChooseTopic).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    save("unrolled-topics", picture);
    compose(&mut canard, composer::Message::FindTopic("boat".into())).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    save("unrolled-topics-new", picture);
    compose(&mut canard, composer::Message::CancelChoice).await;

    open_menu(&mut canard, GENERAL).await;
    let mut ui = testing::view(canard.view(), WINDOW);
    let item = ui.find("View As").unwrap().visible_bounds().unwrap();
    drop(ui);
    let at = [(item.center().x, item.center().y)];
    let picture = testing::picture_clicked(canard.view(), WINDOW, &at, &theme);
    save("unrolled-menu", picture);
}
