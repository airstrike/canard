//! What shows of a new version, and what is left after a restart into it.

use super::harbor::{harbor, settle, visit};
use super::views::write;
use super::*;
use crate::app::chat::{Pane, Place, composer};
use crate::update::installation::Obstacle;
use crate::update::tests::{Fake, installed, prepare};
use crate::update::{Asker, Refusal};
use ui::theme::scheme;

const GENERAL: i64 = 2;
const BUTTON: &str = "download";

fn updatable() -> Canard {
    let mut canard = canard(vec![fixture::org()]);
    canard.update = installed(Fake::Offline);
    canard
}

fn restart_now() -> Message {
    Message::Update(update::Message::Restart)
}

fn has_button(canard: &Canard) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.find(testing::symbol(BUTTON)).is_ok()
}

fn about(canard: &mut Canard) {
    let _ = canard.update(settings(settings::Message::Open));
    press(canard, "About");
}

#[test]
fn a_new_version_shows_a_button_in_the_title_bar() {
    let mut canard = updatable();
    assert!(!has_button(&canard));
    prepare(&mut canard.update);
    // Only macOS has the bar.
    assert_eq!(has_button(&canard), cfg!(target_os = "macos"));
    if has_button(&canard) {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(testing::symbol(BUTTON)).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            messages[..],
            [Message::Update(update::Message::Restart)]
        ));
    }
}

#[test]
fn the_menu_looks_for_updates_on_the_page_about_the_app() {
    let mut canard = updatable();
    let _ = canard.update(Message::Menu(menubar::Message::CheckForUpdates));
    assert!(shows(&canard, "Written by Andy Terra"));
    assert!(shows(&canard, "Checking for updates\u{2026}"));
    assert!(!shows(&canard, "Check for Updates"));
}

#[test]
fn the_page_about_the_app_has_only_buttons_that_work() {
    let mut canard = updatable();
    about(&mut canard);
    press(&mut canard, "Check for Updates");
    let looks = update::Progress::Looking(Asker::Person);
    assert_eq!(
        format!("{:?}", canard.update.progress()),
        format!("{looks:?}")
    );
    prepare(&mut canard.update);
    assert!(shows(&canard, "Restart to Update"));
    for (obstacle, words) in [
        (
            Obstacle::Unmanaged,
            "Get updates from the same place you got Canard.",
        ),
        (
            Obstacle::Misplaced,
            "Move Canard to the Applications folder and open it from there.",
        ),
        (
            Obstacle::Locked,
            "Move Canard to a folder you own or download the latest version manually.",
        ),
    ] {
        canard.update = update::State::of(Err(obstacle));
        assert!(shows(&canard, words));
        assert!(!shows(&canard, "Check for Updates"));
        assert!(!shows(
            &canard,
            "Automatically check for and download updates"
        ));
    }
}

#[test]
fn drafts_that_can_not_be_saved_keep_the_app_open() {
    let mut canard = updatable();
    about(&mut canard);
    prepare(&mut canard.update);
    let _ = canard.update.update(update::Message::Restart);
    canard.update.stay(Refusal::Drafts);
    assert!(shows(
        &canard,
        "Couldn\u{2019}t save your drafts. Restart canceled."
    ));
    assert!(shows(&canard, "Restart to Update"));
}

fn chat_of(canard: &Canard) -> &chat::State {
    &canard.orgs[0].app.as_ref().unwrap().chat
}

fn composed(message: composer::Message) -> Message {
    chat(chat::Message::Composer(message))
}

fn text_in(canard: &Canard, place: &Place) -> String {
    let text = chat_of(canard).composer.text(place).text();
    text.trim_end().to_owned()
}

#[tokio::test]
async fn what_is_written_is_there_after_the_restart() {
    let (_server, mut canard) = harbor().await;
    canard.update = installed(Fake::Offline);
    prepare(&mut canard.update);
    saved(&mut canard.orgs[0]);
    visit(&mut canard, GENERAL).await;
    let place = Place::topic(GENERAL, "");
    settle(&mut canard, app(app::Message::Visit(place.clone()))).await;

    // A draft with a picture, in answer to a message.
    write(&mut canard, Pane::Main, "Ferries\n\nare late").await;
    let pasted = composer::Message::ImagePasted {
        place: place.clone(),
        image: testing::bitmap(),
    };
    settle(&mut canard, composed(pasted)).await;
    let main = canard.orgs[0].app.as_mut().unwrap();
    let reply = composer::Reply {
        message_id: 1,
        sender: "Ada".into(),
        content: "When?".into(),
        ..Default::default()
    };
    let _ = main.chat.composer.answer(place.clone(), reply, Pane::Main);
    // New words for a message elsewhere, and others that nobody changed.
    let elsewhere = Place::topic(4, "Forecast API");
    let changed = Place::topic(4, "Unchanged");
    for place in [&elsewhere, &changed] {
        let old = "Old words".into();
        let _ = main.chat.composer.edit(place.clone(), 7, old, Pane::Main);
    }
    visit(&mut canard, 4).await;
    settle(&mut canard, app(app::Message::Visit(elsewhere.clone()))).await;
    let pane = chat_of(&canard).pane();
    write(&mut canard, pane, " and new ones").await;

    let _ = canard.update(restart_now());
    assert!(matches!(canard.update.progress(), update::Progress::Left));

    let next = restart();
    assert_eq!(text_in(&next, &place), "Ferries\n\nare late");
    let draft = chat_of(&next).composer.draft(&place);
    assert_eq!(draft.reply.as_ref().unwrap().content, "When?");
    let [picture] = &draft.attachments[..] else {
        panic!("one picture");
    };
    assert!(picture.is_ready());
    let ui::content::image::Handle::Bytes(_, png) = &picture.handle else {
        panic!("a picture from a file");
    };
    let shown = image::load_from_memory(png).unwrap();
    assert_eq!(shown.width(), testing::bitmap().size.width);
    assert_eq!(text_in(&next, &elsewhere), "Old words and new ones");
    assert!(!chat_of(&next).composer.is_editing(&changed));

    // It was taken up, and does not come back later.
    assert_eq!(text_in(&restart(), &place), "");
}

#[tokio::test]
async fn a_new_post_and_a_message_that_failed_are_there_after_the_restart() {
    let mut org = fixture::org();
    // Nothing answers there.
    org.client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
    let mut canard = canard(vec![org]);
    canard.update = installed(Fake::Offline);
    prepare(&mut canard.update);
    saved(&mut canard.orgs[0]);

    let main = canard.orgs[0].app.as_mut().unwrap();
    let post = serde_json::json!([{
        "stream_id": fixture::FORUM, "title": "Paint", "content": "Which blue?",
        "is_open": true, "is_thread": false, "uncertain": null,
    }]);
    main.forum.take_up(serde_json::from_value(post).unwrap());
    let place = Place::topic(fixture::OPEN, "Ferries");
    let _ = canard.update(app(app::Message::Visit(place.clone())));
    let pane = chat_of(&canard).pane();
    write(&mut canard, pane, "First").await;
    let submit = chat::Message::Composer(composer::Message::Submit(place.clone()));
    let sent = canard.update(app(app::route(pane)(submit)));
    write(&mut canard, pane, "Second").await;

    // It waits for the message.
    let _ = canard.update(restart_now());
    assert!(canard.update.is_leaving());
    for message in testing::finish(sent).await {
        let _ = canard.update(message);
    }
    assert!(matches!(canard.update.progress(), update::Progress::Left));

    let next = restart();
    assert_eq!(text_in(&next, &place), "First\n\nSecond");
    let forum = &next.orgs[0].app.as_ref().unwrap().forum;
    let post = forum.draft(fixture::FORUM).unwrap();
    assert_eq!(post.title(), "Paint");
    assert_eq!(post.content().text().trim_end(), "Which blue?");
}

/// Draw the button and the rows: `PREVIEW=/some/folder cargo test
/// updates::previews -- --ignored`.
#[test]
#[ignore = "draws pictures"]
fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    for name in ["dark", "light"] {
        let theme = Theme::from(&scheme::find(name).unwrap());
        let save = |file: &str, canard: &Canard, pointer| {
            let size = (1200.0, 860.0);
            let picture = testing::picture(canard.view(), size, pointer, &theme, 2.0);
            let (width, height) = (picture.width, picture.height);
            let path = folder.join(format!("updates-{name}-{file}.png"));
            let format = image::ColorType::Rgba8;
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        };
        let mut canard = updatable();
        prepare(&mut canard.update);
        save("button", &canard, Some((1180.0, 16.0)));
        about(&mut canard);
        save("ready", &canard, None);
        canard.update = update::State::of(Err(Obstacle::Misplaced));
        save("misplaced", &canard, None);
    }
}
