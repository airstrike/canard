//! Tests of mentions of users, channels and topics in messages.

use canard_model::people::People;

use super::*;
use crate::panes::chat::Place;

const NAMES: &str = "@**Imke Brandt** the table moved to #**announcements>timetable**, so \
    `#**general**` is free again. @_**Teo Marchetti** has the key to #**boat repair**, \
    not #**secret plans**.";

/// The test organization with an additional message with this text.
fn saying(words: &str) -> Canard {
    let mut org = fixture::org();
    let message = fixture::message(20, 2, "", fixture::NOW - 60, words);
    let panes = org.panes.as_mut().unwrap();
    panes.chat.insert_message(message);
    canard(vec![org])
}

fn visited(org: &org::Org, link: &str) -> Option<(Place, Option<i64>)> {
    match org.destination(link)? {
        panes::Message::Visit(place) => Some((place, None)),
        panes::Message::GoTo { place, id } => Some((place, Some(id))),
        _ => None,
    }
}

#[test]
fn names_in_a_message_are_links_and_unknown_ones_are_text() {
    let canard = saying(NAMES);
    let mut ui = testing::view(canard.view(), WINDOW);
    let words = testing::words(&mut ui).concat();
    for shown in [
        "@Imke Brandt the table moved to #announcements \u{203a} timetable, so",
        "#**general**",
        "Teo Marchetti has the key to #boat repair, not #secret plans.",
    ] {
        assert!(words.contains(shown), "{shown}");
    }
}

#[test]
fn an_address_of_the_server_opens_within_the_app() {
    let org = fixture::org();
    let topic = |name: &str| Place::topic(fixture::OPEN, name);
    for (link, place) in [
        ("/#narrow/channel/3-general", (Place::channel(3), None)),
        (
            "#narrow/channel/1-announcements/topic/timetable",
            (topic("timetable"), None),
        ),
        // The message was moved to the channel's own chat since the link was
        // made.
        (
            "#narrow/channel/1-announcements/topic/old/near/7",
            (topic(""), Some(7)),
        ),
        (
            "#narrow/channel/1-announcements/topic/old/near/70",
            (topic("old"), Some(70)),
        ),
        (
            "https://harbor.example/#narrow/dm/1,2-dm",
            (Place::Direct(People::new([1, 2])), None),
        ),
    ] {
        assert_eq!(visited(&org, link), Some(place), "{link}");
    }
    for link in [
        "https://harbor.example/board",
        "https://other.example/#narrow/channel/3-general",
        "#narrow/channel/99-secret",
        "#narrow/dm/1,99-dm",
        "#user/99",
    ] {
        assert!(org.destination(link).is_none(), "{link}");
    }
}

#[test]
fn a_pressed_link_goes_to_the_topic() {
    let mut canard = saying("see #**announcements>timetable**");
    let link = "https://harbor.example/#narrow/channel/1-announcements/topic/timetable";
    let _ = canard.update(chat(chat::Message::LinkClicked(link.into())));
    assert_eq!(
        place(&canard),
        Some((fixture::OPEN, Some("timetable".into())))
    );
}

/// Saves pictures of a message with each type of mention: `PREVIEW=/some/folder
/// cargo test mentions::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    const DESIGN: i64 = 3;

    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, mut canard) = harness::session().await;
    let mut org = canard.orgs.remove(0);
    org.emoji = fixture::emoji();
    canard.orgs.push(org);
    canard.appearance = appearance::State::load();
    harness::visit(&mut canard, DESIGN).await;
    let topic = Place::topic(DESIGN, "Chart colours");
    harness::finish(&mut canard, panes(panes::Message::Visit(topic))).await;
    harness::draw(&mut canard, WINDOW).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &canard.theme(), 2.0);
    let (width, height) = (picture.width, picture.height);
    let format = image::ColorType::Rgba8;
    let path = folder.join("links.png");
    image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    drop(server);
}
