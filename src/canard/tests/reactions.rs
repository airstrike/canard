//! Reactions, and who they are from, against a server.

use std::path::PathBuf;

use canard_client::api;
use canard_model::emoji::{Emoji, Kind};
use ui::content::image::Handle;

use super::harbor::{harbor, look, visit};
use super::*;

const DESIGN: i64 = 3;

/// Shades that go from one side to the other, in a frame.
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

/// Draw the chips and a reply: `PREVIEW=/some/folder THEME=dark cargo test
/// reactions::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = harbor().await;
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
    look(&mut canard, size).await;
    let picture = testing::picture(canard.view(), size, None, &canard.theme(), 2.0);
    let path = folder.join(format!("chips-{theme}.png"));
    let format = image::ColorType::Rgba8;
    image::save_buffer(path, &picture.pixels, picture.width, picture.height, format).unwrap();
}
