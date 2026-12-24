//! Tests of the profile card that opens over the window.

use canard_client::event_queue::{Event, Signal};
use canard_model::group::Group;
use canard_model::people::People;
use canard_model::user::User;
use ui::component::anchor::Reach;
use ui::component::window::Room;
use ui::runtime::keyboard::Modifiers;
use ui::runtime::keyboard::key::Named;

use super::harbor::{harbor, hear, look, settle, signed_in, visit};
use super::*;
use crate::app::chat::{Pane, Place};
use crate::app::profile;

const GENERAL: i64 = 2;
/// A user with many profile fields.
const INES: i64 = 9;

fn open(id: i64) -> Message {
    let reach = Reach::WORD;
    app(app::Message::Profile(profile::Message::Open { id, reach }))
}

fn card(message: profile::Message) -> Message {
    app(app::Message::Profile(message))
}

fn app_of(canard: &Canard) -> &app::App {
    canard.orgs[0].app.as_ref().unwrap()
}

fn toggle_members() -> Message {
    let toggle = app::header::Message::ToggleMembers(Room::Beside);
    app(app::Message::Header(toggle))
}

/// The id of the user whose profile card is open.
fn told(canard: &Canard) -> Option<i64> {
    app_of(canard).card.as_ref().map(profile::Card::id)
}

fn name_of(canard: &Canard, id: i64) -> String {
    canard.orgs[0].name_of(id).unwrap().to_owned()
}

/// Whether a text in the window contains these words.
fn has(canard: &Canard, words: &str) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::settle(&mut ui);
    testing::words(&mut ui).iter().any(|it| it.contains(words))
}

/// Whether the card has a field for a message.
async fn has_field(canard: &Canard) -> bool {
    let mut frames = testing::Frames::new(WINDOW);
    let focus = ui::component::profile::focus::<Message>();
    frames.run(|| canard.view(), focus).await;
    frames.is_focused(canard.view(), ui::component::profile::FIELD)
}

/// Click the last text with these words, and handle everything that follows.
async fn press(canard: &mut Canard, words: &str) {
    let mut frames = testing::Frames::new(WINDOW);
    frames.find(canard.view(), words);
    let at = frames.find(canard.view(), words).unwrap().center();
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::settle(&mut ui);
        testing::click(&mut ui, at.x, at.y);
        ui.into_messages().collect()
    };
    for message in messages {
        settle(canard, message).await;
    }
}

#[tokio::test]
async fn a_name_in_the_chat_and_a_row_of_the_members_open_the_card() {
    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    look(&mut canard, WINDOW).await;
    // The members list is drawn after the messages, so the last text with the
    // name is in it.
    let member = name_of(&canard, INES);
    press(&mut canard, &member).await;
    assert_eq!(told(&canard), Some(INES));
    settle(&mut canard, card(profile::Message::Close)).await;
    assert_eq!(told(&canard), None);
    settle(&mut canard, toggle_members()).await;
    let author = canard.orgs[0].users.iter().map(|user| user.id);
    let author: Vec<i64> = author.collect();
    let said = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::settle(&mut ui);
        testing::words(&mut ui)
    };
    let mut author = author.into_iter();
    let author = author.find(|id| said.contains(&name_of(&canard, *id)) && *id != 8);
    let name = name_of(&canard, author.unwrap());
    press(&mut canard, &name).await;
    assert_eq!(told(&canard), author);
}

#[tokio::test]
async fn a_card_tells_what_the_organization_knows() {
    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    settle(&mut canard, open(INES)).await;
    for words in [
        "Out with the gauges",
        "Administrator",
        "local time",
        "About",
    ] {
        assert!(has(&canard, words), "{words}");
    }
    // A long text is truncated.
    assert!(!has(&canard, "and tea"));
    assert!(has_field(&canard).await);
    let change = serde_json::json!({"status_text": "Home again", "emoji_name": ""});
    let change = canard_model::status::Change::from_value(&change);
    let user_id = INES;
    hear(
        &mut canard,
        Signal::Dispatch(Event::Status { user_id, change }),
    )
    .await;
    assert!(has(&canard, "Home again") && !has(&canard, "Out with the gauges"));
}

#[test]
fn a_mention_of_a_person_opens_their_card() {
    let mut canard = canard(vec![fixture::org()]);
    let link = "https://harbor.example/#user/2";
    let _ = canard.update(chat(chat::Message::LinkClicked(link.into())));
    assert_eq!(told(&canard), Some(2));
}

#[tokio::test]
async fn nobody_writes_to_themselves_on_their_card() {
    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    let me = canard.orgs[0].me();
    settle(&mut canard, open(me)).await;
    assert_eq!(told(&canard), Some(me));
    assert!(!has_field(&canard).await);
}

#[tokio::test]
async fn words_on_the_card_are_sent_and_their_conversation_opens() {
    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    settle(&mut canard, open(INES)).await;
    // An empty message isn't sent.
    settle(&mut canard, card(profile::Message::Send)).await;
    assert_eq!(told(&canard), Some(INES));
    let words = "Is the van free?";
    settle(&mut canard, card(profile::Message::Write(words.into()))).await;
    settle(&mut canard, card(profile::Message::Send)).await;
    assert_eq!(told(&canard), None);
    let place = app_of(&canard).conversation_in(Pane::Main);
    let me = canard.orgs[0].me();
    assert_eq!(place, Some(Place::Direct(People::new([me, INES]))));
    assert!(has(&canard, words));
    assert!(!has(&canard, "Couldn't send."));
}

#[tokio::test]
async fn a_card_closes_with_escape_and_with_its_place() {
    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    settle(&mut canard, open(INES)).await;
    let mut frames = testing::Frames::new(WINDOW);
    let key = testing::press_named(Modifiers::empty(), Named::Escape);
    frames.find(canard.view(), "");
    let messages = frames.send(canard.view(), [key]);
    // Only the card handles the key.
    let [message] = &messages[..] else {
        panic!("{messages:?}");
    };
    settle(&mut canard, message.clone()).await;
    assert_eq!(told(&canard), None);
    settle(&mut canard, open(INES)).await;
    visit(&mut canard, 3).await;
    assert_eq!(told(&canard), None);
}

#[test]
fn groups_and_other_organizations_are_told_only_where_they_are_known() {
    let person = |id, email: Option<&str>| User {
        delivery_email: email.map(Into::into),
        ..fixture::user(id, "Kit Sorrel")
    };
    let mut org = fixture::org();
    org.users.push(person(70, Some("kit@mail.example")));
    let crew = |id, name: &str, is_system| Group {
        id,
        name: name.into(),
        people: [70].into(),
        is_system,
        is_deactivated: false,
    };
    org.groups = vec![crew(1, "night watch", false), crew(2, "role:members", true)];
    let account = session::Account {
        server_url: "https://other.example".into(),
        ..fixture::account()
    };
    let mut other = org::Org::new(org::Id(1), account);
    other.info.name = "Lighthouse".into();
    let mut canard = canard(vec![org, other]);
    let _ = canard.update(open(70));
    assert!(has(&canard, "night watch") && !has(&canard, "role:members"));
    for (email, is_told) in [
        (None, false),
        (Some("someone@mail.example"), false),
        (Some("Kit@mail.example"), true),
    ] {
        canard.orgs[1].users = vec![person(4, email)];
        assert_eq!(has(&canard, "Mutual Organizations"), is_told, "{email:?}");
    }
    assert!(has(&canard, "Lighthouse"));
}

/// Saves pictures of the card next to a name in the chat and next to a row in
/// the members list: `PREVIEW=/some/folder cargo test profiles::previews --
/// --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, client) = fixture::server().await;
    // The app before the click, and after it.
    let mut before = signed_in(&client).await;
    let mut after = signed_in(&client).await;
    for canard in [&mut before, &mut after] {
        canard.orgs[0].emoji = fixture::emoji();
        visit(canard, GENERAL).await;
        look(canard, WINDOW).await;
    }
    let name = name_of(&after, INES);
    for file in ["profile.png", "profile-chat.png"] {
        let point = testing::Frames::new(WINDOW).find(before.view(), &name);
        let point = point.unwrap();
        let point = (point.x + 20.0, point.y + point.height / 2.0);
        let pressed: Vec<_> = {
            let mut ui = testing::view(before.view(), WINDOW);
            testing::settle(&mut ui);
            testing::click(&mut ui, point.0, point.1);
            ui.into_messages().collect()
        };
        for message in pressed {
            settle(&mut after, message).await;
        }
        let theme = after.theme();
        let picture = {
            let views = (before.view(), after.view());
            testing::picture_opened(views.0, views.1, WINDOW, point, &theme, 2.0)
        };
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        let path = folder.join(file);
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        // In the second picture, the members list is hidden.
        settle(&mut after, card(profile::Message::Close)).await;
        for canard in [&mut before, &mut after] {
            settle(canard, toggle_members()).await;
            look(canard, WINDOW).await;
        }
    }
    drop(server);
}
