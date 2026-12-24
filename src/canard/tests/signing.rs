//! Tests of signing in and out in the window of the app.

use std::path::PathBuf;

use super::harness::*;
use super::*;

fn server(message: auth::server::Message) -> Message {
    Message::Auth(auth::Message::Server(message))
}

fn login(message: auth::login::Message) -> Message {
    Message::Auth(auth::Message::Login(message))
}

#[tokio::test]
async fn whoever_chooses_a_server_and_has_a_password_gets_in() {
    let fake = fake::Server::start(fake::Community::Tidepool, 0).await;
    let fake = fake.unwrap();
    let mut canard = canard(Vec::new());
    canard.screen = Screen::Auth(auth::Auth::beside(&fake));
    let typed = auth::server::Message::Typed(fake.url().into());
    finish(&mut canard, server(typed)).await;
    finish(&mut canard, server(auth::server::Message::Submit)).await;
    for message in [
        auth::login::Message::Login("wren@tidepool.test".into()),
        auth::login::Message::Password("right".into()),
    ] {
        finish(&mut canard, login(message)).await;
    }
    // The task of the event queue never ends, so only the first message is
    // handled.
    let submit = canard.update(login(auth::login::Message::Submit));
    let answer = testing::first(submit).await.unwrap();
    drop(canard.update(answer));
    assert_eq!(canard.orgs.len(), 1);
    let saved = session::load();
    assert_eq!(saved[0].server_url, fake.url());
    assert_eq!(saved[0].api_key.reveal(), fixture::KEY);
}

/// The servers with images on disk.
fn pictured() -> Vec<String> {
    let mut names = Vec::new();
    for kind in ["icons", "emoji"] {
        let thread = format!("{:?}", std::thread::current().id());
        let folder = crate::directory::cache().join(kind).join(thread);
        for entry in std::fs::read_dir(folder).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            names.push(format!("{kind}/{name}"));
        }
    }
    names.sort();
    names
}

#[tokio::test]
async fn the_pictures_of_a_server_are_deleted_with_its_last_account() {
    let (servers, mut canard) = pair().await;
    let [tidepool, allotment] = servers.each_ref().map(|it| cache::filename_for(it.url()));
    let of = |server: &str| {
        [
            format!("emoji/{server}"),
            format!("icons/{server}"),
            format!("icons/{server}.json"),
        ]
    };
    let mut all: Vec<_> = of(&tidepool).into_iter().chain(of(&allotment)).collect();
    all.sort();
    assert_eq!(pictured(), all);

    // Another account on the first server still needs its images.
    let account = session::Account {
        email: "imke@tidepool.test".into(),
        ..canard.orgs[0].account.clone()
    };
    canard.orgs.push(org::Org::new(org::Id(2), account));
    canard.sign_out(org::Id(0));
    assert_eq!(pictured(), all);
    canard.sign_out(org::Id(2));
    assert_eq!(pictured(), of(&allotment));
    canard.sign_out(org::Id(1));
    assert!(pictured().is_empty());
}

/// Saves pictures of each step: `PREVIEW=/some/folder THEME=dark cargo test
/// signing::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let fake = fake::Server::start(fake::Community::Tidepool, 0).await;
    let fake = fake.unwrap();
    let mut canard = canard(Vec::new());
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let save = |name: &str, canard: &Canard, size: (f32, f32)| {
        for scale in [1_u8, 2] {
            let (view, active) = (canard.view(), canard.theme());
            let picture = testing::picture(view, size, None, &active, f32::from(scale));
            let path = folder.join(format!("{name}-{theme}@{scale}x.png"));
            let (width, height) = (picture.width, picture.height);
            let format = image::ColorType::Rgba8;
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        }
    };
    let size = (1100.0, 820.0);
    let small = (720.0, 480.0);
    let typed = |words: &str| server(auth::server::Message::Typed(words.into()));

    canard.screen = Screen::Auth(auth::Auth::beside(&fake));
    save("server", &canard, size);
    save("server-narrow", &canard, small);
    let loading = canard.update(typed("k"));
    save("server-loading", &canard, size);
    for message in testing::finish(loading).await {
        finish(&mut canard, message).await;
    }
    finish(&mut canard, typed("i")).await;
    save("server-found", &canard, size);
    finish(&mut canard, typed("chat.boats.example")).await;
    save("server-address", &canard, size);
    finish(&mut canard, typed("boathouse")).await;
    save("server-nothing", &canard, size);
    finish(&mut canard, typed("http://127.0.0.1:1")).await;
    drop(canard.update(server(auth::server::Message::Submit)));
    save("server-connecting", &canard, size);
    let _ = canard.update(server(auth::server::Message::Back));
    finish(&mut canard, server(auth::server::Message::Submit)).await;
    save("server-silent", &canard, size);

    fake.set("communities", "fail").unwrap();
    canard.screen = Screen::Auth(auth::Auth::beside(&fake));
    finish(&mut canard, typed("kelp")).await;
    save("server-failed", &canard, size);

    for methods in ["any", "browser", "password"] {
        fake.set("entrance", methods).unwrap();
        canard.screen = Screen::Auth(auth::Auth::beside(&fake));
        finish(&mut canard, typed(fake.url())).await;
        finish(&mut canard, server(auth::server::Message::Submit)).await;
        save(&format!("methods-{methods}"), &canard, size);
        if methods == "any" {
            save("methods-narrow", &canard, small);
        }
        if methods == "browser" {
            finish(&mut canard, login(auth::login::Message::Browse(0))).await;
            save("key", &canard, size);
            save("key-narrow", &canard, small);
            finish(&mut canard, login(auth::login::Message::Submit)).await;
            save("key-refused", &canard, size);
        }
    }
    let wrong = auth::login::Message::Password("wrong".into());
    finish(&mut canard, login(wrong)).await;
    finish(&mut canard, login(auth::login::Message::Submit)).await;
    save("methods-refused", &canard, size);
    let _ = canard.update(login(auth::login::Message::Submit));
    save("methods-busy", &canard, size);
    canard.screen = Screen::Auth(auth::Auth::waiting());
    save("browser", &canard, size);
}
