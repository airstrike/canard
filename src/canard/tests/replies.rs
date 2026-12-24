//! Messages that answer others, against a server.

use canard_client::api;

use super::harbor::{harbor, look, settle, signed_in, visit};
use super::*;
use crate::app::chat::composer;

const GENERAL: i64 = 2;
const DESIGN: i64 = 3;

#[tokio::test]
async fn a_press_on_a_reply_leads_to_what_it_answers() {
    let (_server, mut canard) = harbor().await;
    let client = canard.orgs[0].client.clone();
    let words = "Where did [the *ladder*](https://a.example/ladder) go?";
    let sent = api::message::send(&client, DESIGN, "", words).await;
    let id = sent.unwrap();
    visit(&mut canard, DESIGN).await;
    let org = &canard.orgs[0];
    let answered = org.app.as_ref().unwrap().chat.message(id).unwrap();
    let draft = composer::Draft {
        reply: Some(composer::Reply::to(answered, org)),
        ..composer::Draft::default()
    };
    let quote = draft.content();
    assert!(quote.starts_with("@_**Wren Halloway|8** [said](http"));
    // An earlier Canard only wrote a name.
    let bare = format!("@_**Wren Halloway** said:\n```quote\n{words}\n```");
    for quote in [quote, bare] {
        let mut canard = signed_in(&client).await;
        let content = format!("{quote}\n\nBehind the van");
        let sent = api::message::send(&client, DESIGN, "", &content).await;
        sent.unwrap();
        visit(&mut canard, DESIGN).await;
        look(&mut canard, WINDOW).await;
        let pressed: Vec<_> = {
            let mut ui = testing::view(canard.view(), WINDOW);
            testing::click_last(&mut ui, "Where did the ladder go?");
            ui.into_messages().collect()
        };
        assert!(!pressed.is_empty());
        let mut marked = None;
        for message in pressed {
            let task = canard.update(message);
            let app = canard.orgs[0].app.as_ref().unwrap();
            marked = marked.or(app.chat.marked());
            for message in testing::finish(task).await {
                let _ = canard.update(message);
                let app = canard.orgs[0].app.as_ref().unwrap();
                marked = marked.or(app.chat.marked());
            }
        }
        assert_eq!(marked, Some(id), "{quote}");
    }
}

/// Answer the message with these words, where it is. Returns its id.
async fn answer(canard: &mut Canard, words: &str) -> i64 {
    let org = &canard.orgs[0];
    let messages = org
        .app
        .as_ref()
        .unwrap()
        .chat
        .messages(&chat::Base::Channel(GENERAL));
    let message = messages.iter().find(|it| it.content.contains(words));
    let reply = composer::Reply::to(message.unwrap(), org);
    let id = reply.message_id;
    settle(canard, chat(chat::Message::StartReply(reply))).await;
    id
}

/// The messages that show as answered: whether each has these words, and how
/// far from the left its edge is.
fn answers(canard: &Canard, words: &'static str) -> Vec<(bool, u32)> {
    let theme = canard.theme();
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    let mut ui = testing::view(canard.view(), WINDOW);
    let line = ui.find(words).ok().and_then(|it| it.visible_bounds());
    let line = line.map(|it| it.center_y());
    let bars = picture.answered(&theme).into_iter();
    let has_words = |bar: &std::ops::Range<u32>| {
        line.is_some_and(|line| (bar.start as f32..bar.end as f32).contains(&line))
    };
    bars.map(|(x, bar)| (has_words(&bar), x)).collect()
}

fn compose(canard: &Canard, message: composer::Message) -> Message {
    let pane = canard.orgs[0].app.as_ref().unwrap().chat.pane();
    app(app::route(pane)(chat::Message::Composer(message)))
}

#[tokio::test]
async fn the_message_that_is_answered_stands_out_for_as_long_as_that_goes_on() {
    const WORDS: &str = "The sandwich did not make it.";

    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    look(&mut canard, WINDOW).await;
    let answers = |canard: &Canard| answers(canard, WORDS);
    assert_eq!(answers(&canard), []);
    let is_one = |canard: &Canard| matches!(answers(canard)[..], [(true, _)]);
    answer(&mut canard, WORDS).await;
    assert!(is_one(&canard));

    // It belongs to what is written there.
    visit(&mut canard, DESIGN).await;
    look(&mut canard, WINDOW).await;
    assert_eq!(answers(&canard), []);
    visit(&mut canard, GENERAL).await;
    look(&mut canard, WINDOW).await;
    assert!(is_one(&canard));

    let cancel = compose(&canard, composer::Message::CancelReply);
    settle(&mut canard, cancel).await;
    assert_eq!(answers(&canard), []);

    answer(&mut canard, WORDS).await;
    let paste = text_editor::Edit::Paste("Poor thing.".to_owned().into());
    let typed = composer::Message::Typed(text_editor::Action::Edit(paste));
    let place = chat::Place::topic(GENERAL, "");
    for message in [typed, composer::Message::Submit(place)] {
        let message = compose(&canard, message);
        settle(&mut canard, message).await;
    }
    assert_eq!(answers(&canard), []);
}

#[tokio::test]
async fn a_press_on_the_bar_leads_to_the_message_that_is_answered() {
    const WORDS: &str = "The sandwich did not make it.";

    let (_server, mut canard) = harbor().await;
    visit(&mut canard, GENERAL).await;
    look(&mut canard, WINDOW).await;
    let id = answer(&mut canard, WORDS).await;
    let pressed: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click_last(&mut ui, "Replying to");
        ui.into_messages().collect()
    };
    let mut marked = None;
    for message in pressed {
        for message in testing::finish(canard.update(message)).await {
            let _ = canard.update(message);
            marked = marked.or(canard.orgs[0].app.as_ref().unwrap().chat.marked());
        }
    }
    assert_eq!(marked, Some(id));
}

#[tokio::test]
async fn beside_its_channel_only_the_thread_with_the_reply_shows_what_it_answers() {
    const FIRST: &str = "Who has oars?";

    let (_server, mut canard) = harbor().await;
    let client = canard.orgs[0].client.clone();
    let sent = api::message::send(&client, GENERAL, "boats", FIRST).await;
    let id = sent.unwrap();
    visit(&mut canard, GENERAL).await;
    let open = chat::Message::SelectTopic("boats".into());
    settle(&mut canard, chat(open)).await;
    look(&mut canard, WINDOW).await;
    assert_eq!(answers(&canard, FIRST), []);
    let org = &canard.orgs[0];
    let app = org.app.as_ref().unwrap();
    assert_eq!(app.chat.pane(), chat::Pane::Beside);
    let reply = composer::Reply::to(app.chat.message(id).unwrap(), org);
    let start = chat::Message::StartReply(reply);
    let message = crate::canard::tests::app(app::route(chat::Pane::Beside)(start));
    settle(&mut canard, message).await;
    let bars = answers(&canard, FIRST);
    assert!(
        matches!(bars[..], [(_, x)] if x as f32 > WINDOW.0 / 2.0),
        "{bars:?}"
    );
}

/// Draw a reply being written: `PREVIEW=/some/folder cargo test
/// replies::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    const SIZE: (f32, f32) = (1200.0, 860.0);

    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (_server, mut canard) = harbor().await;
    let mut org = canard.orgs.remove(0);
    org.emoji = fixture::emoji();
    canard.orgs.push(org);
    visit(&mut canard, GENERAL).await;
    look(&mut canard, SIZE).await;
    let save = |name: &str, canard: &Canard, pointer| {
        let picture = testing::picture(canard.view(), SIZE, pointer, &canard.theme(), 2.0);
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        let path = folder.join(format!("{name}.png"));
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    for (name, words) in [
        ("whole", "the one that lies?"),
        ("within", "The sandwich did not make it."),
        ("mention", "the chandlery called back"),
    ] {
        answer(&mut canard, words).await;
        save(name, &canard, None);
    }
    answer(&mut canard, "the one that lies?").await;
    let row = {
        let mut ui = testing::view(canard.view(), SIZE);
        let place = ui.find("The good one or the one that lies?").unwrap();
        place.visible_bounds().unwrap()
    };
    save("pointer", &canard, Some((row.x + 60.0, row.center_y())));
    for id in [
        "dark",
        "light",
        "paper-light",
        "classic-tokyo-night-storm",
        "canard",
    ] {
        let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(id.into()));
        let choose = appearance::Message::Choose(choice);
        canard.appearance.update(choose);
        save(&format!("theme-{id}"), &canard, None);
    }
}
