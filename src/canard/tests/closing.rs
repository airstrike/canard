//! Tests of closing the window and opening it again.

use canard_client::event_queue::{Event, Signal};
use canard_model::message;

use super::harness::{finish, receive, session, visit};
use super::*;
use crate::panes::chat::time;

const GENERAL: i64 = 2;
/// A message id that is higher than any on the server.
const LATER: i64 = 1_000_000;

/// Turn "Keep Running in Menu Bar" on or off.
fn keep_running(is_on: bool) -> Message {
    settings(settings::Message::Tray(tray::Message::Show(is_on)))
}

/// Close the open window. Returns whether that quits the app.
async fn close(canard: &mut Canard) -> bool {
    let id = canard.window.unwrap();
    let quits = testing::quits(canard.update(Message::Closed(id))).await;
    assert_eq!(canard.window, None);
    quits
}

#[tokio::test]
async fn closing_the_window_quits_unless_canard_keeps_running_in_the_menu_bar() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, keep_running(true)).await;
    assert!(!close(&mut canard).await);
    finish(&mut canard, Message::Present).await;
    finish(&mut canard, keep_running(false)).await;
    assert!(close(&mut canard).await);
}

#[tokio::test]
async fn the_menu_of_the_icon_quits_with_and_without_a_window() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, keep_running(true)).await;
    let quit = Message::Tray(tray::Message::Quit);
    assert!(testing::quits(canard.update(quit.clone())).await);
    close(&mut canard).await;
    assert!(testing::quits(canard.update(quit)).await);
}

#[tokio::test]
async fn everything_that_shows_the_window_opens_a_single_one() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, keep_running(true)).await;
    let clicked = delivery::Event::Opened(String::new());
    for request in [
        Message::Present,
        Message::Tray(tray::Message::Open),
        Message::Notification(notification::Message::Delivery(clicked)),
        Message::UrlReceived("zulip://login".to_owned().into()),
        Message::Menu(menubar::Message::Settings),
    ] {
        close(&mut canard).await;
        // Both arrive before the window is there.
        drop(canard.update(request.clone()));
        let id = canard.window;
        assert!(id.is_some(), "{request:?}");
        drop(canard.update(request));
        assert_eq!(canard.window, id);
    }
}

#[tokio::test]
async fn the_open_conversation_is_notified_after_its_window_was_closed() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    finish(&mut canard, keep_running(true)).await;
    finish(&mut canard, Message::Focused(true)).await;
    let mention = |id| {
        let words = "you";
        Signal::Dispatch(Event::Message(message::Message {
            stream_id: Some(GENERAL),
            flags: vec!["mentioned".into()],
            sender_full_name: "Imke Brandt".into(),
            ..fixture::message(id, 9, "", time::now(), words)
        }))
    };
    receive(&mut canard, mention(LATER)).await;
    let shown = |canard: &Canard| canard.notification.delivery.system.shown.len();
    assert_eq!(shown(&canard), 0, "the conversation is in view");
    close(&mut canard).await;
    receive(&mut canard, mention(LATER + 1)).await;
    assert_eq!(shown(&canard), 1);
}
