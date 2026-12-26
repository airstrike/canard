//! Tests of forums with the gallery layout and of links to other messages,
//! against a fake server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::{Event, Signal};

use super::harness::{draw, finish, receive, session, visit};
use super::*;
use crate::panes::context::{self, Target};
use crate::panes::sidebar::layouts::Layout;

const PROJECTS: i64 = 20;
const HELP: i64 = 6;
const READING: i64 = 9;
const PAPER: &str = "Next paper";

/// Open the thread about a paper in the main pane.
async fn read_on(canard: &mut Canard) {
    let thread = sidebar::Message::SelectTopic {
        stream_id: READING,
        topic: PAPER.into(),
    };
    finish(canard, panes(panes::Message::Sidebar(thread))).await;
}

fn layout(canard: &Canard, stream_id: i64) -> Layout {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    panes.sidebar.layouts.of(stream_id)
}

/// The layout of a forum after a restart of the app.
fn kept_layout(canard: &Canard, stream_id: i64) -> Layout {
    let org = org::Org::new(org::Id(0), canard.orgs[0].account.clone());
    org.panes.unwrap().sidebar.layouts.of(stream_id)
}

#[tokio::test]
async fn a_forum_of_pictures_is_a_gallery_and_one_of_questions_a_list() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, HELP).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(layout(&canard, HELP), Layout::List);
    visit(&mut canard, PROJECTS).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(layout(&canard, PROJECTS), Layout::Gallery);
    assert_eq!(kept_layout(&canard, PROJECTS), Layout::Gallery);
    // One of the posts has six images.
    assert!(shows(&canard, "+2"));
    assert!(shows(&canard, "GIF"));
}

#[tokio::test]
async fn the_layout_that_was_chosen_stays() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, PROJECTS).await;
    draw(&mut canard, WINDOW).await;
    let open = context::Message::Open(Target::Channel(PROJECTS));
    let _ = canard.update(panes(panes::Message::Context(open)));
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        for item in ["View As", "List"] {
            testing::click_last(&mut ui, item);
            testing::wait(&mut ui);
        }
        ui.into_messages().collect()
    };
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert_eq!(layout(&canard, PROJECTS), Layout::List);
    visit(&mut canard, HELP).await;
    visit(&mut canard, PROJECTS).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(layout(&canard, PROJECTS), Layout::List);
    assert_eq!(kept_layout(&canard, PROJECTS), Layout::List);
}

#[tokio::test]
async fn a_preview_that_arrives_later_is_shown() {
    const LINK: &str = "Later: https://example.com/x";
    const TITLE: &str = "A page about x";

    let (_server, mut canard) = session().await;
    read_on(&mut canard).await;
    draw(&mut canard, WINDOW).await;
    let about = "A century of tide tables, retyped by volunteers.";
    assert!(shows(&canard, about));

    // The server processes a new link later, and reports the result in an
    // event.
    let client = canard.orgs[0].client.clone();
    let sent = api::message::send(&client, READING, PAPER, LINK).await;
    let id = sent.unwrap();
    let mut message = fixture::message(id, 8, PAPER, canard.now, LINK);
    message.stream_id = Some(READING);
    receive(&mut canard, Signal::Dispatch(Event::Message(message))).await;
    assert!(!shows(&canard, TITLE));
    let html = format!(
        r#"<div class="message_embed"><div class="data-container"><div class="message_embed_title"><a href="https://example.com/x">{TITLE}</a></div></div></div>"#
    );
    let event = Event::UpdateMessage {
        message_id: id,
        content: None,
        rendered_content: Some(html),
        topic: None,
        message_ids: Vec::new(),
        new_stream_id: None,
        stream_id: Some(READING),
        old_topic: None,
        is_whole_topic: false,
    };
    receive(&mut canard, Signal::Dispatch(event)).await;
    assert!(shows(&canard, TITLE));
}

/// Saves pictures of a gallery and of link previews.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = session().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme));
    let choose = appearance::Message::Choose(choice);
    canard.appearance.update(choose);
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        for scale in [1_u8, 2] {
            let (view, theme) = (canard.view(), canard.theme());
            let picture = testing::picture(view, size, None, &theme, f32::from(scale));
            let path = folder.join(format!("{name}@{scale}x.png"));
            let (width, height) = (picture.width, picture.height);
            let format = image::ColorType::Rgba8;
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        }
    };
    let wide = (1720.0, 1150.0);
    visit(&mut canard, PROJECTS).await;
    draw(&mut canard, wide).await;
    save("gallery-wide", &canard, wide);
    save("gallery", &canard, WINDOW);
    save("gallery-narrow", &canard, (760.0, 900.0));
    read_on(&mut canard).await;
    draw(&mut canard, WINDOW).await;
    save("links", &canard, WINDOW);
    visit(&mut canard, HELP).await;
    draw(&mut canard, WINDOW).await;
    save("list", &canard, WINDOW);
}
