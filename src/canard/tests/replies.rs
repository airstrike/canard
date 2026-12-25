//! Tests of replies to messages, against a fake server.

use canard_client::api;

use super::harness::{draw, finish, session, signed_in, visit};
use super::*;
use crate::panes::chat::composer;

const GENERAL: i64 = 2;
const DESIGN: i64 = 3;

#[tokio::test]
async fn a_press_on_a_reply_goes_to_the_message_it_answers() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let words = "Where did [the *ladder*](https://a.example/ladder) go?";
    let sent = api::message::send(&client, DESIGN, "", words).await;
    let id = sent.unwrap();
    visit(&mut canard, DESIGN).await;
    let org = &canard.orgs[0];
    let answered = org.panes.as_ref().unwrap().chat.message(id).unwrap();
    let draft = composer::Draft {
        reply: Some(composer::Reply::to(answered, org)),
        ..composer::Draft::default()
    };
    let quote = draft.content();
    assert!(quote.starts_with("@_**Wren Halloway|8** [said](http"));
    // Earlier versions of Canard only wrote the name.
    let bare = format!("@_**Wren Halloway** said:\n```quote\n{words}\n```");
    for quote in [quote, bare] {
        let mut canard = signed_in(&client).await;
        let content = format!("{quote}\n\nBehind the van");
        let sent = api::message::send(&client, DESIGN, "", &content).await;
        sent.unwrap();
        visit(&mut canard, DESIGN).await;
        draw(&mut canard, WINDOW).await;
        let pressed: Vec<_> = {
            let mut ui = testing::view(canard.view(), WINDOW);
            testing::click_last(&mut ui, "Where did the ladder go?");
            ui.into_messages().collect()
        };
        assert!(!pressed.is_empty());
        let mut marked = None;
        for message in pressed {
            let task = canard.update(message);
            let panes = canard.orgs[0].panes.as_ref().unwrap();
            marked = marked.or(panes.chat.marked());
            for message in testing::finish(task).await {
                let _ = canard.update(message);
                let panes = canard.orgs[0].panes.as_ref().unwrap();
                marked = marked.or(panes.chat.marked());
            }
        }
        assert_eq!(marked, Some(id), "{quote}");
    }
}

/// Start a reply to the message with this text. Returns its id.
async fn answer(canard: &mut Canard, words: &str) -> i64 {
    let org = &canard.orgs[0];
    let messages = org
        .panes
        .as_ref()
        .unwrap()
        .chat
        .messages(&chat::Base::Channel(GENERAL));
    let message = messages.iter().find(|it| it.content.contains(words));
    let reply = composer::Reply::to(message.unwrap(), org);
    let id = reply.message_id;
    finish(canard, chat(chat::Message::StartReply(reply))).await;
    id
}

/// The messages that are highlighted because a reply to them is being written:
/// whether each contains these words, and the position of its left edge.
fn answers(canard: &Canard, words: &'static str) -> Vec<(bool, u32)> {
    let theme = canard.theme();
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    let mut ui = testing::view(canard.view(), WINDOW);
    let line = ui.find(words).ok().and_then(|it| it.visible_bounds());
    let line = line.map(|it| it.center_y());
    let bars = picture.replies(&theme).into_iter();
    let has_words = |bar: &std::ops::Range<u32>| {
        line.is_some_and(|line| (bar.start as f32..bar.end as f32).contains(&line))
    };
    bars.map(|(x, bar)| (has_words(&bar), x)).collect()
}

fn compose(canard: &Canard, message: composer::Message) -> Message {
    let pane = canard.orgs[0].panes.as_ref().unwrap().chat.pane();
    panes(panes::route(pane)(chat::Message::Composer(message)))
}

#[tokio::test]
async fn the_message_that_is_answered_stands_out_during_the_reply() {
    const WORDS: &str = "The sandwich did not make it.";

    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    let answers = |canard: &Canard| answers(canard, WORDS);
    assert_eq!(answers(&canard), []);
    let is_one = |canard: &Canard| matches!(answers(canard)[..], [(true, _)]);
    answer(&mut canard, WORDS).await;
    assert!(is_one(&canard));

    // The reply belongs to the draft in the other channel.
    visit(&mut canard, DESIGN).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(answers(&canard), []);
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert!(is_one(&canard));

    let cancel = compose(&canard, composer::Message::CancelReply);
    finish(&mut canard, cancel).await;
    assert_eq!(answers(&canard), []);

    answer(&mut canard, WORDS).await;
    let paste = text_editor::Edit::Paste("Poor thing.".to_owned().into());
    let typed = composer::Message::Typed(text_editor::Action::Edit(paste));
    let place = chat::Place::topic(GENERAL, "");
    for message in [typed, composer::Message::Submit(place)] {
        let message = compose(&canard, message);
        finish(&mut canard, message).await;
    }
    assert_eq!(answers(&canard), []);
}

#[tokio::test]
async fn a_press_on_the_reply_bar_goes_to_the_message_that_is_answered() {
    const WORDS: &str = "The sandwich did not make it.";

    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    let id = answer(&mut canard, WORDS).await;
    let _ = press(&mut canard, "Replying to");
    assert_eq!(marked(&canard), Some(id));
}

#[tokio::test]
async fn beside_its_channel_only_the_thread_with_the_reply_shows_what_it_answers() {
    const FIRST: &str = "Who has oars?";

    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let sent = api::message::send(&client, GENERAL, "boats", FIRST).await;
    let id = sent.unwrap();
    visit(&mut canard, GENERAL).await;
    let open = chat::Message::SelectTopic("boats".into());
    finish(&mut canard, chat(open)).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(answers(&canard, FIRST), []);
    let org = &canard.orgs[0];
    let panes = org.panes.as_ref().unwrap();
    assert_eq!(panes.chat.pane(), chat::Pane::Beside);
    let reply = composer::Reply::to(panes.chat.message(id).unwrap(), org);
    let start = chat::Message::StartReply(reply);
    let message = crate::canard::tests::panes(panes::route(chat::Pane::Beside)(start));
    finish(&mut canard, message).await;
    let bars = answers(&canard, FIRST);
    assert!(
        matches!(bars[..], [(_, x)] if x as f32 > WINDOW.0 / 2.0),
        "{bars:?}"
    );
}

/// Click the last text with these words, such as the quote above a reply, and
/// handle the messages that follow at once. Returns the remaining tasks.
fn press(canard: &mut Canard, words: &'static str) -> Vec<Task<Message>> {
    let pressed: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click_last(&mut ui, words);
        ui.into_messages().collect()
    };
    assert!(!pressed.is_empty());
    pressed.into_iter().map(|it| canard.update(it)).collect()
}

fn marked(canard: &Canard) -> Option<i64> {
    canard.orgs[0].panes.as_ref().unwrap().chat.marked()
}

fn reads(canard: &Canard, words: &str) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::words(&mut ui).iter().any(|it| it.contains(words))
}

/// The channel "design" with a message, `others` more messages, and a reply to
/// the first one. The signed-in user sent all of them. Returns the id of the
/// first one.
async fn answered(others: usize) -> (fake::Server, Canard, i64) {
    let (server, client) = fixture::server().await;
    let send = |words: String| {
        let client = client.clone();
        async move {
            api::message::send(&client, DESIGN, "", &words)
                .await
                .unwrap()
        }
    };
    let id = send("Where is the ladder?".into()).await;
    let page = api::message::by_ids(&client, &[id]).await.unwrap();
    let canard = signed_in(&client).await;
    let reply = composer::Reply::to(&page[0], &canard.orgs[0]);
    for number in 0..others {
        send(format!("Plank {number}")).await;
    }
    let draft = composer::Draft {
        reply: Some(reply),
        ..composer::Draft::default()
    };
    send(format!("{}\n\nBehind the van", draft.content())).await;
    let mut canard = signed_in(&client).await;
    visit(&mut canard, DESIGN).await;
    draw(&mut canard, WINDOW).await;
    let _ = server.requests();
    (server, canard, id)
}

fn asks_for_messages(server: &fake::Server) -> bool {
    let requests = server.requests();
    let mut requests = requests.iter();
    requests.any(|it| it.starts_with("GET") && it.ends_with("/messages"))
}

#[tokio::test]
async fn a_reply_to_a_message_that_is_here_leads_there_without_the_server() {
    let (server, mut canard, id) = answered(12).await;
    let tasks = press(&mut canard, "Where is the ladder?");
    assert_eq!(marked(&canard), Some(id), "at once");
    assert!(reads(&canard, "Behind the van"));
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    assert!(panes.chat.passage_messages().is_empty());

    // A second click restarts the time for which the message is highlighted.
    let again = press(&mut canard, "Where is the ladder?");
    for message in testing::finish(Task::batch(tasks)).await {
        let _ = canard.update(message);
    }
    assert_eq!(marked(&canard), Some(id), "the first moment is over");
    for message in testing::finish(Task::batch(again)).await {
        let _ = canard.update(message);
    }
    assert_eq!(marked(&canard), None);
    assert!(!asks_for_messages(&server));
}

#[tokio::test]
async fn the_conversation_stays_until_an_older_message_is_loaded() {
    let (server, mut canard, id) = answered(70).await;
    let link = {
        let org = &canard.orgs[0];
        let page = api::message::by_ids(&org.client, &[id]).await.unwrap();
        org.address_of(&page[0]).unwrap()
    };
    let _ = server.requests();
    let follow = || chat(chat::Message::LinkClicked(link.clone()));
    let task = canard.update(follow());
    assert!(reads(&canard, "Behind the van") && reads(&canard, "Plank 69"));
    assert_eq!(marked(&canard), None);
    let answers = testing::finish(task).await;
    assert!(asks_for_messages(&server));
    assert!(reads(&canard, "Behind the van"));
    for answer in answers {
        let _ = canard.update(answer);
    }
    assert_eq!(marked(&canard), Some(id));
    assert!(reads(&canard, "Where is the ladder?") && !reads(&canard, "Behind the van"));

    // If the request fails, the loaded messages stay.
    let place = chat::Place::topic(DESIGN, "");
    finish(&mut canard, chat(chat::Message::ScrollToEnd)).await;
    assert_eq!(
        canard.orgs[0]
            .panes
            .as_ref()
            .unwrap()
            .conversation_in(chat::Pane::Main),
        Some(place)
    );
    let task = canard.update(follow());
    drop(server);
    let mut later = Vec::new();
    for answer in testing::finish(task).await {
        later.push(canard.update(answer));
    }
    assert!(reads(&canard, "Couldn't load the message") && reads(&canard, "Behind the van"));
    for message in testing::finish(Task::batch(later)).await {
        let _ = canard.update(message);
    }
    assert!(!reads(&canard, "Couldn't load the message") && reads(&canard, "Behind the van"));
}

#[tokio::test]
async fn a_late_response_does_not_reopen_a_conversation_that_was_left() {
    let (_server, mut canard, id) = answered(70).await;
    let client = canard.orgs[0].client.clone();
    let place = chat::Place::topic(DESIGN, "");
    let spot = chat::Spot {
        place: place.clone(),
        pane: chat::Pane::Main,
    };
    let near = {
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        panes.chat.messages(&place.base()).last().unwrap().id
    };
    // Then the user goes to a message that is loaded, or to the end.
    for goes_on in [true, false] {
        let panes = canard.orgs[0].panes.as_mut().unwrap();
        let first = panes.chat.go_to(spot.clone(), id, Some(&client));
        if goes_on {
            let _ = panes.chat.go_to(spot.clone(), near, Some(&client));
        } else {
            let _ = canard.update(chat(chat::Message::ScrollToEnd));
        }
        for answer in testing::finish(first).await {
            let _ = canard.update(chat(answer));
        }
        assert_eq!(marked(&canard), Some(near));
        assert!(reads(&canard, "Behind the van"));
    }
}

/// Saves pictures of a reply that is being written: `PREVIEW=/some/folder cargo
/// test replies::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    const SIZE: (f32, f32) = (1200.0, 860.0);

    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (server, mut canard) = session().await;
    let mut org = canard.orgs.remove(0);
    org.emoji = fixture::emoji();
    canard.orgs.push(org);
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, SIZE).await;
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
    let cancel = {
        let mut ui = testing::view(canard.view(), SIZE);
        let place = ui.find(testing::symbol("x")).unwrap();
        place.visible_bounds().unwrap()
    };
    save(
        "cancel",
        &canard,
        Some((cancel.center_x(), cancel.center_y())),
    );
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
    drop(server);
    let client = canard.orgs[0].client.clone();
    let panes = canard.orgs[0].panes.as_mut().unwrap();
    let place = chat::Place::topic(GENERAL, "");
    let pane = chat::Pane::Main;
    let went = panes
        .chat
        .go_to(chat::Spot { place, pane }, 1, Some(&client));
    for message in testing::finish(went).await {
        let _ = canard.update(chat(message));
    }
    save("unreached", &canard, None);
}
