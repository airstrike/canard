//! Tests of closing the window and opening it again.

use canard_client::event_queue::{Event, Signal};
use canard_model::message;
use ui::testing::Request;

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

/// Close the open window with its red button. Returns whether that quits the
/// app.
async fn close(canard: &mut Canard) -> bool {
    let closing = placement::Message::Closing(canard.window.unwrap());
    finish(canard, Message::Placement(closing)).await;
    assert_eq!(canard.window, None);
    testing::quits(canard.update(Message::Closed)).await
}

/// An app that keeps running in the menu bar, with a window in front.
async fn in_front() -> (fake::Server, Canard) {
    let (server, mut canard) = session().await;
    finish(&mut canard, keep_running(true)).await;
    finish(&mut canard, Message::Focused(true)).await;
    (server, canard)
}

/// Handle a message. Returns what that asks macOS to do with a window.
async fn requests(canard: &mut Canard, message: Message) -> Vec<Request> {
    testing::requests(canard.update(message)).await
}

/// Click the icon in the menu bar.
async fn click(canard: &mut Canard) -> Vec<Request> {
    requests(canard, Message::Tray(tray::Message::Toggle)).await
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

#[tokio::test]
async fn every_click_on_the_icon_counts_before_macos_reports_anything() {
    let (_server, mut canard) = in_front().await;
    let first = canard.window;
    assert!(canard.watched().is_some());
    click(&mut canard).await;
    assert_eq!(canard.window, None);
    assert_eq!(canard.watched(), None, "nobody reads in a closed window");
    click(&mut canard).await;
    let second = canard.window;
    assert!(second.is_some() && second != first);
    click(&mut canard).await;
    assert_eq!(canard.window, None);
    click(&mut canard).await;
    let last = canard.window;
    assert!(last.is_some());
    // The first two windows close only now, and the last one stays.
    for _ in 0..2 {
        assert!(!testing::quits(canard.update(Message::Closed)).await);
    }
    assert_eq!(canard.window, last);
}

#[tokio::test]
async fn a_new_window_can_be_closed_before_it_has_the_focus() {
    let (_server, mut canard) = in_front().await;
    close(&mut canard).await;
    click(&mut canard).await;
    let id = canard.window.unwrap();
    // Every new window reports this first.
    finish(&mut canard, Message::Focused(false)).await;
    click(&mut canard).await;
    assert_eq!(canard.window, None);
    // The window is there only now, and gets the focus before it closes.
    finish(&mut canard, Message::Focused(true)).await;
    assert_eq!(canard.watched(), None);
    let closed = requests(&mut canard, Message::Opened(id)).await;
    assert_eq!(closed, [Request::Close(id)]);
}

#[tokio::test]
async fn a_window_behind_another_app_comes_to_the_front_at_every_first_click() {
    let (_server, mut canard) = in_front().await;
    let id = canard.window.unwrap();
    for _ in 0..2 {
        finish(&mut canard, Message::Focused(false)).await;
        assert_eq!(click(&mut canard).await, [Request::Present(id)]);
        finish(&mut canard, Message::Focused(true)).await;
        assert_eq!(canard.window, Some(id));
    }
    finish(&mut canard, Message::Focused(false)).await;
    click(&mut canard).await;
    // The focus has not arrived yet.
    click(&mut canard).await;
    assert_eq!(canard.window, None);
}

#[tokio::test]
async fn only_the_icon_itself_closes_the_window() {
    let (_server, mut canard) = in_front().await;
    let id = canard.window;
    let clicked = delivery::Event::Opened(String::new());
    for request in [
        Message::Present,
        Message::Tray(tray::Message::Open),
        Message::Notification(notification::Message::Delivery(clicked)),
        Message::UrlReceived("zulip://login".to_owned().into()),
    ] {
        for is_focused in [true, false] {
            finish(&mut canard, Message::Focused(is_focused)).await;
            for _ in 0..2 {
                drop(canard.update(request.clone()));
                assert_eq!(canard.window, id, "{request:?}");
            }
        }
    }
}

#[tokio::test]
async fn a_window_that_is_being_minimized_comes_back_if_it_was_asked_for() {
    let (_server, mut canard) = in_front().await;
    let shown = [Request::Present(canard.window.unwrap())];
    finish(&mut canard, Message::Minimizing(true)).await;
    // macOS can't restore the window yet.
    assert_eq!(click(&mut canard).await, []);
    let open = Message::Tray(tray::Message::Open);
    assert_eq!(requests(&mut canard, open).await, []);
    finish(&mut canard, Message::Focused(false)).await;
    let ended = requests(&mut canard, Message::Minimizing(false)).await;
    assert_eq!(ended, shown);

    // The user minimizes it again, and leaves it there for a while.
    finish(&mut canard, Message::Focused(true)).await;
    finish(&mut canard, Message::Minimizing(true)).await;
    finish(&mut canard, Message::Focused(false)).await;
    let ended = requests(&mut canard, Message::Minimizing(false)).await;
    assert_eq!(ended, []);
    assert_eq!(click(&mut canard).await, shown);
}

#[tokio::test]
async fn a_second_click_closes_a_window_that_is_being_minimized() {
    let (_server, mut canard) = in_front().await;
    finish(&mut canard, Message::Minimizing(true)).await;
    click(&mut canard).await;
    click(&mut canard).await;
    assert_eq!(canard.window, None);
    let ended = requests(&mut canard, Message::Minimizing(false)).await;
    assert_eq!(ended, []);
    click(&mut canard).await;
    assert!(canard.window.is_some());
}
