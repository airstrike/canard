//! Tests of link previews, against a fake server and a website that it also
//! serves.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::{Event, Signal};
use ui::runtime::event;
use ui::testing::Picture;

use super::harbor::{harbor, hear, look, neighbours, settle, visit};
use super::*;

/// A public channel, and a topic in it without messages.
const READING: i64 = 9;
const TOPIC: &str = "Links";
const SITE: &str = "The Harbour Almanac";
const TITLE: &str = "Tide tables, retyped";
const ASKS: &str = "Are you sure?";

/// An app with the topic open, which has no messages yet.
async fn start() -> (fake::Server, Canard) {
    let (server, mut canard) = harbor().await;
    visit(&mut canard, READING).await;
    let thread = stream::Message::SelectTopic {
        stream_id: READING,
        topic: TOPIC.into(),
    };
    settle(&mut canard, app(app::Message::Stream(thread))).await;
    (server, canard)
}

/// Send a message to the topic, and let the app handle the event for it.
async fn say(canard: &mut Canard, words: &str) -> i64 {
    let client = canard.orgs[0].client.clone();
    let id = api::message::send(&client, READING, TOPIC, words).await;
    let id = id.unwrap();
    let own = canard.orgs[0].self_user.as_ref().unwrap().id;
    let mut message = fixture::message(id, own, TOPIC, canard.now, words);
    message.stream_id = Some(READING);
    hear(canard, Signal::Dispatch(Event::Message(message))).await;
    look(canard, WINDOW).await;
    id
}

/// Load the current content of a message from the server, handle it as an
/// update, and return it.
async fn reread(canard: &mut Canard, id: i64) -> String {
    let client = canard.orgs[0].client.clone();
    let found = api::message::by_ids(&client, &[id]).await.unwrap();
    let content = found[0].content.clone();
    let event = Event::UpdateMessage {
        message_id: id,
        content: Some(content.clone()),
        rendered_content: None,
        topic: None,
        message_ids: Vec::new(),
        new_stream_id: None,
        stream_id: Some(READING),
        old_topic: None,
        is_whole_topic: false,
    };
    hear(canard, Signal::Dispatch(event)).await;
    content
}

/// The position of the button next to the first preview.
fn beside(canard: &Canard) -> (f32, f32) {
    let mut frames = testing::Frames::new(WINDOW);
    let name = frames.find(canard.view(), SITE).unwrap();
    (name.x + 430.0, name.y + 4.0)
}

/// Click the button that removes the previews.
async fn remove(canard: &mut Canard, modifiers: keyboard::Modifiers) {
    let (x, y) = beside(canard);
    let messages: Vec<_> = {
        let mut window = testing::view(canard.view(), WINDOW);
        let held = keyboard::Event::ModifiersChanged(modifiers);
        window.simulate([event::Event::Keyboard(held)]);
        testing::hover(&mut window, x, y);
        testing::redraw(&mut window);
        testing::click(&mut window, x, y);
        window.into_messages().collect()
    };
    for message in messages {
        settle(canard, message).await;
    }
}

/// Click a button of the dialog.
async fn press(canard: &mut Canard, label: &str) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::settle(&mut ui);
        ui.click(label).unwrap();
        ui.into_messages().collect()
    };
    for message in messages {
        settle(canard, message).await;
    }
}

/// Press Escape while the button that removes the previews is hovered.
async fn escape(canard: &mut Canard) {
    let (x, y) = beside(canard);
    let messages: Vec<_> = {
        let mut window = testing::view(canard.view(), WINDOW);
        testing::hover(&mut window, x, y);
        testing::settle(&mut window);
        let status = window.tap_key(keyboard::key::Named::Escape);
        // If no widget handles the key, it is a shortcut of the window.
        let left = Message::Shortcut(shortcut::Action::Read);
        let left = (status == event::Status::Ignored).then_some(left);
        window.into_messages().chain(left).collect()
    };
    for message in messages {
        settle(canard, message).await;
    }
}

/// Whether the draft in the open topic is a reply.
fn is_answering(canard: &Canard) -> bool {
    let app = canard.orgs[0].app.as_ref().unwrap();
    let place = app.conversation_in(app.chat.pane()).unwrap();
    app.chat.composer.draft(&place).reply.is_some()
}

/// The number of requests to the website since the last call.
fn visits(server: &fake::Server) -> usize {
    let requests = server.requests().into_iter();
    requests.filter(|it| it.contains("/pages/")).count()
}

#[tokio::test]
async fn a_link_shows_what_its_page_says_unless_it_is_in_angle_brackets() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    server.requests();
    for words in [
        format!("<{page}>"),
        format!("[tides](<{page}>)"),
        format!("(<{page}>)"),
        format!("`{page}`"),
    ] {
        say(&mut canard, &words).await;
    }
    assert_eq!(visits(&server), 0);
    assert!(!shows(&canard, TITLE));
    say(&mut canard, &format!("[tides]({page})")).await;
    assert!(shows(&canard, TITLE) && shows(&canard, SITE));
    // The page and its image are only requested once, although two messages
    // link to the page.
    say(&mut canard, &format!("{page}")).await;
    assert_eq!(visits(&server), 2);
}

#[tokio::test]
async fn nobody_visits_a_site_once_previews_are_off() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let previews = |are_shown| {
        app(app::Message::Settings(settings::Message::Appearance(
            appearance::Message::Previews(are_shown),
        )))
    };
    settle(&mut canard, previews(false)).await;
    server.requests();
    say(&mut canard, page.as_str()).await;
    assert_eq!(visits(&server), 0);
    assert!(!shows(&canard, TITLE));
    settle(&mut canard, previews(true)).await;
    look(&mut canard, WINDOW).await;
    assert!(shows(&canard, TITLE));
}

/// Open the settings at the section with the previews, and handle everything
/// that follows.
async fn open_settings(canard: &mut Canard) {
    for message in [
        settings::Message::Open,
        settings::Message::Select(settings::Section::Previews),
    ] {
        settle(canard, app(app::Message::Settings(message))).await;
    }
    look(canard, WINDOW).await;
}

fn says(canard: &Canard, words: &str) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::settle(&mut ui);
    testing::words(&mut ui).iter().any(|it| it.contains(words))
}

#[tokio::test]
async fn the_cache_is_cleared_in_the_settings_and_what_is_in_sight_stays() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    say(&mut canard, page.as_str()).await;
    open_settings(&mut canard).await;
    assert!(says(&canard, " KB."));
    server.requests();
    press(&mut canard, "Clear Cache").await;
    assert!(says(&canard, "Cleared") && says(&canard, "no space"));
    assert_eq!(crate::embeds::Cache::restarted().size(canard.now).await, 0);
    let close = app(app::Message::Settings(settings::Message::Close));
    settle(&mut canard, close).await;
    assert!(shows(&canard, TITLE));
    assert_eq!(visits(&server), 0);
    // The previews in memory are gone too, so they are loaded again when the
    // topic is opened again.
    for topic in ["Elsewhere", TOPIC] {
        let thread = stream::Message::SelectTopic {
            stream_id: READING,
            topic: topic.into(),
        };
        settle(&mut canard, app(app::Message::Stream(thread))).await;
        look(&mut canard, WINDOW).await;
    }
    assert!(shows(&canard, TITLE));
    assert_eq!(visits(&server), 2);
    // The button is enabled again when the settings are opened again.
    open_settings(&mut canard).await;
    assert!(says(&canard, "Clear Cache") && says(&canard, " KB."));
}

#[tokio::test]
async fn previews_go_with_the_last_account() {
    let (servers, mut canard) = neighbours().await;
    let page = fixture::elsewhere(&servers[0]).join("almanac").unwrap();
    let cache = crate::embeds::Cache::shared();
    cache.page(&page, canard.now).await;
    for (id, is_kept) in [(0, true), (1, false)] {
        let leave = app::Message::Settings(settings::Message::SignOut);
        let leave = Message::Org {
            id: org::Id(id),
            msg: org::Message::App(leave),
        };
        settle(&mut canard, leave).await;
        assert_eq!(cache.size(canard.now).await > 0, is_kept);
    }
}

#[tokio::test]
async fn what_is_kept_is_not_shown_while_previews_are_off() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    crate::embeds::Cache::shared().page(&page, canard.now).await;
    canard.appearance.hides_previews = true;
    say(&mut canard, page.as_str()).await;
    assert!(!shows(&canard, TITLE));
    canard.appearance.hides_previews = false;
    look(&mut canard, WINDOW).await;
    assert!(shows(&canard, TITLE));
}

#[tokio::test]
async fn previews_are_removed_for_everyone_after_a_question() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let words = format!("Look: {page}, and `{page}`.");
    let id = say(&mut canard, &words).await;
    remove(&mut canard, keyboard::Modifiers::empty()).await;
    assert!(shows(&canard, ASKS));
    press(&mut canard, "Cancel").await;
    assert!(!shows(&canard, ASKS));
    assert_eq!(reread(&mut canard, id).await, words);

    remove(&mut canard, keyboard::Modifiers::empty()).await;
    press(&mut canard, "Remove All Embeds").await;
    assert!(!shows(&canard, ASKS));
    let left = format!("Look: <{page}>, and `{page}`.");
    assert_eq!(reread(&mut canard, id).await, left);
    assert!(!shows(&canard, TITLE));
}

#[tokio::test]
async fn escape_closes_the_question_and_then_cancels_the_answer() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let id = say(&mut canard, page.as_str()).await;
    let answer = chat::Message::StartReply(chat::composer::Reply {
        message_id: id,
        sender: "Wren".into(),
        content: page.to_string(),
        ..Default::default()
    });
    settle(&mut canard, chat(answer)).await;
    remove(&mut canard, keyboard::Modifiers::empty()).await;
    assert!(shows(&canard, ASKS));
    escape(&mut canard).await;
    assert!(!shows(&canard, ASKS));
    assert!(is_answering(&canard));
    // The hovered button doesn't handle Escape, so the window does.
    escape(&mut canard).await;
    assert!(!is_answering(&canard));
    assert_eq!(reread(&mut canard, id).await, page.as_str());
    assert!(shows(&canard, TITLE));
}

#[tokio::test]
async fn shift_removes_previews_at_once() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let id = say(&mut canard, page.as_str()).await;
    remove(&mut canard, keyboard::Modifiers::SHIFT).await;
    assert!(!shows(&canard, ASKS));
    assert_eq!(reread(&mut canard, id).await, format!("<{page}>"));
    assert!(!shows(&canard, TITLE));
}

#[tokio::test]
async fn previews_stay_when_the_server_does_not_let_go_of_them() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let id = say(&mut canard, page.as_str()).await;
    server.set("changes", "fail").unwrap();
    remove(&mut canard, keyboard::Modifiers::SHIFT).await;
    // The dialog shows the error, so the user can try again.
    assert!(shows(&canard, ASKS));
    assert_eq!(reread(&mut canard, id).await, page.as_str());
    assert!(shows(&canard, TITLE));
}

#[tokio::test]
async fn only_those_who_may_edit_a_message_can_remove_its_previews() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    say(&mut canard, page.as_str()).await;
    canard.orgs[0].self_user.as_mut().unwrap().id += 1;
    remove(&mut canard, keyboard::Modifiers::empty()).await;
    assert!(!shows(&canard, ASKS));
}

#[tokio::test]
async fn what_is_read_stays_in_place_while_a_preview_above_it_grows() {
    const WORDS: &str = "line 12";

    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    let own = canard.orgs[0].self_user.as_ref().unwrap().id;
    let chat = &mut canard.orgs[0].app.as_mut().unwrap().chat;
    for id in 0..40 {
        let words = match id {
            2 => page.to_string(),
            _ => format!("line {id}"),
        };
        let mut message = fixture::message(90_000 + id, own, TOPIC, canard.now, &words);
        message.stream_id = Some(READING);
        chat.insert_message(message);
    }
    let mut frames = testing::Frames::new((1300.0, 700.0));
    // Scroll up from the end until the link is just out of view.
    frames.show(canard.view(), 0.0, WORDS);
    frames.show(canard.view(), 12.0, WORDS);
    let mut place = |canard: &Canard| frames.show(canard.view(), 0.0, WORDS);
    let before = place(&canard).unwrap().round();
    let near = gallery::Message::Near(vec![page]);
    settle(&mut canard, app(app::Message::Gallery(near))).await;
    assert_eq!(place(&canard).unwrap().round(), before);
    let mut tall = testing::Frames::new((1300.0, 3000.0));
    assert!(tall.find(canard.view(), TITLE).is_some());
}

#[tokio::test]
async fn a_page_without_a_preview_leaves_no_gap() {
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("bare").unwrap();
    let mut heights = Vec::new();
    for words in [format!("<{page}>"), page.to_string()] {
        say(&mut canard, "above").await;
        say(&mut canard, &words).await;
        say(&mut canard, "below").await;
        let mut frames = testing::Frames::new(WINDOW);
        let mut at = |words| frames.find(canard.view(), words).unwrap().y;
        heights.push(at("below") - at("above"));
    }
    // The positions are rounded to whole pixels.
    assert!((heights[0] - heights[1]).abs() < 1.0, "{heights:?}");
}

/// Saves pictures of the setting for the cache, before and after it is cleared.
#[tokio::test]
#[ignore = "draws pictures"]
async fn settings_pictures() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    say(&mut canard, page.as_str()).await;
    open_settings(&mut canard).await;
    let search = settings::Message::Search("preview".into());
    settle(&mut canard, app(app::Message::Settings(search))).await;
    for name in ["settings.png", "settings-cleared.png"] {
        if name == "settings-cleared.png" {
            press(&mut canard, "Clear Cache").await;
        }
        let (size, theme) = ((1100.0, 420.0), canard.theme());
        let picture = testing::picture(canard.view(), size, None, &theme, 2.0);
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(folder.join(name), &picture.pixels, width, height, format).unwrap();
    }
}

/// Saves a picture of dialogs below each other: to remove previews, and to sign
/// out of organizations with names of different lengths.
#[tokio::test]
#[ignore = "draws pictures"]
async fn dialog_pictures() {
    const SIZE: (f32, f32) = (720.0, 480.0);

    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    say(&mut canard, page.as_str()).await;
    let theme = canard.theme();
    let draw = |canard: &Canard| testing::picture(canard.view(), SIZE, None, &theme, 2.0);
    remove(&mut canard, keyboard::Modifiers::empty()).await;
    let mut pictures = vec![draw(&canard)];
    press(&mut canard, "Cancel").await;
    let app = canard.orgs[0].app.as_mut().unwrap();
    app.settings.ask_sign_out();
    for name in [
        "Linebender",
        "The Harbour and Tidepool Workshop for All of Us",
        "",
    ] {
        canard.orgs[0].info.name = name.into();
        pictures.push(draw(&canard));
    }
    let width = pictures[0].width;
    let height = pictures.iter().map(|it| it.height).sum();
    let pixels: Vec<u8> = pictures.into_iter().flat_map(|it| it.pixels).collect();
    let format = image::ColorType::Rgba8;
    image::save_buffer(folder.join("dialogs.png"), &pixels, width, height, format).unwrap();
}

/// Saves pictures of a preview with the button to remove it, and of the dialog.
#[tokio::test]
#[ignore = "draws pictures"]
async fn pictures() {
    const SIZE: (f32, f32) = (1200.0, 760.0);

    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let save = |name: &str, picture: &Picture| {
        let path = folder.join(name);
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let (server, mut canard) = start().await;
    let page = fixture::elsewhere(&server).join("almanac").unwrap();
    say(
        &mut canard,
        &format!("No preview for [this one](<{page}>) or <{page}>"),
    )
    .await;
    say(&mut canard, &format!("But [this one]({page}) has one")).await;
    look(&mut canard, SIZE).await;
    let mut frames = testing::Frames::new(SIZE);
    let name = frames.find(canard.view(), SITE).unwrap();
    let pointer = (name.x + 430.0, name.y + 4.0);
    let theme = canard.theme();
    let picture = testing::picture(canard.view(), SIZE, Some(pointer), &theme, 2.0);
    save("embeds.png", &picture);
    remove(&mut canard, keyboard::Modifiers::empty()).await;
    let picture = testing::picture(canard.view(), SIZE, None, &theme, 2.0);
    save("dialog.png", &picture);
}
