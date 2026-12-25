//! Tests of topic names that differ only in upper and lower case, which are one
//! topic in Zulip.

use canard_client::event_queue::{Event, Signal};

use super::*;
use crate::fixture::OPEN;

/// Handle an event of the organization.
fn receive(canard: &mut Canard, event: Event) {
    let signal = Signal::Dispatch(event);
    let id = org::Id(0);
    let _ = canard.update(Message::EventQueue { id, signal });
}

/// An app where the thread "night shift" is open.
fn at_the_night_shift() -> Canard {
    let mut canard = canard(vec![fixture::org()]);
    let open = stream::Message::SelectTopic {
        stream_id: OPEN,
        topic: "night shift".into(),
    };
    let _ = canard.update(panes(panes::Message::Stream(open)));
    canard
}

#[test]
fn a_message_shows_in_the_open_topic_whatever_its_capitals() {
    let mut canard = at_the_night_shift();
    let message = fixture::message(60, 2, "Night Shift", fixture::NOW, "ahoy");
    receive(&mut canard, Event::Message(message));
    assert!(shows(&canard, "ahoy"));
}

#[test]
fn a_message_with_other_capitals_adds_no_row_to_the_sidebar() {
    let mut canard = at_the_night_shift();
    // The user wrote it in another client, so its topic has a row.
    let message = fixture::message(60, 1, "Night Shift", fixture::NOW, "ahoy");
    receive(&mut canard, Event::Message(message));
    assert!(shows(&canard, "night shift"));
    assert!(!shows(&canard, "Night Shift"));
}
