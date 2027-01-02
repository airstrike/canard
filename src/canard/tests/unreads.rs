//! Tests of unread messages and of marking them as read, against a fake server.

use std::path::PathBuf;

use canard_client::api;
use canard_client::event_queue::{Event, Signal, unread};
use canard_model::people::People;

use super::harness::{draw, finish, pair, receive, session, signed_in, visit};
use super::views::{state, write};
use super::*;
use crate::panes::activity::View;
use crate::panes::context;

const GENERAL: i64 = 2;
const DESIGN: i64 = 3;
const ENGINEERING: i64 = 4;
const HELP: i64 = 6;
const PROJECTS: i64 = 20;
const ME: &str = "@**Wren Halloway**";

/// The unread state in the first organization, which is the one that is open.
fn tally(canard: &Canard, place: &chat::Place) -> (bool, usize) {
    let tally = canard.orgs[0].tally(place);
    (tally.is_unread, tally.mentions)
}

fn channel(canard: &Canard, id: i64) -> (bool, usize) {
    tally(canard, &chat::Place::channel(id))
}

/// Whether the newest message of a topic is read on the server.
async fn is_read(canard: &Canard, stream_id: i64, topic: &str) -> bool {
    let client = &canard.orgs[0].client;
    let newest = api::message::newest_of_topic(client, stream_id, topic).await;
    let newest = newest.unwrap().unwrap();
    newest.flags.iter().any(|flag| flag == "read")
}

/// The server reports a new message from another user.
async fn arrive(canard: &mut Canard, id: i64, stream_id: i64, topic: &str, words: &str) {
    let mut message = fixture::message(id, 9, topic, canard.now, words);
    message.stream_id = Some(stream_id);
    if words.contains(ME) {
        message.flags = vec!["mentioned".into()];
    }
    receive(canard, Signal::Dispatch(Event::Message(message))).await;
}

/// A message id that is higher than any on the server.
const LATER: i64 = 1_000_000;

#[tokio::test]
async fn a_channel_is_read_once_someone_looks_at_its_end() {
    let (_server, mut canard) = session().await;
    assert_eq!(channel(&canard, GENERAL), (true, 1));
    // The window has no focus, so nothing is marked as read.
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(channel(&canard, GENERAL), (true, 1));
    assert!(!is_read(&canard, GENERAL, "").await);

    finish(&mut canard, Message::Focused(true)).await;
    assert_eq!(channel(&canard, GENERAL), (false, 0));
    assert!(is_read(&canard, GENERAL, "").await);
    // The other channels are still unread, and the line above the new messages
    // is still shown.
    assert_eq!(channel(&canard, ENGINEERING), (true, 1));
    assert!(shows(&canard, "NEW"));
    finish(&mut canard, panes(panes::Message::Escape)).await;
    draw(&mut canard, WINDOW).await;
    assert!(!shows(&canard, "NEW"));

    // A new message stays unread while the settings cover the channel.
    let open = settings::Message::Open;
    finish(&mut canard, panes(panes::Message::Settings(open))).await;
    arrive(&mut canard, LATER, GENERAL, "", "ahoy").await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(channel(&canard, GENERAL), (true, 0));
}

#[tokio::test]
async fn sending_a_message_removes_the_divider() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, Message::Focused(true)).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "NEW"));
    let words = text_editor::Edit::Paste(std::sync::Arc::new("On my way".into()));
    let typed = chat::composer::Message::Typed(text_editor::Action::Edit(words));
    let sent = chat::composer::Message::Submit(chat::Place::topic(GENERAL, ""));
    for message in [typed, sent] {
        finish(&mut canard, chat(chat::Message::Composer(message))).await;
    }
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "On my way") && !shows(&canard, "NEW"));
}

#[tokio::test]
async fn nothing_moves_when_a_divider_above_the_view_disappears() {
    const LOW: (f32, f32) = (1280.0, 520.0);

    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    for number in 0..20 {
        let words = format!("wave {number}");
        arrive(&mut canard, LATER + number, GENERAL, "", &words).await;
    }
    let mut frames = testing::Frames::new(LOW);
    let _ = frames.show(canard.view(), 0.0, "wave 8");
    let _ = frames.show(canard.view(), 4.0, "wave 8");
    let before = frames.show(canard.view(), 0.0, "wave 8").unwrap();
    assert_eq!(frames.show(canard.view(), 0.0, "NEW"), None);
    let line = |canard: &Canard| {
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        panes.chat.reading.line(chat::Pane::Main)
    };
    assert!(line(&canard).is_some());
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert_eq!(line(&canard), None);
    let _ = frames.show(canard.view(), 0.0, "wave 8");
    let after = frames.show(canard.view(), 0.0, "wave 8").unwrap();
    // The scroll position is rounded, so it can differ by a tiny part of a pixel.
    assert!((after - before).abs() < 0.01, "{before} became {after}");
}

#[tokio::test]
async fn the_posts_of_a_forum_are_read_one_by_one() {
    const POST: &str = "Gauge reads 4 cm high after the battery swap, only at spring tide";

    let (_server, mut canard) = session().await;
    finish(&mut canard, Message::Focused(true)).await;
    visit(&mut canard, HELP).await;
    draw(&mut canard, WINDOW).await;
    let post = chat::Place::topic(HELP, POST);
    assert!(tally(&canard, &post).0);
    let open = forum::Message::Open(POST.into());
    finish(&mut canard, panes(panes::Message::Forum(open))).await;
    draw(&mut canard, WINDOW).await;
    assert!(!tally(&canard, &post).0);
    assert!(is_read(&canard, HELP, POST).await);
}

#[tokio::test]
async fn a_message_marked_as_unread_stays_so_until_one_comes_back() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, Message::Focused(true)).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(channel(&canard, GENERAL), (false, 0));

    let client = canard.orgs[0].client.clone();
    let newest = api::message::newest_of_topic(&client, GENERAL, "").await;
    let id = newest.unwrap().unwrap().id;
    api::flag::unread_from(&client, GENERAL, "", id)
        .await
        .unwrap();
    let again = unread::Message {
        id,
        place: unread::Place::Topic {
            stream_id: GENERAL,
            topic: "".into(),
        },
        is_mention: true,
    };
    let change = unread::Change::Unread(vec![again]);
    receive(&mut canard, Signal::Dispatch(Event::Unread(change))).await;
    draw(&mut canard, WINDOW).await;
    finish(&mut canard, Message::Focused(false)).await;
    finish(&mut canard, Message::Focused(true)).await;
    assert_eq!(channel(&canard, GENERAL), (true, 1));
    assert!(!is_read(&canard, GENERAL, "").await);

    visit(&mut canard, DESIGN).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(channel(&canard, GENERAL), (false, 0));
    assert!(is_read(&canard, GENERAL, "").await);
}

#[tokio::test]
async fn new_messages_out_of_view_have_a_button_to_go_there() {
    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    // More messages than the window can show.
    let first = canard.orgs[0].unread.first(&chat::Place::channel(GENERAL));
    for number in 0..60 {
        arrive(&mut canard, LATER + number, GENERAL, "", "ahoy").await;
    }
    draw(&mut canard, WINDOW).await;
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    let line = panes.chat.reading.line(chat::Pane::Main).unwrap();
    assert_eq!(Some(line.id), first);
    let words = testing::words(&mut testing::view(canard.view(), WINDOW));
    // The line above the new messages was visible before they arrived, so there
    // is no bar that leads to it.
    assert!(!words.iter().any(|it| it.contains("new messages since")));

    visit(&mut canard, DESIGN).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    let words = testing::words(&mut testing::view(canard.view(), WINDOW));
    let text = format!("{} new messages since", line.count);
    assert!(words.iter().any(|it| it.starts_with(&text)), "{words:?}");
    press(&mut canard, "Mark as Read");
    assert_eq!(channel(&canard, GENERAL), (false, 0));
    assert!(!shows(&canard, "Mark as Read"));
}

#[tokio::test]
async fn new_messages_that_are_not_loaded_can_be_gone_to() {
    let (server, client) = fixture::server().await;
    let ines = Client::new(
        client.base_url(),
        "ines@tidepool.test",
        "fa4e0000000000000000000000000009",
    );
    for number in 0..70 {
        let words = format!("wave {number}");
        let sent = api::message::send(&ines, GENERAL, "waves", &words).await;
        sent.unwrap();
    }
    let mut canard = signed_in(&client).await;
    finish(&mut canard, Message::Focused(true)).await;
    let open = sidebar::Message::SelectTopic {
        stream_id: GENERAL,
        topic: "waves".into(),
    };
    finish(&mut canard, panes(panes::Message::Sidebar(open))).await;
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "70 new messages") && !shows(&canard, "NEW"));
    let jump = canard.update(chat(chat::Message::JumpToNew));
    for message in testing::finish(jump).await {
        let _ = canard.update(message);
    }
    draw(&mut canard, WINDOW).await;
    assert!(shows(&canard, "NEW") && shows(&canard, "wave 0"));
    assert!(!shows(&canard, "70 new messages"));
    drop(server);
}

#[tokio::test]
async fn read_messages_are_reported_again_after_a_failure() {
    let (server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    server.set("changes", "once").unwrap();
    finish(&mut canard, Message::Focused(true)).await;
    assert_eq!(channel(&canard, GENERAL), (false, 0));
    assert!(is_read(&canard, GENERAL, "").await);
}

/// All unread messages on the server, with the recipients for direct messages.
async fn unread_on_server(org: &org::Org) -> Vec<(i64, Option<People>)> {
    let narrow = r#"[{"operator":"is","operand":"unread"}]"#;
    let range = api::message::Range::newest(narrow, 1000);
    let page = api::message::get(&org.client, range).await.unwrap();
    page.messages
        .iter()
        .map(|message| (message.id, message.conversation()))
        .collect()
}

/// Both one-to-one and group DMs are unread on the first server.
fn directs(unread: &[(i64, Option<People>)]) -> Vec<(i64, Option<People>)> {
    let messages = unread.iter().filter(|(_, people)| people.is_some());
    let direct: Vec<_> = messages.cloned().collect();
    let mut people = direct.iter().filter_map(|(_, people)| people.as_ref());
    assert!(people.clone().any(|it| it.ids().len() == 2));
    assert!(people.any(People::is_group));
    assert!(direct.len() < unread.len());
    direct
}

#[tokio::test]
async fn explicitly_marking_a_dm_as_read_only_changes_that_conversation() {
    let (_server, mut app) = session().await;
    let mut unread = unread_on_server(&app.orgs[0]).await;
    let dm = People::new([8, 9]);
    let read = context::Request::Read(chat::Place::Direct(dm.clone()));
    let send = context::Message::Send(read);
    finish(&mut app, panes(panes::Message::Context(send))).await;
    let before = unread.len();
    unread.retain(|(_, people)| people.as_ref() != Some(&dm));
    assert!(unread.len() < before);
    assert_eq!(unread_on_server(&app.orgs[0]).await, unread);
}

#[tokio::test]
async fn the_server_menu_confirms_before_marking_only_channels_as_read() {
    let (_server, mut canard) = session().await;
    let before = unread_on_server(&canard.orgs[0]).await;
    choose(&mut canard, "Mark All Channels as Read");
    let question = "Mark all channels on this server as read? \
                    Your direct messages will stay unchanged.";
    assert!(shows(&canard, question));
    assert!(canard.orgs[0].total().is_unread);
    press(&mut canard, "Cancel");
    assert!(!shows(&canard, question));
    assert_eq!(unread_on_server(&canard.orgs[0]).await, before);

    choose(&mut canard, "Mark All Channels as Read");
    let confirm = context::dialog::Message::Confirm;
    let confirm = context::Message::Dialog(confirm);
    finish(&mut canard, panes(panes::Message::Context(confirm))).await;
    assert!(!shows(&canard, question));
    assert_eq!(unread_on_server(&canard.orgs[0]).await, directs(&before));
    // This harness doesn't poll events. Read the updated counts from a fresh
    // registration, including both kinds of direct conversation.
    let again = signed_in(&canard.orgs[0].client).await;
    assert_eq!(again.orgs[0].total(), org::unread::Tally::default());
    assert_eq!(
        again.orgs[0].unread.direct(),
        canard.orgs[0].unread.direct()
    );
}

#[tokio::test]
async fn shift_escape_reads_only_the_visible_servers_channels_from_activity() {
    let (_servers, mut app) = pair().await;
    let first = unread_on_server(&app.orgs[0]).await;
    let second = unread_on_server(&app.orgs[1]).await;
    assert!(second.iter().any(|(_, dm)| dm.is_none()));

    for (index, view) in [(1, View::Recent), (0, View::Feed)] {
        finish(&mut app, Message::SelectOrg(index)).await;
        let open = panes::Message::Sidebar(sidebar::Message::Activity(view));
        let id = app.orgs[index].id;
        finish(
            &mut app,
            Message::Org {
                id,
                msg: org::Message::Panes(open),
            },
        )
        .await;
        finish(&mut app, Message::Shortcut(shortcut::Action::ReadChannels)).await;
        let panes = app.orgs[index].panes.as_ref().unwrap();
        assert_eq!(panes.sidebar.activity, Some(view));
        assert!(panes.context.dialog().is_none());
        if index == 1 {
            assert_eq!(unread_on_server(&app.orgs[0]).await, first);
            assert!(unread_on_server(&app.orgs[1]).await.is_empty());
        }
    }
    assert_eq!(unread_on_server(&app.orgs[0]).await, directs(&first));
}

#[tokio::test]
async fn shift_escape_leaves_home_overlays_and_disconnected_servers_alone() {
    let (_server, mut app) = session().await;
    let before = unread_on_server(&app.orgs[0]).await;
    let read = || Message::Shortcut(shortcut::Action::ReadChannels);
    finish(&mut app, Message::Home(home::Message::People)).await;
    finish(&mut app, read()).await;
    assert!(app.home.is_people());
    let open = home::Conversation {
        org: app.orgs[0].id,
        people: People::new([8, 9]),
    };
    finish(&mut app, Message::Home(home::Message::Open(open.clone()))).await;
    finish(&mut app, read()).await;
    assert_eq!(app.home.shown(), Some(&open));
    finish(&mut app, Message::SelectOrg(0)).await;
    finish(&mut app, settings(settings::Message::Open)).await;
    finish(&mut app, read()).await;
    assert!(state(&app).settings.is_open());
    finish(&mut app, settings(settings::Message::Close)).await;
    let members = panes::header::Message::ToggleMembers(window::Room::Over);
    finish(&mut app, panes(panes::Message::Header(members))).await;
    finish(&mut app, read()).await;
    assert!(state(&app).panel_is_over());
    finish(&mut app, panes(panes::Message::LeaveMembers)).await;
    receive(&mut app, Signal::Disconnected).await;
    finish(&mut app, read()).await;
    assert_eq!(unread_on_server(&app.orgs[0]).await, before);
}

#[tokio::test]
async fn shift_escape_preserves_the_open_topic_and_draft() {
    let (_server, mut app) = session().await;
    visit(&mut app, GENERAL).await;
    let open = chat::Message::SelectTopic("boats".into());
    finish(&mut app, chat(open)).await;
    let before = state(&app).spot().unwrap();
    write(&mut app, before.pane, "Who has oars?").await;
    finish(&mut app, Message::Shortcut(shortcut::Action::ReadChannels)).await;
    assert_eq!(state(&app).spot().as_ref(), Some(&before));
    let draft = state(&app).chat.composer.text(&before.place).text();
    assert_eq!(draft.trim(), "Who has oars?");
    assert!(is_read(&app, ENGINEERING, "Forecast API").await);
}

#[test]
fn a_collapsed_group_shows_what_is_unread_in_it() {
    let mut org = fixture::org();
    org.folders = vec![Folder {
        id: 1,
        name: "Harbor office".into(),
        order: 1,
        is_archived: false,
    }];
    for stream in &mut org.streams[2..4] {
        stream.folder_id = Some(1);
    }
    let mut canard = canard(vec![org]);
    canard.orgs[0].collapse_groups();
    assert!(!shows(&canard, "general") && !shows(&canard, "night crew"));
    let mut message = fixture::message(500, 2, "", fixture::NOW, "ahoy");
    message.stream_id = Some(3);
    let _ = canard.orgs[0].handle_event(Event::Message(message));
    assert!(shows(&canard, "general") && !shows(&canard, "night crew"));
}

/// Saves pictures of unread messages.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
    let (_server, mut canard) = session().await;
    let mut other = fixture::org();
    other.id = org::Id(1);
    other.info.name = "Quarry Lane".into();
    let mut message = fixture::message(500, 2, "", fixture::NOW, "ahoy");
    message.flags = vec!["mentioned".into()];
    let _ = other.handle_event(Event::Message(message));
    let mut third = fixture::org();
    third.id = org::Id(2);
    third.info.name = "Mill Quay".into();
    let message = fixture::message(500, 2, "", fixture::NOW, "ahoy");
    let _ = third.handle_event(Event::Message(message));
    canard.orgs.extend([other, third]);
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    let picture = |name: &str, canard: &Canard, size, pointer| {
        for scale in [1_u8, 2] {
            let (view, active) = (canard.view(), canard.theme());
            let picture = testing::picture(view, size, pointer, &active, f32::from(scale));
            let path = folder.join(format!("{name}-{theme}@{scale}x.png"));
            let (width, height) = (picture.width, picture.height);
            let format = image::ColorType::Rgba8;
            image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
        }
    };
    let save = |name: &str, canard: &Canard, size| picture(name, canard, size, None);
    let size = (1280.0, 900.0);
    let low = (1280.0, 520.0);
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, size).await;
    save("line", &canard, size);
    visit(&mut canard, HELP).await;
    draw(&mut canard, size).await;
    save("forum", &canard, size);
    for (id, words) in [(LATER - 2, "Lovely."), (LATER - 1, ME)] {
        arrive(&mut canard, id, PROJECTS, "Bay in four seasons", words).await;
    }
    visit(&mut canard, PROJECTS).await;
    draw(&mut canard, size).await;
    save("gallery", &canard, size);
    for number in 0..12 {
        arrive(&mut canard, LATER + number, GENERAL, "", "Tide is turning.").await;
    }
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, low).await;
    save("bar", &canard, low);
    picture("bar-hover", &canard, low, Some((640.0, 96.0)));
    picture("read-hover", &canard, low, Some((960.0, 96.0)));
    let _ = canard.update(chat(chat::Message::Detached(true)));
    save("pill", &canard, low);
    save("pill-narrow", &canard, (720.0, 520.0));
    finish(&mut canard, panes(panes::Message::Escape)).await;
    canard.now += 24 * 60 * 60;
    for (id, words) in (LATER + 20..).zip(["Morning! Ferry is on time.", "Good to know."]) {
        arrive(&mut canard, id, GENERAL, "", words).await;
    }
    draw(&mut canard, low).await;
    save("new-day", &canard, low);
    finish(&mut canard, panes(panes::Message::Escape)).await;
    save("day", &canard, low);
    choose(&mut canard, "Mark All Channels as Read");
    save("ask", &canard, low);
}

#[tokio::test]
async fn a_muted_organization_has_counts_and_no_other_marks() {
    let (_server, mut canard) = session().await;
    let everyone = canard.orgs[0].personal();
    assert_eq!(channel(&canard, GENERAL), (true, 1));
    canard.orgs[0].alerts.local.is_muted = true;
    assert_eq!(channel(&canard, GENERAL), (false, 1));
    assert!(!canard.orgs[0].total().is_unread);
    assert_eq!(canard.orgs[0].personal(), everyone);

    arrive(&mut canard, LATER, DESIGN, "colors", ME).await;
    assert_eq!(canard.orgs[0].personal(), everyone + 1);
    // The organization is muted, so a mention of everyone doesn't count.
    let mut message = fixture::message(LATER + 1, 9, "colors", canard.now, "@**all**");
    message.stream_id = Some(DESIGN);
    message.flags = vec!["stream_wildcard_mentioned".into()];
    receive(&mut canard, Signal::Dispatch(Event::Message(message))).await;
    assert_eq!(canard.orgs[0].personal(), everyone + 1);
}

#[tokio::test]
async fn the_line_above_new_messages_has_the_date_when_a_new_day_starts_there() {
    let (_server, mut canard) = session().await;
    finish(&mut canard, Message::Focused(true)).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    finish(&mut canard, panes(panes::Message::Escape)).await;
    finish(&mut canard, Message::Focused(false)).await;
    canard.now += 24 * 60 * 60;
    arrive(&mut canard, LATER, GENERAL, "", "ahoy").await;
    draw(&mut canard, WINDOW).await;
    let height = |canard: &Canard, words: &str| {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.find(words).ok().map(|text| text.bounds().center_y())
    };
    let new = height(&canard, "NEW").unwrap();
    let date = height(&canard, "Today").unwrap();
    assert!((new - date).abs() < 2.0, "{new} and {date}");

    // Without the line, the date is still there.
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert_eq!(height(&canard, "NEW"), None);
    assert!(height(&canard, "Today").is_some());
}

#[tokio::test]
async fn nothing_moves_when_the_plain_date_replaces_the_red_one() {
    use ui::font::typography::Field;

    const LOW: (f32, f32) = (1280.0, 520.0);
    const SIZE: Field = Field::InterfaceSize;

    let (_server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    let usual = canard.appearance.typography.get(SIZE);
    let sizes = [SIZE.min(), usual, SIZE.max()];
    let looks = sizes.map(|size| [(size, false), (size, true)]);
    for ((size, is_compact), id) in looks.into_iter().flatten().zip((LATER..).step_by(10)) {
        canard.appearance.typography.set(SIZE, size);
        canard.appearance.is_compact = is_compact;
        arrive(&mut canard, id, GENERAL, "", "ebb").await;
        finish(&mut canard, panes(panes::Message::Escape)).await;
        canard.now += 24 * 60 * 60;
        for (id, words) in (id + 1..).zip(["flood", "ahoy", "ahoy", "ahoy", "ahoy"]) {
            arrive(&mut canard, id, GENERAL, "", words).await;
        }
        // One window is at the end of the messages, the other is scrolled up.
        let mut windows = [0.0, 2.0].map(|lines| {
            let mut frames = testing::Frames::new(LOW);
            let _ = frames.show(canard.view(), 0.0, "");
            let _ = frames.show(canard.view(), lines, "");
            frames
        });
        let mut places = |canard: &Canard, words: &str| {
            let windows = windows.each_mut();
            windows.map(|frames| frames.find(canard.view(), words))
        };
        let words = ["ebb", "Today", "flood"];
        let before = words.map(|it| places(&canard, it));
        assert!(before.iter().flatten().all(Option::is_some), "{before:?}");
        assert!(places(&canard, "NEW").iter().all(Option::is_some));
        finish(&mut canard, panes(panes::Message::Escape)).await;
        assert_eq!(places(&canard, "NEW"), [None; 2]);
        let after = words.map(|it| places(&canard, it));
        assert_eq!(after, before, "{size} {is_compact}");
    }
}
