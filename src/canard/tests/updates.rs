//! Tests of the update button, and of what is restored after the restart into a
//! new version.

use super::harness::{finish, session, visit};
use super::views::write;
use super::*;
use crate::panes::chat::{Pane, Place, composer};
use crate::update::installation::{Obstacle, Release};
use crate::update::tests::{Fake, abroad, arrive, installed, offer, prepare};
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

/// The message that a click on the update button sends.
fn pressed(canard: &Canard) -> Option<update::Message> {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click(testing::symbol(BUTTON)).unwrap();
    ui.into_messages().find_map(|message| match message {
        Message::Update(message) => Some(message),
        Message::Org {
            msg: org::Message::Panes(panes::Message::Settings(panes::settings::Message::Update(message))),
            ..
        } => Some(message),
        _ => None,
    })
}

#[test]
fn a_new_version_shows_a_button_beside_the_gear() {
    let mut canard = updatable();
    assert!(!has_button(&canard));
    offer(&mut canard.update);
    assert!(matches!(pressed(&canard), Some(update::Message::Get)));
    arrive(&mut canard.update, 35);
    assert!(has_button(&canard));
    assert!(pressed(&canard).is_none());
    canard.update = installed(Fake::Offline);
    prepare(&mut canard.update);
    assert!(matches!(pressed(&canard), Some(update::Message::Restart)));

    // With notices turned off, the button only shows after the user checks for
    // updates.
    let _ = canard.update.update(update::Message::Notify(false));
    assert!(!has_button(&canard));
    let check = update::Message::Check(Asker::Person);
    let _ = canard.update.update(check);
    assert!(has_button(&canard));
}

#[test]
fn a_long_name_and_the_direct_messages_leave_the_button_in_place() {
    let place = |canard: &Canard| {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.find(testing::symbol(BUTTON)).unwrap().bounds()
    };
    let mut canard = updatable();
    offer(&mut canard.update);
    let before = place(&canard);
    let _ = canard.update(Message::Home(home::Message::Enter));
    assert_eq!(place(&canard), before);
    let person = canard.orgs[0].self_user.as_mut().unwrap();
    person.full_name = "Ada Wilhelmina Featherstonehaugh of the Harbor".into();
    assert_eq!(place(&canard), before);
}

#[test]
fn a_new_version_shows_before_anyone_signs_in() {
    let mut canard = updatable();
    canard.screen = Screen::Auth(auth::Auth::new());
    assert!(!has_button(&canard));
    offer(&mut canard.update);
    assert!(matches!(pressed(&canard), Some(update::Message::Get)));
}

#[test]
fn the_page_about_the_app_offers_what_the_button_does() {
    let mut canard = updatable();
    about(&mut canard);
    offer(&mut canard.update);
    assert!(shows(&canard, "Download and Restart"));
    canard.update = abroad();
    offer(&mut canard.update);
    assert!(shows(&canard, "Canard 1.1.0 is available."));
    assert!(shows(&canard, "Download"));
}

#[test]
fn the_menu_checks_for_updates_on_the_page_about_the_app() {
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
    let looks = update::Progress::Checking(Asker::Person);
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
        canard.update = update::State::stuck(obstacle);
        assert!(shows(&canard, words));
        assert!(!shows(&canard, "Check for Updates"));
        assert!(!shows(&canard, "Notify me about new versions"));
    }
}

#[test]
fn drafts_that_can_not_be_saved_keep_the_app_open() {
    let mut canard = updatable();
    about(&mut canard);
    prepare(&mut canard.update);
    let _ = canard.update.update(update::Message::Restart);
    canard.update.cancel(Refusal::Drafts);
    assert!(shows(
        &canard,
        "Couldn\u{2019}t save your drafts. Restart canceled."
    ));
    assert!(shows(&canard, "Restart to Update"));
}

fn chat_of(canard: &Canard) -> &chat::State {
    &canard.orgs[0].panes.as_ref().unwrap().chat
}

fn composed(message: composer::Message) -> Message {
    chat(chat::Message::Composer(message))
}

fn text_in(canard: &Canard, place: &Place) -> String {
    let text = chat_of(canard).composer.text(place).text();
    text.trim_end().to_owned()
}

#[tokio::test]
async fn what_is_written_during_a_download_is_there_after_the_restart() {
    let (_server, mut canard) = session().await;
    canard.update = installed(Fake::Offline);
    arrive(&mut canard.update, 35);
    saved(&mut canard.orgs[0]);
    visit(&mut canard, GENERAL).await;
    let place = Place::topic(GENERAL, "");
    finish(&mut canard, panes(panes::Message::Visit(place.clone()))).await;

    // A draft with an image, as a reply to a message.
    write(&mut canard, Pane::Main, "Ferries\n\nare late").await;
    let pasted = composer::Message::ImagePasted {
        place: place.clone(),
        image: testing::bitmap(),
    };
    finish(&mut canard, composed(pasted)).await;
    let main = canard.orgs[0].panes.as_mut().unwrap();
    let reply = composer::Reply {
        message_id: 1,
        sender: "Ada".into(),
        content: "When?".into(),
        ..Default::default()
    };
    let _ = main.chat.composer.answer(place.clone(), reply, Pane::Main);
    // Two edits of messages in another channel: one with a changed text, and
    // one without.
    let elsewhere = Place::topic(4, "Forecast API");
    let changed = Place::topic(4, "Unchanged");
    for place in [&elsewhere, &changed] {
        let old = "Old words".into();
        let _ = main.chat.composer.edit(place.clone(), 7, old, Pane::Main);
    }
    visit(&mut canard, 4).await;
    finish(&mut canard, panes(panes::Message::Visit(elsewhere.clone()))).await;
    let pane = chat_of(&canard).pane();
    write(&mut canard, pane, " and new ones").await;

    let release = Release::of("1.1.0");
    let _ = canard.update(Message::Update(update::Message::Downloaded(Ok(release))));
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

    // The draft was restored, so it is not restored again at the next start.
    assert_eq!(text_in(&restart(), &place), "");
}

#[tokio::test]
async fn a_new_post_and_a_message_that_failed_are_there_after_the_restart() {
    let mut org = fixture::org();
    // No server is listening at this address.
    org.client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
    let mut canard = canard(vec![org]);
    canard.update = installed(Fake::Offline);
    prepare(&mut canard.update);
    saved(&mut canard.orgs[0]);

    let main = canard.orgs[0].panes.as_mut().unwrap();
    let post = serde_json::json!([{
        "stream_id": fixture::FORUM, "title": "Paint", "content": "Which blue?",
        "is_open": true, "is_thread": false, "uncertain": null,
    }]);
    main.forum.restore(serde_json::from_value(post).unwrap());
    let place = Place::topic(fixture::OPEN, "Ferries");
    let _ = canard.update(panes(panes::Message::Visit(place.clone())));
    let pane = chat_of(&canard).pane();
    write(&mut canard, pane, "First").await;
    let submit = chat::Message::Composer(composer::Message::Submit(place.clone()));
    let sent = canard.update(panes(panes::route(pane)(submit)));
    write(&mut canard, pane, "Second").await;

    // The restart waits until the message is sent or has failed.
    let _ = canard.update(restart_now());
    assert!(canard.update.is_leaving());
    for message in testing::finish(sent).await {
        let _ = canard.update(message);
    }
    assert!(matches!(canard.update.progress(), update::Progress::Left));

    let next = restart();
    assert_eq!(text_in(&next, &place), "First\n\nSecond");
    let forum = &next.orgs[0].panes.as_ref().unwrap().forum;
    let post = forum.draft(fixture::FORUM).unwrap();
    assert_eq!(post.title(), "Paint");
    assert_eq!(post.content().text().trim_end(), "Which blue?");
}

/// Saves pictures of the button and of the rows in the settings:
/// `PREVIEW=/some/folder cargo test updates::previews -- --ignored`.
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
        offer(&mut canard.update);
        save("button", &canard, None);
        save("hint", &canard, Some((280.0, 828.0)));
        about(&mut canard);
        save("available", &canard, None);
        canard.update = abroad();
        offer(&mut canard.update);
        save("website", &canard, None);
        let _ = canard.update(settings(settings::Message::Close));
        for percent in [0, 35, 100] {
            canard.update = installed(Fake::Offline);
            arrive(&mut canard.update, percent);
            save(&format!("ring-{percent}"), &canard, None);
        }
        canard.update = installed(Fake::Offline);
        offer(&mut canard.update);
        canard.screen = Screen::Auth(auth::Auth::new());
        save("signed-out", &canard, None);
    }
}
