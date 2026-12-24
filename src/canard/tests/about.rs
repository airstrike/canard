//! Tests of the page about the app, and of what a click on its logo does.

use ui::theme::scheme;

use super::*;

/// The size of a window that is wide enough for the list of sections, and the
/// smallest size.
const SIZES: [(f32, f32); 2] = [(1200.0, 860.0), (720.0, 480.0)];

fn opened() -> Canard {
    let mut canard = canard(vec![fixture::org()]);
    let _ = canard.update(settings(settings::Message::Open));
    canard
}

/// The position of the center of the logo.
fn logo(canard: &Canard, size: (f32, f32)) -> (f32, f32) {
    let mut ui = testing::view(canard.view(), size);
    let version = ui.find(concat!("Version ", env!("CARGO_PKG_VERSION")));
    let version = version.unwrap().bounds();
    (version.center_x(), version.y - 120.0)
}

/// Click the logo five times, without a new layout of the window in between.
/// Returns the task of the last click.
fn click(canard: &mut Canard, size: (f32, f32)) -> Task<Message> {
    let (x, y) = logo(canard, size);
    let mut ui = testing::view(canard.view(), size);
    testing::click(&mut ui, x, y);
    let messages: Vec<_> = ui.into_messages().collect();
    let [message] = &messages[..] else {
        panic!("one message in {messages:?}");
    };
    let tasks = (0..5).map(|_| canard.update(message.clone()));
    tasks.last().unwrap()
}

#[test]
fn the_page_opens_at_every_size() {
    for size in SIZES {
        let mut canard = opened();
        let mut ui = testing::view(canard.view(), size);
        ui.click("About").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        let mut ui = testing::view(canard.view(), size);
        assert!(ui.find("Written by Andy Terra").is_ok(), "{size:?}");
    }
}

#[test]
fn a_search_for_the_version_finds_the_page() {
    let mut canard = opened();
    let _ = canard.update(settings(settings::Message::Search("version".into())));
    assert!(shows(&canard, "Written by Andy Terra"));
    assert!(!shows(&canard, "Appearance"));
}

#[tokio::test]
async fn five_clicks_on_the_logo_show_a_quack_for_a_moment() {
    let mut canard = opened();
    press(&mut canard, "About");
    for size in SIZES {
        let before = logo(&canard, size);
        let over = click(&mut canard, size);
        assert!(shows(&canard, "Quack!"));
        assert_eq!(logo(&canard, size), before, "nothing moves");
        for message in testing::finish(over).await {
            let _ = canard.update(message);
        }
        assert!(!shows(&canard, "Quack!"));
    }
}

#[test]
fn the_pointer_does_not_tell_that_the_logo_can_be_clicked() {
    let mut canard = opened();
    press(&mut canard, "About");
    let size = SIZES[0];
    let (x, y) = logo(&canard, size);
    let over = testing::interaction(canard.view(), size, (x, y));
    let beside = testing::interaction(canard.view(), size, (x + 200.0, y));
    assert_eq!(over, beside);
}

/// Saves pictures of the page: `PREVIEW=/some/folder cargo test about::previews
/// -- --ignored`.
#[test]
#[ignore = "draws pictures"]
fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let [wide, narrow] = SIZES;
    for name in ["dark", "light"] {
        let theme = Theme::from(&scheme::find(name).unwrap());
        let save = |file: &str, canard: &Canard, size, scale| {
            let picture = testing::picture(canard.view(), size, None, &theme, scale);
            let (width, height) = (picture.width, picture.height);
            let format = image::ColorType::Rgba8;
            let path = folder.join(format!("about-{name}{file}.png"));
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        };
        let mut canard = opened();
        press(&mut canard, "About");
        save("", &canard, wide, 2.0);
        save("-narrow", &canard, narrow, 1.0);
        drop(click(&mut canard, wide));
        save("-quack", &canard, wide, 1.0);
    }
}
