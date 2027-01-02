//! Tests of direct conversations, against a fake server.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use canard_client::api;
use canard_client::event_queue::typing::{Notice, Op};
use canard_client::event_queue::{Event, Signal, subscription, user};
use canard_model::people::People;
use canard_model::place;
use ui::runtime::keyboard::key::Named;

use super::harness::{draw, finish, pair, receive, session, visit};
use super::*;
use crate::home::{Conversation, people, picker};
use crate::panes::search;

const GENERAL: i64 = 2;
/// The ids of the signed-in user and of others in the same organization.
const WREN: i64 = 8;
const INES: i64 = 9;
const TOMASZ: i64 = 10;
const ODALYS: i64 = 11;
const BRAM: i64 = 12;
/// A user in the other organization.
const MAUD: i64 = 51;
/// A deactivated user.
const CORWIN: i64 = 33;
/// The API key of a user.
fn key(id: i64) -> String {
    format!("fa4e{id:028x}")
}

/// A message id that is higher than any on the server.
const LATER: i64 = 1_000_000;

fn with(others: &[i64]) -> People {
    People::new(others.iter().copied().chain([WREN]))
}

fn state(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// Open the conversation with these users, and handle everything that follows.
async fn talk(canard: &mut Canard, others: &[i64]) {
    talk_in(canard, 0, others).await;
}

/// The same in the organization with this id.
async fn talk_in(canard: &mut Canard, org: u64, others: &[i64]) {
    let open = conversation(org, others);
    finish(canard, Message::Home(home::Message::Open(open))).await;
}

fn conversation(org: u64, others: &[i64]) -> Conversation {
    Conversation {
        org: org::Id(org),
        people: with(others),
    }
}

/// A message for the app of an organization.
fn within(org: u64, message: panes::Message) -> Message {
    Message::Org {
        id: org::Id(org),
        msg: org::Message::Panes(message),
    }
}

async fn write(canard: &mut Canard, words: &str) {
    let paste = text_editor::Edit::Paste(Arc::new(words.to_owned()));
    let typed = chat::composer::Message::Typed(text_editor::Action::Edit(paste));
    finish(canard, chat(chat::Message::Composer(typed))).await;
}

/// The message for Enter in the open conversation.
fn enter(canard: &Canard) -> chat::composer::Message {
    let people = state(canard).sidebar.people().unwrap().clone();
    chat::composer::Message::Submit(chat::Place::Direct(people))
}

async fn send(canard: &mut Canard, words: &str) {
    write(canard, words).await;
    let submit = enter(canard);
    finish(canard, chat(chat::Message::Composer(submit))).await;
}

/// The server reports a new message from `sender` to these users and the
/// signed-in user.
async fn arrive(canard: &mut Canard, id: i64, sender: i64, others: &[i64], words: &str) {
    let people = with(others);
    let message = fixture::direct(id, sender, people.ids(), canard.now, words);
    receive(canard, Signal::Dispatch(Event::Message(message))).await;
}

async fn on_server(client: &Client, others: &[i64]) -> Vec<String> {
    let narrow = api::message::direct_narrow(client, &with(others));
    let page = api::message::get(client, api::message::Range::newest(&narrow, 50)).await;
    page.unwrap()
        .messages
        .into_iter()
        .map(|it| it.content)
        .collect()
}

#[tokio::test]
async fn a_direct_message_goes_to_its_conversation_and_no_other() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "Perfect."));
    assert!(!shows(&canard, "Is the spare gauge calibrated?"));

    send(&mut canard, "See you at two.").await;
    assert!(
        on_server(&client, &[INES])
            .await
            .contains(&"See you at two.".into())
    );
    assert!(shows(&canard, "See you at two."));

    talk(&mut canard, &[TOMASZ]).await;
    assert!(shows(&canard, "Is the spare gauge calibrated?"));
    assert!(!shows(&canard, "See you at two.") && !shows(&canard, "Perfect."));

    // A message in a group doesn't show in the conversation with one of its
    // members.
    talk(&mut canard, &[ODALYS]).await;
    assert!(!shows(&canard, "A wise move."));
    talk(&mut canard, &[ODALYS, BRAM]).await;
    assert!(shows(&canard, "A wise move."));
    visit(&mut canard, GENERAL).await;
    assert!(!shows(&canard, "A wise move."));
}

#[tokio::test]
async fn what_arrives_is_shown_only_in_its_own_conversation() {
    let (_server, mut canard) = session().await;
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    arrive(&mut canard, LATER, INES, &[INES], "It is me.").await;
    arrive(&mut canard, LATER + 1, TOMASZ, &[TOMASZ], "Is it sold?").await;
    arrive(&mut canard, LATER + 2, INES, &[INES, TOMASZ], "All three.").await;
    assert!(shows(&canard, "It is me."));
    assert!(!shows(&canard, "Is it sold?") && !shows(&canard, "All three."));
    // All conversations are in the list, sorted by newest message.
    let recent = canard.orgs[0].direct.recent();
    let recent: Vec<_> = recent
        .into_iter()
        .take(3)
        .map(|(people, _)| people)
        .collect();
    assert_eq!(
        recent,
        [with(&[INES, TOMASZ]), with(&[TOMASZ]), with(&[INES])]
    );
    talk(&mut canard, &[INES, TOMASZ]).await;
    assert!(shows(&canard, "All three.") && !shows(&canard, "It is me."));
}

#[tokio::test]
async fn enter_after_a_switch_sends_nothing_to_the_other_conversation() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    talk(&mut canard, &[INES]).await;
    write(&mut canard, "for Ines").await;
    let late = enter(&canard);
    talk(&mut canard, &[TOMASZ]).await;
    assert!(
        state(&canard)
            .chat
            .composer
            .text(&chat::Place::Direct(with(&[TOMASZ])))
            .text()
            .trim()
            .is_empty()
    );
    write(&mut canard, "for Tomasz").await;

    // An Enter that belongs to another conversation doesn't send this draft.
    let mixed = chat::composer::Message::Submit(chat::Place::Direct(with(&[INES])));
    finish(&mut canard, chat(chat::Message::Composer(mixed))).await;
    assert!(
        !on_server(&client, &[INES])
            .await
            .contains(&"for Tomasz".into())
    );
    finish(&mut canard, chat(chat::Message::Composer(late))).await;
    assert!(
        !on_server(&client, &[TOMASZ])
            .await
            .iter()
            .any(|it| it.starts_with("for "))
    );

    let submit = enter(&canard);
    finish(&mut canard, chat(chat::Message::Composer(submit))).await;
    assert!(
        on_server(&client, &[TOMASZ])
            .await
            .contains(&"for Tomasz".into())
    );
    assert!(
        !on_server(&client, &[INES])
            .await
            .contains(&"for Tomasz".into())
    );
}

#[tokio::test]
async fn a_direct_message_that_failed_waits_where_it_was_written() {
    let (server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    server.set("sends", "once").unwrap();
    send(&mut canard, "A bad line.").await;
    assert!(shows(&canard, "Retry"));
    talk(&mut canard, &[TOMASZ]).await;
    assert!(!shows(&canard, "Retry") && !shows(&canard, "A bad line."));
    talk(&mut canard, &[INES]).await;
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click("Retry").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert!(!shows(&canard, "Retry"));
    let sent = on_server(&client, &[INES]).await;
    assert_eq!(sent.iter().filter(|it| *it == "A bad line.").count(), 1);
    assert!(
        !on_server(&client, &[TOMASZ])
            .await
            .contains(&"A bad line.".into())
    );
}

#[tokio::test]
async fn every_unread_direct_message_counts_until_it_is_seen() {
    let (_server, mut canard) = session().await;
    let total = |canard: &Canard| canard.orgs[0].unread.direct();
    let count = |canard: &Canard, others: &[i64]| canard.orgs[0].unread.count(&with(others));
    assert_eq!(
        (count(&canard, &[INES]), count(&canard, &[ODALYS, BRAM])),
        (2, 1)
    );
    let before = total(&canard);
    canard.focus = Focus::Held;
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(count(&canard, &[INES]), 0);
    assert_eq!(count(&canard, &[ODALYS, BRAM]), 1);
    assert_eq!(total(&canard), before - 2);
    // The messages are also read on the server.
    let client = canard.orgs[0].client.clone();
    let narrow = api::message::direct_narrow(&client, &with(&[INES]));
    let page = api::message::get(&client, api::message::Range::newest(&narrow, 1)).await;
    let newest = &page.unwrap().messages[0];
    assert!(newest.flags.iter().any(|flag| flag == "read"));
}

#[tokio::test]
async fn what_was_missed_is_there_after_a_reconnect() {
    let (_server, mut canard) = session().await;
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    let server = canard.orgs[0].client.base_url();
    let ines = Client::new(server, "ines@tidepool.test", key(INES));
    let sent = api::message::send_direct(&ines, &with(&[INES]), "While you were out").await;
    sent.unwrap();
    let sent = api::message::send_direct(&ines, &with(&[INES, TOMASZ]), "To both").await;
    sent.unwrap();
    assert!(!shows(&canard, "While you were out"));
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(&mut canard, connected.unwrap()).await;
    assert!(shows(&canard, "While you were out") && !shows(&canard, "To both"));
    talk(&mut canard, &[INES, TOMASZ]).await;
    assert!(shows(&canard, "To both") && !shows(&canard, "While you were out"));
}

#[tokio::test]
async fn a_restart_opens_the_same_direct_conversation() {
    let (_server, mut canard) = session().await;
    talk(&mut canard, &[ODALYS, BRAM]).await;
    saved(&mut canard.orgs[0]);
    let canard = restart();
    assert!(canard.home.is_shown());
    assert_eq!(
        state(&canard).sidebar.people(),
        Some(&with(&[ODALYS, BRAM]))
    );
}

#[tokio::test]
async fn a_conversation_from_before_the_person_had_another_id_is_closed() {
    /// The new id of the signed-in user.
    const NEW: i64 = 77;

    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    talk(&mut canard, &[INES]).await;
    write(&mut canard, "for Ines").await;
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    let Some(Message::EventQueue { id, signal }) = connected else {
        panic!("the server answers");
    };
    let Signal::Connected(mut initial) = signal else {
        panic!("it is the start of a connection");
    };
    initial.self_user_id = NEW;
    initial.recent.clear();
    let signal = Signal::Connected(initial);
    let client = canard.orgs[0].client.clone();
    finish(&mut canard, Message::EventQueue { id, signal }).await;
    assert_eq!(canard.home.open(), None);
    assert!(canard.home.is_shown(), "among the direct messages");
    assert_eq!(state(&canard).sidebar.people(), None);
    assert_eq!(state(&canard).sidebar.channel(), Some(GENERAL));
    let sidebar = {
        let view = home::sidebar(&canard.home, &canard.orgs);
        let mut ui = testing::view(view, (264.0, 9000.0));
        testing::wait(&mut ui);
        testing::words(&mut ui).join("\n")
    };
    assert!(!sidebar.contains("Wren Halloway"), "{sidebar}");
    let people = with(&[INES]);
    let late = chat::composer::Message::Submit(chat::Place::Direct(people));
    finish(&mut canard, chat(chat::Message::Composer(late))).await;
    assert!(
        !on_server(&client, &[INES])
            .await
            .contains(&"for Ines".into())
    );

    // A conversation that was saved as the open one is closed too, after a
    // restart.
    finish(&mut canard, Message::Home(home::Message::Enter)).await;
    canard
        .visits
        .set_direct(Some((&canard.orgs[0].account, &with(&[INES]))));
    canard.visits.is_home = true;
    canard.visits.save();
    saved(&mut canard.orgs[0]);
    let canard = restart();
    assert_eq!(canard.home.open(), None);
    assert_eq!(state(&canard).sidebar.people(), None);
}

#[tokio::test]
async fn whoever_left_can_be_read_but_not_written_to() {
    let (_server, mut canard) = session().await;
    talk(&mut canard, &[TOMASZ]).await;
    draw(&mut canard, WINDOW).await;
    let reason = "This account is deactivated.";
    assert!(!shows(&canard, reason));
    let left = user::Change::Active {
        user_id: TOMASZ,
        is_active: false,
    };
    receive(&mut canard, Signal::Dispatch(Event::User(left))).await;
    assert!(shows(&canard, "Is the spare gauge calibrated?"));
    assert!(shows(&canard, reason));
    let org = &canard.orgs[0];
    assert!(!org.users.iter().any(|user| user.id == TOMASZ));
    assert_eq!(org.name_of(TOMASZ), Some("Tomasz Brzeg"));
}

fn typing(sender_id: i64, others: &[i64], op: Op) -> Signal {
    let place = place::Place::Direct(with(others));
    Signal::Dispatch(Event::Typing(Notice {
        sender_id,
        place,
        op,
    }))
}

#[tokio::test]
async fn typing_shows_in_its_conversation_and_ends_with_the_message() {
    let (_server, mut canard) = session().await;
    talk(&mut canard, &[INES]).await;
    // Don't wait for the typing notification to expire.
    let notice = |canard: &mut Canard, signal| {
        let id = canard.orgs[0].id;
        let _ = canard.update(Message::EventQueue { id, signal });
    };
    notice(&mut canard, typing(TOMASZ, &[TOMASZ], Op::Start));
    notice(&mut canard, typing(INES, &[INES, TOMASZ], Op::Start));
    notice(&mut canard, typing(WREN, &[INES], Op::Start));
    assert!(!shows(&canard, "is typing\u{2026}"));
    notice(&mut canard, typing(INES, &[INES], Op::Start));
    assert!(shows(&canard, "is typing\u{2026}"));
    notice(&mut canard, typing(INES, &[INES], Op::Stop));
    assert!(!shows(&canard, "is typing\u{2026}"));
    notice(&mut canard, typing(INES, &[INES], Op::Start));
    arrive(&mut canard, LATER, INES, &[INES], "Done.").await;
    assert!(!shows(&canard, "is typing\u{2026}"));
    // `receive` also waits for the typing notification to expire.
    receive(&mut canard, typing(INES, &[INES], Op::Start)).await;
    assert!(!shows(&canard, "is typing\u{2026}"));
}

/// The client of another user that receives typing notifications.
struct Listener {
    server: String,
    email: &'static str,
    key: String,
    queue: String,
    last: i64,
}

impl Listener {
    async fn new(client: &Client, id: i64) -> Self {
        let server = client.base_url().to_owned();
        let email = if id == INES {
            "ines@tidepool.test"
        } else {
            "tomasz@tidepool.test"
        };
        let fields = [("event_types", r#"["typing"]"#)];
        let url = format!("{server}/api/v1/register");
        let request = reqwest::Client::new().post(url).form(&fields);
        let request = request.basic_auth(email, Some(key(id)));
        let answer: serde_json::Value = request.send().await.unwrap().json().await.unwrap();
        Self {
            server,
            email,
            key: key(id),
            queue: answer["queue_id"].as_str().unwrap().to_owned(),
            last: -1,
        }
    }

    async fn received(&mut self) -> Vec<String> {
        let url = format!("{}/api/v1/events", self.server);
        let last = self.last.to_string();
        let fields = [
            ("queue_id", self.queue.as_str()),
            ("last_event_id", &last),
            ("dont_block", "true"),
        ];
        let request = reqwest::Client::new().get(url).query(&fields);
        let request = request.basic_auth(self.email, Some(&self.key));
        let answer: serde_json::Value = request.send().await.unwrap().json().await.unwrap();
        let events = answer["events"].as_array().unwrap();
        let typing = events.iter().filter(|it| it["type"] == "typing");
        let received = typing
            .map(|it| it["op"].as_str().unwrap().to_owned())
            .collect();
        if let Some(event) = events.last() {
            self.last = event["id"].as_i64().unwrap();
        }
        received
    }
}

#[tokio::test]
async fn typing_is_sent_unless_the_user_turned_it_off() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let mut ines = Listener::new(&client, INES).await;
    let mut tomasz = Listener::new(&client, TOMASZ).await;
    talk(&mut canard, &[INES]).await;
    write(&mut canard, "well").await;
    assert_eq!(ines.received().await, ["start", "stop"], "a pause ends it");
    assert!(tomasz.received().await.is_empty());

    canard.orgs[0]
        .panes
        .as_mut()
        .unwrap()
        .typing
        .policy
        .is_sent_direct = false;
    write(&mut canard, "then").await;
    assert!(ines.received().await.is_empty());
}

fn pick(message: picker::Message) -> Message {
    Message::Home(home::Message::Picker(message))
}

#[tokio::test]
async fn whom_to_write_to_is_chosen_by_name() {
    let (_server, mut canard) = session().await;
    let compose = Message::Home(home::Message::Compose);
    finish(&mut canard, compose).await;
    assert!(shows(&canard, "New Message"));
    let (mut other, _) = picker::State::new();
    let offers = |picker: &picker::State, name: &'static str| {
        let view = picker::view(picker, &canard.orgs);
        testing::view(view, (600.0, 9000.0)).find(name).is_ok()
    };
    assert!(offers(&other, "Sunniva Rask"));
    let _ = other.update(picker::Message::Find("corwin".into()));
    assert!(!offers(&other, "Corwin Ashdown"), "they left");
    let _ = other.update(picker::Message::Find("mirem".into()));
    assert!(offers(&other, "Mirembe Atuhaire"));
    assert!(!offers(&other, "Sunniva Rask"));
    finish(&mut canard, pick(picker::Message::Toggle(org::Id(0), 18))).await;
    finish(&mut canard, pick(picker::Message::Toggle(org::Id(0), INES))).await;
    press(&mut canard, "Create Group DM");
    assert!(!shows(&canard, "New Message"));
    assert_eq!(state(&canard).sidebar.people(), Some(&with(&[18, INES])));
}

#[tokio::test]
async fn whom_one_may_not_write_to_can_not_be_chosen() {
    let (_server, mut canard) = session().await;
    canard.orgs[0].direct.rights.with = Some(Arc::new(HashSet::from([INES])));
    let compose = Message::Home(home::Message::Compose);
    finish(&mut canard, compose).await;
    finish(&mut canard, pick(picker::Message::Toggle(org::Id(0), 18))).await;
    press(&mut canard, "Create DM");
    assert!(shows(&canard, "New Message"));
    finish(&mut canard, pick(picker::Message::Toggle(org::Id(0), INES))).await;
    press(&mut canard, "Create Group DM");
    assert_eq!(state(&canard).sidebar.people(), Some(&with(&[18, INES])));
    assert!(canard.orgs[0].person(CORWIN).is_some());
}

#[tokio::test]
async fn everything_goes_through_the_account_of_the_conversation() {
    let (_servers, mut canard) = pair().await;
    let clients = [0, 1].map(|it: usize| canard.orgs[it].client.clone());
    // The user has the same id in both organizations, so the ids in their notes
    // to themselves are the same too.
    talk_in(&mut canard, 0, &[]).await;
    write(&mut canard, "a draft for the workshop").await;
    talk_in(&mut canard, 1, &[]).await;
    let draft = |canard: &Canard, org: usize| {
        let place = chat::Place::Direct(with(&[]));
        let panes = canard.orgs[org].panes.as_ref().unwrap();
        panes.chat.composer.text(&place).text().trim().to_owned()
    };
    assert_eq!(draft(&canard, 0), "a draft for the workshop");
    assert_eq!(draft(&canard, 1), "");

    let typed = text_editor::Edit::Paste(Arc::new("Buy beans.".to_owned()));
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    let _ = ui.click("Message @Wren Halloway");
    drop(ui);
    let typed = chat::composer::Message::Typed(text_editor::Action::Edit(typed));
    let typed = panes::Message::Chat(chat::Message::Composer(typed));
    finish(&mut canard, within(1, typed)).await;
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    ui.click("Buy beans.").unwrap();
    let _ = ui.tap_key(Named::Enter);
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert!(shows(&canard, "Buy beans."));
    let beans = "Buy beans.".to_owned();
    assert!(on_server(&clients[1], &[]).await.contains(&beans));
    assert!(!on_server(&clients[0], &[]).await.contains(&beans));
    talk_in(&mut canard, 0, &[]).await;
    assert!(!shows(&canard, "Buy beans."));
}

#[tokio::test]
async fn pictures_and_reactions_go_through_the_account_of_the_conversation() {
    let (_servers, mut canard) = pair().await;
    talk_in(&mut canard, 1, &[MAUD]).await;
    let pasted = chat::composer::Message::ImagePasted {
        place: chat::Place::Direct(with(&[MAUD])),
        image: testing::bitmap(),
    };
    let pasted = panes::Message::Chat(chat::Message::Composer(pasted));
    finish(&mut canard, within(1, pasted)).await;
    let people = with(&[MAUD]);
    let submit = chat::composer::Message::Submit(chat::Place::Direct(people));
    let submit = panes::Message::Chat(chat::Message::Composer(submit));
    finish(&mut canard, within(1, submit)).await;
    let sent = on_server(&canard.orgs[1].client, &[MAUD]).await;
    let sent = sent.iter().find_map(|it| it.split_once("(/user_uploads/"));
    let (path, _) = sent.unwrap().1.split_once(')').unwrap();
    let mut found = Vec::new();
    for org in &canard.orgs {
        let url = format!("{}/user_uploads/{path}", org.client.base_url());
        let request = reqwest::Client::new().get(url);
        let request = request.basic_auth(org.client.email(), Some(fixture::KEY));
        found.push(request.send().await.unwrap().status().is_success());
    }
    assert_eq!(found, [false, true]);

    let client = canard.orgs[1].client.clone();
    let narrow = api::message::direct_narrow(&client, &with(&[MAUD]));
    let newest = || api::message::get(&client, api::message::Range::newest(&narrow, 1));
    let message = newest().await.unwrap().messages.remove(0);
    let react = chat::reactions::Message::Add {
        message_id: message.id,
        emoji: emoji::Emoji {
            name: "thumbs_up".into(),
            code: "1f44d".into(),
            kind: emoji::Kind::default(),
        },
    };
    let react = panes::Message::Chat(chat::Message::Reactions(react));
    finish(&mut canard, within(1, react)).await;
    let reacted = newest().await.unwrap().messages.remove(0).reactions;
    assert_eq!(reacted.len(), message.reactions.len() + 1);
}

#[tokio::test]
async fn what_is_seen_is_read_in_its_own_organization() {
    let (_servers, mut canard) = pair().await;
    let unread = [0, 1].map(|it: usize| canard.orgs[it].unread.direct());
    assert!(unread[0] > 0);
    let newer = fixture::direct(LATER, MAUD, with(&[MAUD]).ids(), canard.now, "Hello?");
    let signal = Signal::Dispatch(Event::Message(newer));
    let id = org::Id(1);
    finish(&mut canard, Message::EventQueue { id, signal }).await;
    assert_eq!(canard.orgs[1].unread.direct(), unread[1] + 1);
    canard.focus = Focus::Held;
    // The People page doesn't mark anything as read.
    finish(&mut canard, Message::Home(home::Message::People)).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(canard.orgs[1].unread.direct(), unread[1] + 1);
    talk_in(&mut canard, 1, &[MAUD]).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "Hello?"));
    assert_eq!(canard.orgs[1].unread.count(&with(&[MAUD])), 0);
    assert_eq!(canard.orgs[0].unread.direct(), unread[0]);
}

#[tokio::test]
async fn the_list_has_the_conversations_of_all_organizations() {
    let (_servers, mut canard) = pair().await;
    finish(&mut canard, Message::Home(home::Message::People)).await;
    let names = |canard: &Canard| {
        let mut ui = testing::view(home::sidebar(&canard.home, &canard.orgs), (264.0, 9000.0));
        testing::wait(&mut ui);
        testing::words(&mut ui)
    };
    let list = names(&canard);
    let place = |list: &[String], name: &str| list.iter().position(|it| it == name);
    assert!(place(&list, "Ines Corvalho") < place(&list, "Maud Pettifer"));
    let maud = place(&list, "Maud Pettifer").unwrap();
    assert_eq!(list[maud + 1], "Allotment Twelve");
    // A new message moves the conversation to the top, although its id is lower
    // than those in the other organization.
    let id = canard.orgs[1].direct.recent()[0].1.id + 1;
    let newer = fixture::direct(id, MAUD, with(&[MAUD]).ids(), canard.now + 60, "Hello?");
    let newer = org::Org::handle_event(&mut canard.orgs[1], Event::Message(newer));
    drop(newer);
    let list = names(&canard);
    assert!(place(&list, "Maud Pettifer") < place(&list, "Ines Corvalho"));
}

#[tokio::test]
async fn an_organization_without_a_connection_does_not_block_the_others() {
    let ([_tidepool, allotment], mut canard) = pair().await;
    drop(allotment);
    let signal = Signal::Disconnected;
    let id = org::Id(1);
    finish(&mut canard, Message::EventQueue { id, signal }).await;
    // The server of the third organization never responded.
    let mut unknown = fixture::account();
    unknown.server_url = "http://127.0.0.1:1".into();
    canard.orgs.push(org::Org::new(org::Id(2), unknown));
    canard.active_org = 2;
    finish(&mut canard, Message::Home(home::Message::Enter)).await;
    assert!(shows(&canard, "Ines Corvalho") && shows(&canard, "Maud Pettifer"));
    talk_in(&mut canard, 1, &[MAUD]).await;
    talk_in(&mut canard, 0, &[INES]).await;
    send(&mut canard, "Still here.").await;
    let client = canard.orgs[0].client.clone();
    let sent = on_server(&client, &[INES]).await;
    assert!(sent.contains(&"Still here.".to_owned()));
}

#[tokio::test]
async fn the_tile_goes_back_to_the_conversation_and_an_organization_to_its_channel() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "Perfect."));
    finish(&mut canard, Message::SelectOrg(0)).await;
    assert_eq!(place(&canard).unwrap().0, GENERAL);
    assert!(!shows(&canard, "Perfect."));
    saved(&mut canard.orgs[0]);
    finish(&mut canard, Message::Home(home::Message::Enter)).await;
    assert!(shows(&canard, "Perfect."));

    // The direct conversation and the channel are still open after a restart.
    let mut canard = restart();
    assert_eq!(state(&canard).sidebar.people(), Some(&with(&[INES])));
    let _ = canard.update(Message::SelectOrg(0));
    assert_eq!(place(&canard).unwrap().0, GENERAL);
}

#[tokio::test]
async fn message_in_a_menu_goes_to_the_conversation_and_a_channel_leaves_it() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let person = panes::context::Target::Person(TOMASZ);
    let menu = panes::context::Message::Open(person);
    finish(&mut canard, panes(panes::Message::Context(menu))).await;
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        ui.click("Message").unwrap();
        ui.into_messages().collect()
    };
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert_eq!(canard.home.shown(), Some(&conversation(0, &[TOMASZ])));
    // A link in a message can open a channel this way.
    visit(&mut canard, GENERAL).await;
    assert!(!canard.home.is_shown());
    assert_eq!(place(&canard).unwrap().0, GENERAL);
    assert_eq!(canard.home.open(), Some(&conversation(0, &[TOMASZ])));
}

#[tokio::test]
async fn a_channel_below_a_conversation_is_followed() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    talk(&mut canard, &[INES]).await;
    // A reconnect doesn't change what is open.
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(&mut canard, connected.unwrap()).await;
    assert_eq!(state(&canard).sidebar.people(), Some(&with(&[INES])));
    // The user unsubscribes from the channel in another client.
    let gone = canard.orgs[0].streams.iter().find(|it| it.id == GENERAL);
    let left = Event::Subscription {
        op: subscription::Op::Remove,
        subscriptions: gone.cloned().into_iter().collect(),
    };
    receive(&mut canard, Signal::Dispatch(left)).await;
    assert_eq!(state(&canard).sidebar.people(), Some(&with(&[INES])));
    finish(&mut canard, Message::SelectOrg(0)).await;
    assert_ne!(place(&canard).unwrap().0, GENERAL);
}

#[tokio::test]
async fn an_account_that_signs_out_takes_its_conversation_along() {
    let (_servers, mut canard) = pair().await;
    talk_in(&mut canard, 1, &[MAUD]).await;
    canard.sign_out(org::Id(1));
    assert_eq!(canard.home.open(), None);
    assert!(!shows(&canard, "Maud Pettifer") && shows(&canard, "Ines Corvalho"));
}

#[test]
fn a_page_of_thousands_of_people_builds_only_those_in_view() {
    let mut org = fixture::org();
    let ada = org.users[0].clone();
    let many = (1000..5000).map(|id| canard_model::user::User {
        id,
        full_name: format!("Person {id}"),
        ..ada.clone()
    });
    org.users.extend(many);
    let mut canard = canard(vec![org]);
    let _ = canard.update(Message::Home(home::Message::People));
    let find = |words: &str| {
        let find = people::Message::Find(words.into());
        Message::Home(home::Message::Page(find))
    };
    let _ = canard.update(find("person"));
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    let words = testing::words(&mut ui);
    drop(ui);
    let rows = words.iter().filter(|it| it.starts_with("Person ")).count();
    assert!(rows > 0 && rows < 40, "{rows}");

    let _ = canard.update(find("person 4321"));
    assert!(shows(&canard, "Results \u{2014} 1"));
    press(&mut canard, "Person 4321");
    let open = Conversation {
        org: org::Id(0),
        people: People::new([1, 4321]),
    };
    assert_eq!(canard.home.shown(), Some(&open));
}

#[test]
fn the_page_lists_those_one_talks_to_and_its_search_finds_everyone() {
    let mut canard = canard(vec![fixture::org()]);
    let page = |message| Message::Home(home::Message::Page(message));
    let show = |tab| page(people::Message::Show(tab));
    let _ = canard.update(Message::Home(home::Message::People));
    assert!(shows(&canard, "No one is online"));
    let _ = canard.update(show(people::Tab::All));
    assert!(shows(&canard, "No one here yet"));

    // The user with id 5 is offline, and the one with id 3 is only in a group.
    let direct = &mut canard.orgs[0].direct;
    direct.receive(People::new([1, 5]), 70, 100);
    direct.receive(People::new([1, 5, 3]), 71, 200);
    assert!(shows(&canard, "All \u{2014} 2"));
    assert!(shows(&canard, "Noor Haddad") && !shows(&canard, "Imke Brandt"));
    let _ = canard.update(show(people::Tab::Online));
    assert!(shows(&canard, "Online \u{2014} 1"));
    assert!(shows(&canard, "Teo Marchetti"));

    let _ = canard.update(page(people::Message::Find("imke".into())));
    assert!(shows(&canard, "Results \u{2014} 1") && shows(&canard, "Imke Brandt"));
    let _ = canard.update(page(people::Message::Find("nobody".into())));
    assert!(shows(&canard, "No one found"));
}

#[tokio::test]
async fn the_profile_beside_a_conversation_is_hidden_in_all_organizations() {
    let (_servers, mut canard) = pair().await;
    talk_in(&mut canard, 1, &[MAUD]).await;
    assert!(shows(&canard, "Role") && shows(&canard, "Member Since"));
    assert!(shows(&canard, "Pronouns"));
    press(&mut canard, testing::symbol("circle_user"));
    assert!(!shows(&canard, "Member Since"));
    talk_in(&mut canard, 0, &[INES]).await;
    assert!(!shows(&canard, "Member Since"));
    // In a group, the button shows the members instead. The setting doesn't
    // affect channels.
    talk_in(&mut canard, 0, &[ODALYS, BRAM]).await;
    let toggle = panes::header::Message::ToggleMembers(window::Room::Beside);
    let _ = canard.update(panes(panes::Message::Header(toggle)));
    assert!(shows(&canard, "Members \u{2014} 3"));
    assert!(!canard.orgs[1].panes.as_ref().unwrap().profile.is_hidden);
    visit(&mut canard, GENERAL).await;
    assert!(state(&canard).shows_members(window::Room::Beside));
}

/// Search the open conversation for this text.
async fn find(canard: &mut Canard, org: u64, words: &str) {
    let typed = search::Message::Type(words.into());
    for message in [typed, search::Message::Submit] {
        finish(canard, within(org, panes::Message::Search(message))).await;
    }
}

/// The search results of an organization.
fn found(canard: &Canard, org: usize) -> Vec<String> {
    let panes = canard.orgs[org].panes.as_ref().unwrap();
    let found = panes.search.found();
    found.map(|message| message.content.clone()).collect()
}

#[tokio::test]
async fn a_search_stays_in_its_direct_conversation() {
    const THANKS: &str = "Thank you for earlier. That helped a lot.";

    let (_server, mut canard) = session().await;
    // The word was also sent in a channel.
    visit(&mut canard, GENERAL).await;
    assert!(shows(&canard, "Search Tidepool Workshop"));
    find(&mut canard, 0, "lot").await;
    let everywhere = found(&canard, 0);
    assert!(!everywhere.is_empty() && !everywhere.iter().any(|it| it == THANKS));

    talk(&mut canard, &[INES]).await;
    draw(&mut canard, WINDOW).await;
    assert!(found(&canard, 0).is_empty(), "that was another search");
    assert!(shows(&canard, "Search Ines Corvalho"));
    find(&mut canard, 0, "lot").await;
    assert_eq!(found(&canard, 0), [THANKS]);
    // The results don't show their conversation, because all of them are from
    // the same one.
    assert!(!shows(&canard, "\u{203a}") && !shows(&canard, "No results"));

    // A click on a result scrolls to the message, and the conversation stays
    // open.
    let id = state(&canard).search.found().next().unwrap().id;
    let place = chat::Place::Direct(with(&[INES]));
    let choose = search::Message::Choose {
        place: place.clone(),
        id,
    };
    let opened = canard.update(within(0, panes::Message::Search(choose)));
    for message in testing::finish(opened).await {
        // `finish` also waits for the end of the highlight. The message that
        // removes it is skipped here.
        if !format!("{message:?}").contains("Unmark") {
            let _ = canard.update(message);
        }
    }
    assert_eq!(state(&canard).place(), Some(place));
    assert_eq!(state(&canard).chat.marked(), Some(id));
    assert_eq!(found(&canard, 0), [THANKS], "the results stay");

    // The search works in a group too.
    talk(&mut canard, &[ODALYS, BRAM]).await;
    find(&mut canard, 0, "lot").await;
    assert!(shows(&canard, "No results"));
    find(&mut canard, 0, "wise").await;
    assert_eq!(found(&canard, 0), ["A wise move."]);
    visit(&mut canard, GENERAL).await;
    assert!(shows(&canard, "Search Tidepool Workshop"));
}

#[tokio::test]
async fn a_search_goes_through_the_account_of_the_conversation() {
    let (_servers, mut canard) = pair().await;
    talk_in(&mut canard, 1, &[MAUD]).await;
    let client = canard.orgs[1].client.clone();
    let people = canard.orgs[1].panes.as_ref().unwrap();
    let people = people.sidebar.people().unwrap().clone();
    let sent = api::message::send_direct(&client, &people, "The heron is back.").await;
    assert!(sent.is_ok());
    find(&mut canard, 1, "heron").await;
    assert_eq!(found(&canard, 1), ["The heron is back."]);
    assert!(found(&canard, 0).is_empty());
}

#[tokio::test]
async fn two_people_with_one_name_are_told_apart_wherever_one_is_named() {
    let (_servers, mut canard) = pair().await;
    let org = &mut canard.orgs[0];
    let ines = org.person(INES).unwrap().clone();
    let double = canard_model::user::User {
        id: LATER,
        email: "ines@elsewhere.example".into(),
        delivery_email: None,
        ..ines.clone()
    };
    org.users.push(double);
    let own = ines.delivery_email.unwrap_or(ines.email);
    let details = [own.as_str(), "ines@elsewhere.example"]
        .map(|email| format!("{email} \u{b7} Tidepool Workshop"));
    let words = |canard: &Canard| {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        testing::words(&mut ui)
    };
    for (id, detail) in [INES, LATER].into_iter().zip(&details) {
        talk(&mut canard, &[id]).await;
        let count = words(&canard).iter().filter(|it| *it == detail).count();
        assert_eq!(count, 2, "in the sidebar and in the header");
        let open = state(&canard).opened(&canard.orgs[0]);
        let Some(chat::Open::Direct(open)) = open else {
            panic!("it is a direct conversation");
        };
        assert!(open.address(true).ends_with(detail.as_str()));
    }

    let page = people::Message::Show(people::Tab::All);
    for message in [home::Message::People, home::Message::Page(page)] {
        finish(&mut canard, Message::Home(message)).await;
    }
    let find = people::Message::Find("ines corv".into());
    finish(&mut canard, Message::Home(home::Message::Page(find))).await;
    let listed = words(&canard);
    let is_listed = |detail: &String| listed.iter().any(|it| it.ends_with(detail.as_str()));
    assert!(details.iter().all(is_listed));

    let compose = Message::Home(home::Message::Compose);
    finish(&mut canard, compose).await;
    let chosen = picker::Message::Toggle(org::Id(0), LATER);
    finish(&mut canard, pick(chosen)).await;
    finish(&mut canard, pick(picker::Message::Find("tomasz".into()))).await;
    // Besides the search results, only the selected user is shown now.
    assert!(words(&canard).contains(&details[1]));
}

/// Saves pictures of direct conversations.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_servers, mut canard) = pair().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        let (view, active) = (canard.view(), canard.theme());
        let picture = testing::picture(view, size, None, &active, 1.0);
        let path = folder.join(format!("{name}-{theme}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let size = (1280.0, 860.0);
    let receive_typing = |canard: &mut Canard, signal| {
        let id = canard.orgs[0].id;
        let _ = canard.update(Message::EventQueue { id, signal });
    };
    draw(&mut canard, size).await;
    save("organization", &canard, size);
    finish(&mut canard, Message::Home(home::Message::Enter)).await;
    draw(&mut canard, size).await;
    save("people", &canard, size);
    let all = people::Message::Show(people::Tab::All);
    finish(&mut canard, Message::Home(home::Message::Page(all))).await;
    let menu = people::Message::Menu(org::Id(0), TOMASZ);
    finish(&mut canard, Message::Home(home::Message::Page(menu))).await;
    save("people-menu", &canard, size);
    let close = panes::context::Message::Close;
    finish(&mut canard, panes(panes::Message::Context(close))).await;
    talk(&mut canard, &[INES]).await;
    draw(&mut canard, size).await;
    receive_typing(&mut canard, typing(INES, &[INES], Op::Start));
    save("one", &canard, size);
    save("one-narrow", &canard, (1000.0, 700.0));
    let profile = panes::header::Message::ToggleMembers(window::Room::Over);
    let _ = canard.update(panes(panes::Message::Header(profile)));
    save("one-narrow-profile", &canard, (1000.0, 700.0));
    find(&mut canard, 0, "a").await;
    save("one-search", &canard, size);
    talk(&mut canard, &[ODALYS, BRAM]).await;
    draw(&mut canard, size).await;
    receive_typing(&mut canard, typing(BRAM, &[ODALYS, BRAM], Op::Start));
    receive_typing(&mut canard, typing(ODALYS, &[ODALYS, BRAM], Op::Start));
    save("group", &canard, size);
    talk_in(&mut canard, 1, &[MAUD]).await;
    draw(&mut canard, size).await;
    save("other", &canard, size);
    talk(&mut canard, &[CORWIN]).await;
    draw(&mut canard, size).await;
    save("left", &canard, size);
    let compose = Message::Home(home::Message::Compose);
    finish(&mut canard, compose).await;
    draw(&mut canard, size).await;
    save("picker", &canard, size);
    finish(&mut canard, pick(picker::Message::Toggle(org::Id(0), INES))).await;
    finish(
        &mut canard,
        pick(picker::Message::Toggle(org::Id(0), TOMASZ)),
    )
    .await;
    finish(&mut canard, pick(picker::Message::Find("o".into()))).await;
    draw(&mut canard, size).await;
    save("picker-many", &canard, size);
    finish(&mut canard, pick(picker::Message::Cancel)).await;

    let ines = canard.orgs[0].person(INES).unwrap().clone();
    canard.orgs[0].users.push(canard_model::user::User {
        id: LATER,
        email: "ines@elsewhere.example".into(),
        delivery_email: None,
        ..ines
    });
    talk(&mut canard, &[LATER]).await;
    draw(&mut canard, size).await;
    save("namesake", &canard, size);
    let compose = Message::Home(home::Message::Compose);
    finish(&mut canard, compose).await;
    finish(
        &mut canard,
        pick(picker::Message::Toggle(org::Id(0), LATER)),
    )
    .await;
    draw(&mut canard, size).await;
    save("namesake-picker", &canard, size);
    finish(&mut canard, pick(picker::Message::Cancel)).await;

    canard.orgs[0].direct = Default::default();
    canard.orgs.truncate(1);
    let page = people::Message::Show(people::Tab::All);
    for message in [home::Message::People, home::Message::Page(page)] {
        finish(&mut canard, Message::Home(message)).await;
    }
    save("people-none", &canard, size);
}
