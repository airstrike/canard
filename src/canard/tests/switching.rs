//! Tests of the quick switcher.

use std::path::PathBuf;

use canard_client::api;
use canard_model::people::People;
use ui::component::switcher::Step;
use ui::runtime::keyboard::Modifiers;
use ui::runtime::keyboard::key::Named;

use super::harbor::*;
use super::*;
use crate::switcher::Target;

const TALL: (f32, f32) = (1100.0, 820.0);

fn open() -> Message {
    Message::Shortcut(shortcut::Action::Switch)
}

fn find(words: &str) -> Message {
    Message::Switcher(switcher::Message::Find(words.into()))
}

fn enter() -> Message {
    Message::Switcher(switcher::Message::Enter)
}

fn step(step: Step) -> Message {
    Message::Switcher(switcher::Message::Step(step))
}

/// The texts in the dialog, without the window behind it.
fn listed(canard: &Canard) -> Vec<String> {
    let state = canard.switcher.as_ref().unwrap();
    let mut ui = testing::view(switcher::view(state, &canard.orgs), (600.0, 9000.0));
    testing::words(&mut ui)
}

const GENERAL: i64 = 2;
/// The ids of the signed-in user and of another one in the same organization.
const WREN: i64 = 8;
const INES: i64 = 9;
/// A user in the other organization.
const MAUD: i64 = 51;

fn chosen(canard: &Canard) -> Option<Target> {
    canard.target()
}

fn direct(org: u64, other: i64) -> Target {
    Target {
        org: org::Id(org),
        place: Some(chat::Place::Direct(People::new([WREN, other]))),
    }
}

/// Open the quick switcher, type this text, and go to the first result.
async fn go(canard: &mut Canard, words: &str) {
    settle(canard, open()).await;
    settle(canard, find(words)).await;
    settle(canard, enter()).await;
    assert!(canard.switcher.is_none(), "{words}");
}

fn draft(canard: &Canard, org: usize) -> String {
    let app = canard.orgs[org].app.as_ref().unwrap();
    let place = app.conversation_in(app.chat.pane()).unwrap();
    app.chat.composer.text(&place).text().trim().to_owned()
}

/// Handle all messages that the view publishes for these events.
async fn send(
    canard: &mut Canard,
    frames: &mut testing::Frames,
    events: impl IntoIterator<Item = ui::runtime::event::Event>,
) {
    for message in frames.send(canard.view(), events) {
        settle(canard, message).await;
    }
}

#[tokio::test]
async fn a_name_leads_to_a_place_in_any_organization() {
    let (_servers, mut canard) = neighbours().await;
    visit(&mut canard, GENERAL).await;
    go(&mut canard, "maud").await;
    assert_eq!(chosen(&canard), Some(direct(1, MAUD)));
    assert!(canard.home.is_shown());

    go(&mut canard, "#buoy log").await;
    let target = chosen(&canard).unwrap();
    assert_eq!(target.org, org::Id(0));
    assert!(!canard.home.is_shown() && canard.active_org == 0);
    assert!(shows(
        &canard,
        "Every reading worth a sentence, since spring."
    ));

    go(&mut canard, "*allot").await;
    assert_eq!(canard.active_org, 1);

    go(&mut canard, ">forecast api").await;
    assert_eq!(canard.active_org, 0);
    assert_eq!(place(&canard).unwrap().1.as_deref(), Some("Forecast API"));
}

#[tokio::test]
async fn opening_a_person_sends_nothing() {
    let (_servers, mut canard) = neighbours().await;
    let client = canard.orgs[0].client.clone();
    let narrow = api::message::direct_narrow(&client, &People::new([WREN, INES]));
    let count = async || {
        let range = api::message::Range::newest(&narrow, 50);
        api::message::get(&client, range)
            .await
            .unwrap()
            .messages
            .len()
    };
    let before = count().await;
    go(&mut canard, "@ines").await;
    assert_eq!(chosen(&canard), Some(direct(0, INES)));
    assert_eq!(count().await, before);
}

#[tokio::test]
async fn those_who_wrote_come_before_what_is_only_unread() {
    let (_servers, mut canard) = neighbours().await;
    for name in ["announcements", "rules"] {
        let channels = canard.orgs[0].streams.iter();
        let id = channels.filter(|it| it.name == name).map(|it| it.id).next();
        visit(&mut canard, id.unwrap()).await;
    }
    settle(&mut canard, open()).await;
    let words = listed(&canard);
    let at = |name: &str| words.iter().position(|it| it == name).unwrap();
    assert!(at("Ines Corvalho") < at("Forecast API"), "{words:?}");
    assert!(at("Forecast API") < at("showcase"), "{words:?}");
    // The recent conversations follow, without the one that is open.
    assert!(at("showcase") < at("announcements"), "{words:?}");
    assert!(!words.contains(&"rules".to_owned()));
    settle(&mut canard, open()).await;
    assert!(canard.switcher.is_none());
}

#[tokio::test]
async fn what_is_typed_never_reaches_the_message_below() {
    let (_servers, mut canard) = neighbours().await;
    visit(&mut canard, GENERAL).await;
    let name = chat::Pane::Main.text();
    let none = Modifiers::empty();
    let mut frames = testing::Frames::new(TALL);
    // Give the composer the focus.
    let fields = (0..60).find(|at| {
        frames.focus(canard.view(), *at);
        frames.is_focused(canard.view(), name)
    });
    assert!(fields.is_some());
    send(&mut canard, &mut frames, [testing::press(none, 'h')]).await;
    assert_eq!(draft(&canard, 0), "h");

    settle(&mut canard, open()).await;
    send(&mut canard, &mut frames, []).await;
    assert!(!frames.is_focused(canard.view(), name));
    let typed = [testing::press(none, 'm'), testing::press(none, 'a')];
    for key in typed {
        send(&mut canard, &mut frames, [key]).await;
    }
    assert_eq!(canard.switcher.as_ref().unwrap().query(), "ma");
    assert_eq!(draft(&canard, 0), "h");

    let escape = testing::press_named(none, Named::Escape);
    send(&mut canard, &mut frames, [escape]).await;
    assert!(canard.switcher.is_none());
    send(&mut canard, &mut frames, []).await;
    assert!(frames.is_focused(canard.view(), name));

    // The draft is kept while another conversation is open.
    go(&mut canard, "maud").await;
    go(&mut canard, "#general").await;
    assert_eq!(draft(&canard, 0), "h");
}

#[tokio::test]
async fn it_opens_above_the_settings_and_leaves_them_when_going_away() {
    let (_servers, mut canard) = neighbours().await;
    settle(&mut canard, Message::Menu(menubar::Message::Settings)).await;
    let is_open = |canard: &Canard| {
        let app = canard.orgs[0].app.as_ref().unwrap();
        app.settings.is_open()
    };
    assert!(is_open(&canard));
    settle(&mut canard, open()).await;
    assert!(canard.switcher.is_some() && is_open(&canard));
    settle(&mut canard, find("#general")).await;
    settle(&mut canard, enter()).await;
    assert!(!is_open(&canard));
}

#[tokio::test]
async fn it_does_not_open_on_the_login_screen() {
    let (_servers, mut canard) = neighbours().await;
    canard.screen = Screen::Auth(auth::Auth::new());
    settle(&mut canard, open()).await;
    assert!(canard.switcher.is_none());
}

#[tokio::test]
async fn namesakes_are_told_apart() {
    let (_servers, mut canard) = neighbours().await;
    let ines = canard.orgs[0].person(INES).unwrap().clone();
    canard.orgs[0].users.push(canard_model::user::User {
        id: 1_000_000,
        email: "ines@elsewhere.example".into(),
        delivery_email: None,
        ..ines
    });
    settle(&mut canard, open()).await;
    settle(&mut canard, find("@ines corvalho")).await;
    let words = listed(&canard);
    let same = words.iter().filter(|it| *it == "Ines Corvalho");
    assert_eq!(same.count(), 2, "{words:?}");
    assert!(words.iter().any(|it| it.contains("ines@elsewhere.example")));
}

#[tokio::test]
async fn the_choice_goes_round_and_survives_what_arrives_later() {
    let (_servers, mut canard) = neighbours().await;
    settle(&mut canard, open()).await;
    settle(&mut canard, find("*")).await;
    settle(&mut canard, step(Step::Up)).await;
    // A new user causes the entries to be created again.
    let maud = canard.orgs[1].person(MAUD).unwrap().clone();
    canard.orgs[1].users.push(canard_model::user::User {
        id: 1_000_001,
        ..maud
    });
    settle(&mut canard, Message::Focused(true)).await;
    settle(&mut canard, enter()).await;
    assert_eq!(canard.active_org, 0);
}

/// Saves pictures of the dialog: `PREVIEW=/some/folder THEME=dark cargo test
/// switching::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_servers, mut canard) = neighbours().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let save = |name: &str, canard: &Canard, size: (f32, f32), scale: u8| {
        let (view, look) = (canard.view(), canard.theme());
        let picture = testing::picture(view, size, None, &look, f32::from(scale));
        let path = folder.join(format!("{name}-{theme}@{scale}x.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let channels: Vec<i64> = canard.orgs[0].streams.iter().map(|it| it.id).collect();
    for id in channels.into_iter().take(4) {
        visit(&mut canard, id).await;
    }
    look(&mut canard, TALL).await;
    settle(&mut canard, open()).await;
    look(&mut canard, TALL).await;
    save("empty", &canard, TALL, 1);
    save("empty", &canard, TALL, 2);
    save("empty-narrow", &canard, (720.0, 480.0), 1);
    for (name, words) in [
        ("letters", "a"),
        ("word", "ta"),
        ("people", "@"),
        ("topics", ">"),
        ("organizations", "*"),
        ("nothing", "xyzzy"),
    ] {
        settle(&mut canard, find(words)).await;
        look(&mut canard, TALL).await;
        save(name, &canard, TALL, 1);
    }
    settle(&mut canard, Message::Shortcut(shortcut::Action::List)).await;
    look(&mut canard, TALL).await;
    save("shortcuts", &canard, TALL, 1);
    save("shortcuts-narrow", &canard, (720.0, 480.0), 1);
    settle(&mut canard, open()).await;
    settle(&mut canard, find("a")).await;
    for _ in 0..3 {
        settle(&mut canard, step(Step::Down)).await;
    }
    save("letters-narrow", &canard, (720.0, 480.0), 1);
}

#[tokio::test]
async fn the_shortcuts_are_listed_in_place_of_the_other_dialog() {
    let (_server, mut canard) = harbor().await;
    let list = || Message::Shortcut(shortcut::Action::List);
    settle(&mut canard, open()).await;
    settle(&mut canard, list()).await;
    assert!(canard.switcher.is_none() && shows(&canard, "Keyboard Shortcuts"));
    settle(&mut canard, open()).await;
    assert!(canard.switcher.is_some() && !shows(&canard, "Keyboard Shortcuts"));
    let chosen = Message::Menu(menubar::Message::Shortcuts);
    settle(&mut canard, chosen.clone()).await;
    assert!(shows(&canard, "Keyboard Shortcuts"));
    settle(&mut canard, chosen).await;
    assert!(!shows(&canard, "Keyboard Shortcuts"));
}

#[tokio::test]
async fn the_direct_messages_open_it_as_well() {
    let (_server, mut canard) = harbor().await;
    settle(&mut canard, Message::Home(home::Message::Enter)).await;
    press(&mut canard, "Find or start a conversation");
    assert!(canard.switcher.is_some());
    assert!(canard.home.picker().is_none());
}
