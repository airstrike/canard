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
    let open = sidebar::Message::SelectTopic {
        stream_id: OPEN,
        topic: "night shift".into(),
    };
    let _ = canard.update(panes(panes::Message::Sidebar(open)));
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

/// Another client changes "night shift" to "Night Shift" for these messages.
fn respell(canard: &mut Canard, message_ids: Vec<i64>, is_whole_topic: bool) {
    let event = Event::UpdateMessage {
        message_id: message_ids[0],
        content: None,
        rendered_content: None,
        topic: Some("Night Shift".into()),
        message_ids,
        new_stream_id: None,
        stream_id: Some(OPEN),
        old_topic: Some("night shift".into()),
        is_whole_topic,
    };
    receive(canard, event);
}

#[test]
fn a_topic_whose_capitals_change_stays_open_under_its_new_name() {
    let mut canard = at_the_night_shift();
    respell(&mut canard, vec![10, 11], true);
    assert!(shows(&canard, "Night Shift"));
    assert!(!shows(&canard, "night shift"));
    assert!(shows(&canard, "Who can take the night shift on Friday?"));
    assert!(shows(&canard, "I can, if someone else takes Sunday."));
}

#[test]
fn a_topic_keeps_its_name_and_messages_when_the_capitals_of_one_message_change() {
    let mut canard = at_the_night_shift();
    respell(&mut canard, vec![11], false);
    assert!(shows(&canard, "night shift"));
    assert!(!shows(&canard, "Night Shift"));
    assert!(shows(&canard, "Who can take the night shift on Friday?"));
    assert!(shows(&canard, "I can, if someone else takes Sunday."));
}
