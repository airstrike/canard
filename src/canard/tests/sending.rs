//! Tests of how a message looks while it is being sent, against a fake server.

use canard_client::api;
use canard_client::event_queue::{Event, Signal};
use canard_model::people::People;

use super::harness::{draw, finish, receive, session, visit};
use super::*;
use crate::panes::chat::{Pane, Place, composer};

const GENERAL: i64 = 2;
const ME: i64 = 8;

/// Type a text in the open conversation and press Enter. The test has to run
/// the returned task, which sends the message.
async fn send(canard: &mut Canard, words: &str) -> Task<Message> {
    let pane = panes_of(canard).chat.pane();
    let say = |message| panes(panes::route(pane)(chat::Message::Composer(message)));
    let paste = text_editor::Edit::Paste(words.to_owned().into());
    let typed = composer::Message::Typed(text_editor::Action::Edit(paste));
    finish(canard, say(typed)).await;
    let place = panes_of(canard).conversation_in(pane).unwrap();
    canard.update(say(composer::Message::Submit(place)))
}

fn panes_of(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// The event for the newest message of the signed-in user.
async fn newest(canard: &Canard) -> Signal {
    let client = &canard.orgs[0].client;
    let id = api::message::newest_sent(client).await.unwrap().unwrap();
    let mut found = api::message::by_ids(client, &[id]).await.unwrap();
    Signal::Dispatch(Event::Message(found.remove(0)))
}

/// The position of the last text with these words.
fn find(canard: &Canard, frames: &mut testing::Frames, words: &str) -> (f32, f32) {
    // Draw several times, so that animations end and the list scrolls to its
    // end.
    for _ in 0..3 {
        frames.find(canard.view(), words);
    }
    let found = frames.find(canard.view(), words);
    let found = found.unwrap_or_else(|| panic!("{words} is in sight"));
    (found.x, found.y)
}

fn times(canard: &Canard, words: &str) -> usize {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::wait(&mut ui);
    let shown = testing::words(&mut ui);
    shown.iter().filter(|it| it.contains(words)).count()
}

async fn finish_all(canard: &mut Canard, answers: Vec<Message>) {
    for answer in answers {
        finish(canard, answer).await;
    }
}

#[tokio::test]
async fn nothing_moves_from_sending_a_message_to_its_arrival() {
    const FIRST: &str = "Two paragraphs to begin with,";
    const NEXT: &str = "and one that goes on.";
    let first = format!("{FIRST}\n\nand **the second** of them :wave:");
    let people = People::new([ME, 9]);
    for place in [
        Place::topic(GENERAL, ""),
        Place::topic(4, "Forecast API"),
        Place::Direct(people),
    ] {
        for hears_first in [false, true] {
            let (_server, mut canard) = session().await;
            if let Some(id) = place.stream_id() {
                visit(&mut canard, id).await;
            }
            finish(&mut canard, panes(panes::Message::Visit(place.clone()))).await;
            draw(&mut canard, WINDOW).await;
            let mut frames = testing::Frames::new(WINDOW);
            // If a thread is open next to the chat, its card there shows the
            // newest message too.
            let is_beside = panes_of(&canard).chat.pane() == Pane::Beside;
            let once = if is_beside { 2 } else { 1 };
            for words in [first.as_str(), NEXT] {
                let sent = send(&mut canard, words).await;
                let shown = if words == NEXT { NEXT } else { FIRST };
                let sending = find(&canard, &mut frames, shown);
                assert_eq!(times(&canard, shown), 1);
                assert_eq!(times(&canard, "Sending"), 0);
                let answers = testing::finish(sent).await;
                let event = newest(&canard).await;
                if hears_first {
                    receive(&mut canard, event).await;
                    assert_eq!(find(&canard, &mut frames, shown), sending);
                    assert_eq!(times(&canard, shown), once);
                    finish_all(&mut canard, answers).await;
                } else {
                    finish_all(&mut canard, answers).await;
                    assert_eq!(find(&canard, &mut frames, shown), sending);
                    assert_eq!(times(&canard, shown), 1);
                    receive(&mut canard, event).await;
                }
                assert_eq!(find(&canard, &mut frames, shown), sending);
                assert_eq!(times(&canard, shown), once);
                assert!(!panes_of(&canard).chat.is_sending());
            }
        }
    }
}

#[tokio::test]
async fn the_same_text_twice_is_two_messages_in_any_order_of_arrival() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let first = send(&mut canard, "Once more").await;
    let second = send(&mut canard, "Once more").await;
    // The event for the second message arrives first, and is matched to the
    // first one.
    let late = testing::finish(second).await;
    let event = newest(&canard).await;
    receive(&mut canard, event).await;
    finish_all(&mut canard, late).await;
    let early = testing::finish(first).await;
    let event = newest(&canard).await;
    receive(&mut canard, event).await;
    finish_all(&mut canard, early).await;
    assert_eq!(times(&canard, "Once more"), 2);
    assert!(!shows(&canard, "Retry"));
}

#[tokio::test]
async fn a_message_that_takes_long_says_so() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    canard.now = panes::chat::time::now();
    let sent = send(&mut canard, "Slow today").await;
    assert_eq!(times(&canard, "Sending"), 0);
    canard.now = panes::chat::time::now() + 10;
    assert_eq!(times(&canard, "Sending"), 1);
    finish_all(&mut canard, testing::finish(sent).await).await;
    assert_eq!(times(&canard, "Sending"), 0);
    assert_eq!(times(&canard, "Slow today"), 1);
}

#[tokio::test]
async fn a_message_that_failed_says_why_and_arrives_when_sent_again() {
    let (server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    server.set("sends", "once").unwrap();
    let sent = send(&mut canard, "Second time lucky").await;
    finish_all(&mut canard, testing::finish(sent).await).await;
    for words in ["Retry", "Edit", "Discard", "Couldn't send."] {
        assert_eq!(times(&canard, words), 1, "{words}");
    }
    let again = canard.update(panes(panes::route(Pane::Main)(chat::Message::Retry(0))));
    assert!(!shows(&canard, "Retry"));
    finish_all(&mut canard, testing::finish(again).await).await;
    let event = newest(&canard).await;
    receive(&mut canard, event).await;
    assert_eq!(times(&canard, "Second time lucky"), 1);
}

/// Saves pictures of a sent message, a failed one and one that is being sent:
/// `PREVIEW=/some/folder cargo test sending::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    canard.now = panes::chat::time::now();
    let words = "The brackets are **booked** through Monday, and `#general` hears of it. \
        Ask @**Ines Corvalho** or [the harbor](https://harbor.example).\n\n\
        ```rust\nlet brackets = 12;\n```";
    let arrived = send(&mut canard, words).await;
    finish_all(&mut canard, testing::finish(arrived).await).await;
    let event = newest(&canard).await;
    receive(&mut canard, event).await;
    server.set("sends", "once").unwrap();
    let failed = send(&mut canard, words).await;
    finish_all(&mut canard, testing::finish(failed).await).await;
    let _sending = send(&mut canard, words).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &canard.theme(), 2.0);
    let (width, height) = (picture.width, picture.height);
    let format = image::ColorType::Rgba8;
    let path = folder.join("sending.png");
    image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
}
