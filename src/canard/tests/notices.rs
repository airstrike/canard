//! Tests of notifications, with a stand-in for the system.

use canard_client::api;
use canard_client::event_queue::setting::Name;
use canard_client::event_queue::{Event, Signal, unread};
use canard_model::message;
use canard_model::people::People;
use canard_model::topic::Visibility;

use super::harness::{draw, finish, pair, receive, session, visit};
use super::*;
use crate::notification::delivery::{self, Delivery, Error, Notice};
use crate::notification::setting::{Change, Settings};
use crate::notification::{self, News};
use crate::org::alerts::{self, Level};
use crate::panes::chat::time;

const GENERAL: i64 = 2;
const DESIGN: i64 = 3;
/// A message id that is higher than any on the server.
const LATER: i64 = 1_000_000;

/// A new message from another user in a channel, with these flags.
fn post(id: i64, stream_id: i64, topic: &str, words: &str, flags: &[&str]) -> message::Message {
    message::Message {
        stream_id: Some(stream_id),
        flags: flags.iter().map(|flag| (*flag).to_owned()).collect(),
        sender_full_name: "Imke Brandt".into(),
        ..fixture::message(id, 9, topic, time::now(), words)
    }
}

/// A new direct message from another user.
fn direct(canard: &Canard, id: i64, words: &str) -> message::Message {
    let me = canard.orgs[0].me();
    message::Message {
        sender_full_name: "Imke Brandt".into(),
        ..fixture::direct(id, 9, &[9, me], time::now(), words)
    }
}

async fn arrive(canard: &mut Canard, message: message::Message) {
    receive(canard, Signal::Dispatch(Event::Message(message))).await;
}

fn shown(canard: &Canard) -> &[Notice] {
    &canard.notification.delivery.system.shown
}

fn bodies(canard: &Canard) -> Vec<&str> {
    shown(canard).iter().map(|it| it.body.as_str()).collect()
}

fn count(canard: &Canard) -> usize {
    canard.notification.delivery.system.count
}

fn change(change: Change) -> Message {
    Message::Notification(notification::Message::Change(change))
}

fn click(notice: &Notice) -> Message {
    let opened = delivery::Event::Opened(notice.key.clone());
    Message::Notification(notification::Message::Delivery(opened))
}

#[tokio::test]
async fn a_mention_and_a_direct_message_are_notified() {
    let (_server, mut canard) = session().await;
    assert!(shown(&canard).is_empty(), "what is unread is no news");
    assert_eq!(canard.notification.delivery.system.asked, 0);

    arrive(&mut canard, post(LATER, DESIGN, "colors", "hello", &[])).await;
    assert!(shown(&canard).is_empty());

    let words = "**Look**, <b>you</b> @**Wren Halloway**";
    let mention = post(LATER + 1, DESIGN, "colors", words, &["mentioned"]);
    arrive(&mut canard, mention).await;
    let hello = direct(&canard, LATER + 2, "hello");
    arrive(&mut canard, hello).await;
    let [mention, direct] = shown(&canard) else {
        panic!("there are two");
    };
    assert_eq!(mention.title, "Imke Brandt");
    assert_eq!(mention.subtitle.as_deref(), Some("#design > colors"));
    assert_eq!(mention.body, "Look, <b>you</b> @Wren Halloway");
    assert_eq!((direct.subtitle.as_deref(), &*direct.body), (None, "hello"));
    assert_ne!(mention.group, direct.group);

    let again = direct_again(&canard);
    arrive(&mut canard, again).await;
    let [.., first, second] = shown(&canard) else {
        panic!("there are three");
    };
    assert_eq!(first.group, second.group, "one conversation is one group");
    assert_ne!(first.key, second.key);
}

fn direct_again(canard: &Canard) -> message::Message {
    direct(canard, LATER + 3, "are you there?")
}

#[tokio::test]
async fn muted_messages_are_not_notified_but_the_badge_counts_them() {
    let (_server, mut canard) = session().await;
    let before = count(&canard);
    let mention = |id| post(id, DESIGN, "colors", "you", &["mentioned"]);
    for stream in &mut canard.orgs[0].streams {
        stream.is_muted = stream.id == DESIGN;
    }
    arrive(&mut canard, mention(LATER)).await;
    assert!(shown(&canard).is_empty());
    assert_eq!(count(&canard), before + 1);

    let topic = chat::Place::topic(DESIGN, "colors");
    canard.orgs[0].receive_mute(&topic, Visibility::Followed);
    arrive(&mut canard, post(LATER + 1, DESIGN, "colors", "a", &[])).await;
    assert_eq!(bodies(&canard), ["a"], "a followed topic is not muted");

    let _ = canard.orgs[0].apply(alerts::Change::Mute(true));
    arrive(&mut canard, mention(LATER + 2)).await;
    assert_eq!(bodies(&canard), ["a"]);
    assert_eq!(count(&canard), before + 2);
}

#[tokio::test]
async fn direct_messages_follow_personal_settings_even_in_a_muted_organization() {
    let (_server, mut canard) = session().await;
    let before = count(&canard);
    let _ = canard.orgs[0].apply(alerts::Change::Mute(true));
    let mention = post(LATER, DESIGN, "colors", "you", &["mentioned"]);
    arrive(&mut canard, mention).await;
    assert!(shown(&canard).is_empty());

    for (id, personal) in [(LATER + 1, true), (LATER + 3, false)] {
        canard.orgs[0].receive_setting(Name::Personal, personal);
        let hello = direct(&canard, id, "hello");
        arrive(&mut canard, hello).await;
        let mut group = direct(&canard, id + 1, "everyone");
        group.people.push(11);
        arrive(&mut canard, group).await;
        assert_eq!(bodies(&canard), ["hello", "everyone"]);
    }
    assert_eq!(count(&canard), before + 5);
}

#[tokio::test]
async fn the_choices_for_a_channel_come_before_those_for_the_organization() {
    let (_server, mut canard) = session().await;
    let mut id = LATER;
    let mut notifies = async |canard: &mut Canard, flags: &[&str]| {
        id += 1;
        let before = shown(canard).len();
        arrive(canard, post(id, DESIGN, "colors", "words", flags)).await;
        shown(canard).len() > before
    };
    let everyone = ["stream_wildcard_mentioned"];
    assert!(notifies(&mut canard, &everyone).await);
    let _ = canard.orgs[0].apply(alerts::Change::Setting(Name::MentionsOfAll, false));
    assert!(!notifies(&mut canard, &everyone).await);
    for stream in &mut canard.orgs[0].streams {
        stream.notifies_mentions_of_all = Some(true);
    }
    assert!(notifies(&mut canard, &everyone).await);

    let _ = canard.orgs[0].apply(alerts::Change::Level(Level::All));
    assert!(notifies(&mut canard, &[]).await);
    let _ = canard.orgs[0].apply(alerts::Change::LevelOf(DESIGN, Some(Level::Nothing)));
    assert!(!notifies(&mut canard, &["mentioned"]).await);
    let _ = canard.orgs[0].apply(alerts::Change::Level(Level::Nothing));
    let _ = canard.orgs[0].apply(alerts::Change::LevelOf(DESIGN, Some(Level::Mentions)));
    assert!(notifies(&mut canard, &["mentioned"]).await);
    assert!(!notifies(&mut canard, &[]).await);
    let _ = canard.orgs[0].apply(alerts::Change::LevelOf(DESIGN, None));
    assert!(!notifies(&mut canard, &["mentioned"]).await);
}

#[tokio::test]
async fn an_open_conversation_is_notified_only_without_the_focus() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let mention = |id, stream_id| post(id, stream_id, "", "you", &["mentioned"]);
    finish(&mut canard, Message::Focused(true)).await;
    arrive(&mut canard, mention(LATER, GENERAL)).await;
    assert!(shown(&canard).is_empty());
    arrive(&mut canard, mention(LATER + 1, DESIGN)).await;
    assert_eq!(shown(&canard).len(), 1, "another one is not in view");

    // The settings cover the conversation.
    let settings = |message| panes(panes::Message::Settings(message));
    finish(&mut canard, settings(settings::Message::Open)).await;
    arrive(&mut canard, mention(LATER + 2, GENERAL)).await;
    assert_eq!(shown(&canard).len(), 2);
    finish(&mut canard, settings(settings::Message::Close)).await;

    finish(&mut canard, Message::Focused(false)).await;
    arrive(&mut canard, mention(LATER + 3, GENERAL)).await;
    let last = shown(&canard).last().unwrap();
    assert!(last.key.contains(&(LATER + 3).to_string()));
}

#[tokio::test]
async fn notifications_of_read_messages_are_removed() {
    let (_server, mut canard) = session().await;
    for id in [LATER, LATER + 1] {
        let hello = direct(&canard, id, "hello");
        arrive(&mut canard, hello).await;
    }
    let before = count(&canard);
    // The message is read in another client.
    let read = unread::Change::Read(vec![LATER]);
    receive(&mut canard, Signal::Dispatch(Event::Unread(read))).await;
    assert_eq!(shown(&canard).len(), 1);
    assert_eq!(count(&canard), before - 1);

    let deleted = Event::DeleteMessage {
        message_ids: vec![LATER + 1],
    };
    receive(&mut canard, Signal::Dispatch(deleted)).await;
    assert!(shown(&canard).is_empty());

    let hello = direct(&canard, LATER + 2, "hello");
    arrive(&mut canard, hello).await;
    canard.sign_out(org::Id(0));
    finish(&mut canard, Message::Tick).await;
    assert!(shown(&canard).is_empty());
    assert_eq!(count(&canard), 0);
}

#[tokio::test]
async fn a_click_opens_the_message_in_its_organization() {
    let (_servers, mut canard) = pair().await;
    let client = canard.orgs[0].client.clone();
    let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
    let message = post(id.unwrap(), GENERAL, "boats", "ahoy", &["mentioned"]);
    canard.active_org = 1;
    arrive(&mut canard, message.clone()).await;
    let notice = shown(&canard)[0].clone();
    let where_ = notice.subtitle.as_deref().unwrap();
    assert!(where_.starts_with("Tidepool"), "{where_}");

    finish(&mut canard, Message::Focused(true)).await;
    finish(&mut canard, click(&notice)).await;
    assert_eq!(canard.active_org, 0);
    let open = place(&canard);
    assert_eq!(open, Some((GENERAL, Some("boats".to_owned()))));
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "ahoy"));
    assert!(shown(&canard).is_empty());
    assert!(!canard.orgs[0].unread.is_unread(message.id), "it is read");

    // A click on a notification with an invalid key does nothing.
    let stale = Notice {
        key: "gone".into(),
        ..notice
    };
    finish(&mut canard, click(&stale)).await;
    assert_eq!(place(&canard), open);
}

#[tokio::test]
async fn a_click_on_a_direct_message_opens_the_conversation() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let hello = direct(&canard, LATER, "hello");
    let people = hello.conversation().unwrap();
    arrive(&mut canard, hello).await;
    let notice = shown(&canard)[0].clone();
    finish(&mut canard, click(&notice)).await;
    let open = canard.home.shown().map(|it| it.people.clone());
    assert_eq!(open, Some(people));
}

#[tokio::test]
async fn a_click_waits_for_an_organization_that_is_still_connecting() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
    let message = post(id.unwrap(), GENERAL, "boats", "ahoy", &["mentioned"]);
    arrive(&mut canard, message).await;
    let notice = shown(&canard)[0].clone();

    let opened = canard.orgs[0].panes.take();
    finish(&mut canard, click(&notice)).await;
    assert!(canard.pending.is_some());
    canard.orgs[0].panes = opened;
    reconnect(&mut canard).await;
    assert!(canard.pending.is_none());
    let open = place(&canard);
    assert_eq!(open, Some((GENERAL, Some("boats".to_owned()))));
}

/// Connect to the server again, after the event queue expired.
async fn reconnect(canard: &mut Canard) {
    let org = &canard.orgs[0];
    let connected = testing::first(start_event_queue(&org.client, org.id)).await;
    finish(canard, connected.unwrap()).await;
}

#[tokio::test]
async fn missed_messages_are_summarized_in_one_notification() {
    let (_server, mut canard) = session().await;
    let me = canard.orgs[0].me();
    let org = &canard.orgs[0];
    let last = org.newest.unwrap();
    let mut initial = event_queue::Initial {
        self_user_id: me,
        subscriptions: org.streams.clone(),
        realm_users: org.users.clone(),
        realm_name: org.name().to_owned(),
        ..event_queue::Initial::default()
    };
    let unread = |id, place: unread::Place, is_mention| unread::Message {
        id,
        place,
        is_mention,
    };
    let people = unread::Place::Direct(People::new([9, me]));
    let topic = unread::Place::Topic {
        stream_id: DESIGN,
        topic: "colors".into(),
    };
    initial.unread = vec![
        // The app received this message before the connection was lost.
        unread(last, people.clone(), false),
        unread(last + 1, people.clone(), false),
        unread(last + 2, topic.clone(), true),
        unread(last + 3, topic, false),
    ];
    receive(&mut canard, Signal::Connected(initial)).await;
    assert_eq!(bodies(&canard), ["2 new messages"]);
    assert_eq!(shown(&canard)[0].title, canard.orgs[0].name());

    // Many messages arrive at once, for example after the computer was asleep.
    for id in 0..40 {
        let old = message::Message {
            timestamp: time::now() - 3_600,
            ..direct(&canard, LATER + id, "hello")
        };
        // The notification is only updated after the last of them.
        let event = Signal::Dispatch(Event::Message(old));
        let id = canard.orgs[0].id;
        let _ = canard.update(Message::EventQueue { id, signal: event });
    }
    assert_eq!(bodies(&canard), ["2 new messages"]);
    let id = canard.orgs[0].id;
    finish(
        &mut canard,
        Message::Notification(notification::Message::Summarize(id)),
    )
    .await;
    assert_eq!(bodies(&canard), ["42 new messages"]);
    let summary = shown(&canard)[0].clone();
    finish(&mut canard, click(&summary)).await;
    assert!(shown(&canard).is_empty());
}

#[tokio::test]
async fn without_their_text_notifications_name_only_the_organization() {
    let (_server, mut canard) = session().await;
    let secret = direct(&canard, LATER, "the secret");
    arrive(&mut canard, secret).await;
    finish(&mut canard, change(Change::Text(false))).await;
    assert!(shown(&canard).is_empty(), "what showed it is taken back");
    let secret = direct(&canard, LATER + 1, "the secret");
    arrive(&mut canard, secret).await;
    let notice = &shown(&canard)[0];
    let texts = (&*notice.title, notice.subtitle.as_deref(), &*notice.body);
    assert_eq!(texts, (canard.orgs[0].name(), None, "New message"));
}

#[tokio::test]
async fn spoilers_stay_hidden() {
    let (_server, mut canard) = session().await;
    for (id, words, body) in [
        (
            0,
            "```spoiler The end\nShe did it\n```\nSorry",
            "The end (spoiler) Sorry",
        ),
        (1, "```spoiler\nShe did it\n```", "(spoiler)"),
        (
            2,
            "````quote\n```spoiler Who?\nShe did\n```\n````\nNo!",
            "No!",
        ),
        (3, "> ~~~spoiler Who?\n> She did\n> ~~~", "Who? (spoiler)"),
        (4, "```spoiler\nShe did it, without an end", "(spoiler)"),
        (5, "[a.png](/user_uploads/2/a.png)", "a.png"),
        (6, "", "New message"),
    ] {
        let message = direct(&canard, LATER + id, words);
        arrive(&mut canard, message).await;
        assert_eq!(bodies(&canard).last(), Some(&body), "{words}");
    }
    let long = direct(&canard, LATER + 9, &"word ".repeat(400));
    arrive(&mut canard, long).await;
    let body = bodies(&canard).last().unwrap().chars().count();
    assert!(body <= 301);
}

#[tokio::test]
async fn changed_settings_apply_to_the_next_message() {
    let (_server, mut canard) = session().await;
    let requests = |canard: &Canard| canard.notification.delivery.system.asked;
    finish(&mut canard, change(Change::On(false))).await;
    let hello = direct(&canard, LATER, "hello");
    arrive(&mut canard, hello).await;
    assert!(shown(&canard).is_empty());
    assert_eq!(requests(&canard), 0);
    assert!(count(&canard) > 0, "the badge has a switch of its own");
    finish(&mut canard, change(Change::Badge(false))).await;
    assert_eq!(count(&canard), 0);

    finish(&mut canard, change(Change::Sound(false))).await;
    finish(&mut canard, change(Change::On(true))).await;
    assert_eq!(requests(&canard), 1, "the person is asked now");
    let hello = direct(&canard, LATER + 1, "hello");
    arrive(&mut canard, hello).await;
    assert!(!shown(&canard)[0].has_sound);
}

#[test]
fn the_settings_show_why_notifications_do_not_work() {
    let mut canard = canard(vec![fixture::org()]);
    let _ = canard.update(settings(settings::Message::Open));
    let page = settings::Section::Notifications;
    let _ = canard.update(settings(settings::Message::Select(page)));
    assert!(shows(&canard, "Desktop Notifications"));
    for error in [Error::Unpackaged, Error::Refused, Error::Broken] {
        let checked = |result| {
            let checked = delivery::Event::Checked(result);
            Message::Notification(notification::Message::Delivery(checked))
        };
        let _ = canard.update(checked(Err(error)));
        assert!(shows(&canard, error.words()));
        let _ = canard.update(checked(Ok(())));
        assert!(!shows(&canard, error.words()));
    }
    let change = settings::Message::Notification(Change::On(false));
    let _ = canard.update(settings(change));
    assert!(!Settings::load().is_on);
}

#[tokio::test]
async fn the_result_of_the_permission_request_reaches_the_app() {
    let (mut delivery, events) = Delivery::start();
    delivery.ask();
    let first = testing::first(events).await;
    assert_eq!(first, Some(delivery::Event::Checked(Ok(()))));
}

#[test]
fn logs_do_not_contain_the_text_of_a_message() {
    let mut message = fixture::direct(LATER, 9, &[9, 1], time::now(), "the secret");
    message.sender_full_name = "Imke Brandt".into();
    let log = fixture::logged(|| {
        let mut canard = canard(vec![fixture::org()]);
        let id = org::Id(0);
        let news = News::arrived(&message, 1, time::now()).unwrap();
        tracing::info!("{:?}", news.text);
        let signal = Signal::Dispatch(Event::Message(message));
        let _ = canard.update(Message::EventQueue { id, signal });
        let notice = shown(&canard)[0].clone();
        let opened = delivery::Event::Opened(notice.key.clone());
        tracing::info!("{notice:?} {opened:?}");
        let _ = canard.update(click(&notice));
    });
    assert!(log.contains("Notice"));
    for secret in ["secret", "Imke", "harbor.example", "1000000"] {
        assert!(!log.contains(secret), "{log}");
    }
}

/// Saves pictures of the page: `PREVIEW=/some/folder THEME=dark cargo test
/// notices::previews -- --ignored`.
#[test]
#[ignore = "draws pictures"]
fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let name = std::env::var("THEME").unwrap();
    let theme = Theme::from(&ui::theme::scheme::find(&name).unwrap());
    let mut canard = canard(vec![fixture::org()]);
    let _ = canard.update(settings(settings::Message::Open));
    let page = settings::Section::Notifications;
    let _ = canard.update(settings(settings::Message::Select(page)));
    for (file, result) in [
        ("settings", Ok(())),
        ("settings-trouble", Err(Error::Unpackaged)),
    ] {
        let checked = delivery::Event::Checked(result);
        let _ = canard.update(Message::Notification(notification::Message::Delivery(
            checked,
        )));
        let picture = testing::picture_clicked(canard.view(), WINDOW, &[(700.0, 700.0)], &theme);
        let path = folder.join(format!("{file}-{name}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    }
}
