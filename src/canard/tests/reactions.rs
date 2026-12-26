//! Tests of reactions and of the dialog with who reacted, against a fake
//! server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::Event;
use canard_client::event_queue::reaction::Op;
use canard_model::emoji::{Emoji, Kind};
use canard_model::reaction::Reaction;
use ui::content::image::Handle;
use ui::runtime::keyboard::Modifiers;
use ui::runtime::keyboard::key::Named;

use super::harness::{draw, finish, session, visit};
use super::*;

const DESIGN: i64 = 3;

/// An image with a horizontal gradient and a border.
fn drawing(width: u32, height: u32) -> Handle {
    let pixels = (0..height).flat_map(|y| {
        (0..width).flat_map(move |x| {
            let is_edge = x < 3 || y < 3 || x + 3 >= width || y + 3 >= height;
            let shade = |part: u32, whole: u32| u8::try_from(part * 255 / whole).unwrap();
            if is_edge {
                [250, 220, 90, 255]
            } else {
                [shade(x, width), shade(y, height), 160, 255]
            }
        })
    });
    Handle::from_rgba(width, height, pixels.collect::<Vec<_>>())
}

fn emoji(name: &str, code: &str, kind: Kind) -> Emoji {
    Emoji {
        name: name.into(),
        code: code.into(),
        kind,
    }
}

fn tada() -> Emoji {
    emoji("tada", "1f389", Kind::Unicode)
}

fn lantern() -> Emoji {
    emoji("lantern", "1", Kind::Custom)
}

/// The server reports that a user added or removed a reaction.
fn react(canard: &mut Canard, message_id: i64, emoji: &Emoji, user_id: i64, op: Op) {
    let reaction = Reaction {
        emoji_name: emoji.name.clone(),
        emoji_code: emoji.code.clone(),
        kind: emoji.kind,
        user_id,
    };
    let _ = canard.orgs[0].handle_event(Event::Reaction {
        message_id,
        reaction,
        op,
    });
}

/// The ids and names of the users in the first organization.
fn people(canard: &Canard) -> Vec<(i64, String)> {
    let users = canard.orgs[0].users.iter();
    users.map(|it| (it.id, it.full_name.clone())).collect()
}

/// A message with a tada reaction from five users and an unknown one, and a
/// lantern reaction from two users.
async fn celebrated() -> (fake::Server, Canard, i64) {
    let (server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let sent = api::message::send(&client, DESIGN, "", "The lamp is lit").await;
    let id = sent.unwrap();
    visit(&mut canard, DESIGN).await;
    let people = people(&canard);
    for (user, _) in &people[..5] {
        react(&mut canard, id, &tada(), *user, Op::Add);
    }
    react(&mut canard, id, &tada(), 999_999, Op::Add);
    for (user, _) in &people[5..7] {
        react(&mut canard, id, &lantern(), *user, Op::Add);
    }
    (server, canard, id)
}

fn show(message_id: i64, emoji: Emoji) -> Message {
    let show = chat::reactions::Message::Show { message_id, emoji };
    panes(panes::Message::Chat(chat::Message::Reactions(show)))
}

fn is_listed(canard: &Canard) -> bool {
    canard.orgs[0].panes.as_ref().unwrap().reacted().is_some()
}

/// Which of these users are visible in the dialog. All names also appear in the
/// window behind it, so only texts at the position of its rows count.
fn listed(canard: &Canard, names: &[(i64, String)]) -> Vec<i64> {
    let mut frames = testing::Frames::new(WINDOW);
    let title = frames.find(canard.view(), "Reactions").unwrap();
    let mut is_row = |name: &str| {
        let row = frames.find(canard.view(), name);
        row.is_some_and(|it| it.y > title.y && (title.x + 100.0..title.x + 200.0).contains(&it.x))
    };
    let names = names.iter().filter(|(_, name)| is_row(name));
    names.map(|(id, _)| *id).collect()
}

#[tokio::test]
async fn the_dialog_lists_who_chose_each_emoji_and_follows_what_changes() {
    let (_server, mut canard, id) = celebrated().await;
    let names = people(&canard);
    let ids = |range: std::ops::Range<usize>| -> Vec<i64> {
        names[range].iter().map(|(id, _)| *id).collect()
    };
    finish(&mut canard, show(id, tada())).await;
    assert_eq!(listed(&canard, &names[..7]), ids(0..5));
    let unknown = (0, "Unknown User".to_owned());
    assert_eq!(listed(&canard, &[unknown]), [0]);

    let select = |emoji| {
        panes(panes::Message::Reacted(panes::reacted::Message::Select(
            emoji,
        )))
    };
    finish(&mut canard, select(lantern())).await;
    assert_eq!(listed(&canard, &names[..7]), ids(5..7));
    react(&mut canard, id, &lantern(), names[2].0, Op::Add);
    assert_eq!(listed(&canard, &names[..7]).len(), 3);
    // After everyone removed this reaction, the dialog shows the first of the
    // others.
    for index in [2, 5, 6] {
        react(&mut canard, id, &lantern(), names[index].0, Op::Remove);
    }
    assert_eq!(listed(&canard, &names[..7]), ids(0..5));

    let _ = canard.orgs[0].handle_event(Event::DeleteMessage {
        message_ids: vec![id],
    });
    assert!(!is_listed(&canard));
    let mut ui = testing::view(canard.view(), WINDOW);
    assert!(ui.find("Reactions").is_err());
}

#[tokio::test]
async fn the_dialog_goes_with_the_last_reaction() {
    let (_server, mut canard, id) = celebrated().await;
    let people = people(&canard);
    finish(&mut canard, show(id, tada())).await;
    let known = people[..7].iter().map(|(user, _)| *user);
    for user in known.chain([999_999]) {
        for emoji in [tada(), lantern()] {
            assert!(is_listed(&canard));
            react(&mut canard, id, &emoji, user, Op::Remove);
            if user == 999_999 {
                break;
            }
        }
    }
    assert!(!is_listed(&canard));
    // A new reaction doesn't open the dialog again.
    react(&mut canard, id, &tada(), people[0].0, Op::Add);
    assert!(!is_listed(&canard));
}

#[tokio::test]
async fn someone_in_the_dialog_opens_their_card_and_escape_closes_one_at_a_time() {
    let (_server, mut canard, id) = celebrated().await;
    let (user, name) = people(&canard)[0].clone();
    finish(&mut canard, show(id, tada())).await;
    let mut frames = testing::Frames::new(WINDOW);
    let row = frames.find(canard.view(), &name).unwrap();
    let click = testing::left_click();
    let pressed = frames.send_at(canard.view(), click, row.center());
    for message in pressed {
        let _ = canard.update(message);
    }
    let card = |canard: &Canard| {
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        panes.card.as_ref().map(panes::profile::State::id)
    };
    assert_eq!(card(&canard), Some(user));
    let shown = frames.find(canard.view(), &name).unwrap();
    assert!(shown.x > row.x + row.width, "{shown:?} beside {row:?}");

    let escape = || testing::press_named(Modifiers::empty(), Named::Escape);
    for (is_open, is_listed_after) in [(true, true), (false, false)] {
        assert_eq!(card(&canard).is_some(), is_open);
        for message in frames.send(canard.view(), [escape()]) {
            let _ = canard.update(message);
        }
        assert_eq!(is_listed(&canard), is_listed_after);
        assert_eq!(card(&canard), None);
    }
}

/// Saves pictures of the tooltip of a reaction with few and with many users,
/// and of the dialog. `PREVIEW` and `THEME` work as for `previews`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews_of_who_reacted() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard, id) = celebrated().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    canard.orgs[0].emoji.draw("1", drawing(96, 60));
    let size = (1000.0, 700.0);
    draw(&mut canard, size).await;
    let format = image::ColorType::Rgba8;
    let save = |name: &str, shown: testing::Picture| {
        let path = folder.join(format!("{name}-{theme}.png"));
        image::save_buffer(path, &shown.pixels, shown.width, shown.height, format).unwrap();
    };
    for (name, count) in [("many", "6"), ("few", "2")] {
        let chip = testing::Frames::new(size)
            .find(canard.view(), count)
            .unwrap();
        let at = (chip.center_x(), chip.center_y());
        let shown = testing::picture_rested(canard.view(), size, at, &canard.theme(), 2.0);
        save(name, shown);
    }
    finish(&mut canard, show(id, tada())).await;
    draw(&mut canard, size).await;
    let shown = testing::picture(canard.view(), size, None, &canard.theme(), 2.0);
    save("dialog", shown);
    let low = (600.0, 360.0);
    let shown = testing::picture(canard.view(), low, None, &canard.theme(), 2.0);
    save("low", shown);
}

/// Saves pictures of reactions and of a reply: `PREVIEW=/some/folder THEME=dark
/// cargo test reactions::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = session().await;
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let client = canard.orgs[0].client.clone();
    let words = "See [the plan](https://a.example) or https://b.example/map \u{1F6A2} **soon**";
    let content = format!("@_**Wren Halloway|8** said:\n```quote\n{words}\n```\nThank you");
    let sent = api::message::send(&client, DESIGN, "", &content).await;
    let id = sent.unwrap();
    for (code, name, kind) in [
        ("1", "lantern", Kind::Custom),
        ("2", "tide", Kind::Custom),
        ("3", "ducky", Kind::Custom),
        ("1f389", "tada", Kind::Unicode),
    ] {
        let emoji = Emoji {
            name: name.into(),
            code: code.into(),
            kind,
        };
        api::reaction::add(&client, id, &emoji).await.unwrap();
    }
    visit(&mut canard, DESIGN).await;
    for (code, width, height) in [("1", 64, 49), ("2", 30, 64), ("3", 64, 64)] {
        canard.orgs[0].emoji.draw(code, drawing(width, height));
    }
    let size = (1000.0, 700.0);
    draw(&mut canard, size).await;
    let picture = testing::picture(canard.view(), size, None, &canard.theme(), 2.0);
    let path = folder.join(format!("chips-{theme}.png"));
    let format = image::ColorType::Rgba8;
    image::save_buffer(path, &picture.pixels, picture.width, picture.height, format).unwrap();
}

/// `PREVIEW=/some/folder cargo test reactions::preview_emoji_in_chat -- --ignored`
#[tokio::test]
#[ignore = "draws pictures"]
async fn preview_emoji_in_chat() {
    const GENERAL: i64 = 2;
    const SIZE: (f32, f32) = (1152.0, 648.0);

    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    std::fs::create_dir_all(&folder).unwrap();
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    finish(&mut canard, chat(chat::Message::MarkAsRead)).await;
    let conversation = &mut canard.orgs[0].panes.as_mut().unwrap().chat;
    for (id, sender, words) in [
        (90_001, 9, "The **Harbor Cup** has a mascot! :tada:"),
        (90_002, 13, "The 🦆 on the pier? He stole my ⚽ yesterday."),
        (90_003, 10, "That’s more saves than I made all season. 😅"),
        (90_004, 18, "🦆😂🧑🏽‍🚀🫱🏽‍🫲🏿🇵🇹"),
        (
            90_005,
            8,
            "Kickoff at **noon tomorrow** by the ferry dock. ⚽✨",
        ),
        (90_006, 9, "I’ll bring 🍕 and a spare ball. 😉"),
    ] {
        let time = canard.now - (90_006 - id) * 60;
        let mut message = fixture::message(id, sender, "", time, words);
        message.stream_id = Some(GENERAL);
        conversation.insert_message(message);
    }
    for (id, symbol, users) in [
        (90_001, emoji("duck", "1f986", Kind::Unicode), 8..15),
        (90_001, tada(), 10..14),
        (90_001, emoji("heart", "2764", Kind::Unicode), 12..15),
        (90_003, emoji("joy", "1f602", Kind::Unicode), 8..20),
        (90_003, emoji("clap", "1f44f", Kind::Unicode), 9..14),
        (90_005, emoji("+1", "1f44d", Kind::Unicode), 9..17),
        (90_005, emoji("fire", "1f525", Kind::Unicode), 10..12),
    ] {
        for user in users {
            react(&mut canard, id, &symbol, user, Op::Add);
        }
    }
    draw(&mut canard, SIZE).await;
    let chip = testing::Frames::new(SIZE)
        .find(canard.view(), "12")
        .unwrap();
    let point = (chip.center_x(), chip.center_y());
    let toggle = || {
        let picker = chat::reactions::Message::TogglePicker(90_006);
        chat(chat::Message::Reactions(picker))
    };
    for theme in ["dark", "light"] {
        let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.into()));
        canard
            .appearance
            .update(appearance::Message::Choose(choice));
        let active = canard.theme();
        for scale in [1.0, 2.0] {
            let save = |name: &str, picture: testing::Picture| {
                let path = folder.join(format!("{name}-{theme}@{scale}x.png"));
                let (width, height) = (picture.width, picture.height);
                let format = image::ColorType::Rgba8;
                image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
            };
            save(
                "chat",
                testing::picture(canard.view(), SIZE, Some(point), &active, scale),
            );
            save(
                "reaction",
                testing::picture_rested(canard.view(), SIZE, point, &active, scale),
            );
            finish(&mut canard, toggle()).await;
            save(
                "picker",
                testing::picture(canard.view(), SIZE, None, &active, scale),
            );
            finish(&mut canard, toggle()).await;
        }
    }
}
