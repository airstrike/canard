//! Tests of the keyboard shortcuts for navigation and for the open
//! conversation.

use ui::component::switcher::Step;
use ui::runtime::event::Status;
use ui::runtime::keyboard::Modifiers;
use ui::runtime::keyboard::key::Named;

use super::harness::*;
use super::*;

fn press(action: shortcut::Action) -> Message {
    Message::Shortcut(action)
}

/// The names of the channels in the sidebar, in the same order.
fn channels(canard: &Canard) -> Vec<String> {
    let org = &canard.orgs[0];
    let mut names = Vec::new();
    let mut ids = Vec::new();
    let mut state = sidebar::State::new();
    state.collapsed = org.panes.as_ref().unwrap().sidebar.collapsed.clone();
    let next = |state: &sidebar::State| sidebar::next(state, org, None, Step::Down, false);
    while let Some(id) = next(&state).and_then(|place| place.stream_id()) {
        if ids.contains(&id) {
            break;
        }
        ids.push(id);
        state.selected = Some(chat::Base::Channel(id));
        let stream = org.streams.iter().find(|it| it.id == id).unwrap();
        names.push(stream.name.clone());
    }
    names
}

fn open_channel(canard: &Canard) -> i64 {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    panes.sidebar.channel().unwrap()
}

fn named(canard: &Canard, name: &str) -> i64 {
    let mut streams = canard.orgs[0].streams.iter();
    streams.find(|it| it.name == name).unwrap().id
}

#[tokio::test]
async fn the_arrows_go_through_the_channels_as_they_are_listed() {
    let (_server, mut canard) = session().await;
    let names = channels(&canard);
    let mut ui = testing::view(canard.view(), (1200.0, 2400.0));
    let words = testing::words(&mut ui);
    drop(ui);
    // The names appear in the window in the same order.
    let mut shown = words.iter();
    for name in &names {
        assert!(shown.any(|it| it == name), "{name} in {words:?}");
    }
    let first = named(&canard, &names[0]);
    visit(&mut canard, first).await;
    finish(&mut canard, press(shortcut::Action::Go(Step::Down))).await;
    assert_eq!(open_channel(&canard), named(&canard, &names[1]));
    finish(&mut canard, press(shortcut::Action::Go(Step::Up))).await;
    finish(&mut canard, press(shortcut::Action::Go(Step::Up))).await;
    let last = names.last().unwrap();
    assert_eq!(open_channel(&canard), named(&canard, last));

    finish(&mut canard, press(shortcut::Action::GoUnread(Step::Down))).await;
    let id = open_channel(&canard);
    let is_unread = |canard: &Canard, id| {
        let tally = canard.orgs[0].tally(&chat::Place::channel(id));
        tally != org::unread::Tally::default()
    };
    assert!(is_unread(&canard, id));
}

#[tokio::test]
async fn the_arrows_go_through_the_conversations_in_their_place() {
    let (_servers, mut canard) = pair().await;
    finish(&mut canard, Message::Home(home::Message::People)).await;
    finish(&mut canard, press(shortcut::Action::Go(Step::Down))).await;
    let first = canard.home.shown().cloned().unwrap();
    finish(&mut canard, press(shortcut::Action::Go(Step::Down))).await;
    let second = canard.home.shown().cloned().unwrap();
    assert_ne!(first, second);
    finish(&mut canard, press(shortcut::Action::Go(Step::Up))).await;
    assert_eq!(canard.home.shown(), Some(&first));
}

#[tokio::test]
async fn a_number_opens_the_organization_in_that_position() {
    let (_servers, mut canard) = pair().await;
    finish(&mut canard, Message::Home(home::Message::Enter)).await;
    finish(&mut canard, press(shortcut::Action::Organization(2))).await;
    assert!(canard.active_org == 1 && !canard.home.is_shown());
    // There is no organization with this number.
    finish(&mut canard, press(shortcut::Action::Organization(9))).await;
    assert_eq!(canard.active_org, 1);
    finish(&mut canard, press(shortcut::Action::Organization(1))).await;
    assert_eq!(canard.active_org, 0);
}

#[tokio::test]
async fn the_direct_messages_open_from_an_organization_and_stay_open() {
    let (_servers, mut canard) = pair().await;
    finish(&mut canard, press(shortcut::Action::Organization(2))).await;
    assert!(!canard.home.is_shown());
    finish(&mut canard, press(shortcut::Action::Direct)).await;
    assert!(canard.home.is_shown());

    finish(&mut canard, press(shortcut::Action::Go(Step::Down))).await;
    let open = canard.home.shown().cloned();
    assert!(open.is_some());
    finish(&mut canard, press(shortcut::Action::Direct)).await;
    assert_eq!(canard.home.shown().cloned(), open);
}

#[tokio::test]
async fn organization_shortcuts_do_nothing_before_anyone_signs_in() {
    let mut canard = canard(Vec::new());
    canard.screen = Screen::Auth(auth::Auth::new());
    for action in [
        shortcut::Action::Direct,
        shortcut::Action::Organization(1),
        shortcut::Action::ReadChannels,
    ] {
        finish(&mut canard, press(action)).await;
        assert!(matches!(canard.screen, Screen::Auth(_)));
        assert!(!canard.home.is_shown());
    }
}

#[tokio::test]
async fn nothing_happens_below_a_dialog() {
    let (_servers, mut canard) = pair().await;
    let before = canard.target();
    finish(&mut canard, press(shortcut::Action::Switch)).await;
    finish(&mut canard, press(shortcut::Action::Go(Step::Down))).await;
    finish(&mut canard, press(shortcut::Action::Organization(2))).await;
    assert_eq!(canard.target(), before);
    finish(&mut canard, press(shortcut::Action::Switch)).await;
    finish(&mut canard, Message::Menu(menubar::Message::Settings)).await;
    finish(&mut canard, press(shortcut::Action::Organization(2))).await;
    assert_eq!(canard.target(), before);
}

#[tokio::test]
async fn the_field_to_search_in_is_there_in_any_window() {
    for width in [1300.0, 800.0] {
        let (_server, mut canard) = session().await;
        finish(&mut canard, press(shortcut::Action::Search)).await;
        let mut ui = testing::view(canard.view(), (width, 700.0));
        let hint = "Search Tidepool Workshop";
        assert!(ui.find(hint).is_ok(), "{width}");
    }
}

fn settings_of(canard: &Canard) -> &settings::State {
    &canard.orgs[0].panes.as_ref().unwrap().settings
}

#[test]
fn the_sections_of_the_settings_wrap_around_in_both_directions() {
    use settings::Section::*;

    let mut canard = canard(vec![fixture::org()]);
    let _ = canard.update(settings(settings::Message::Open));
    for (step, titles) in [
        (
            Step::Down,
            [App, Notifications, Previews, Theme, Fonts, About, Account],
        ),
        (
            Step::Up,
            [About, Fonts, Theme, Previews, Notifications, App, Account],
        ),
    ] {
        for section in titles {
            let _ = canard.update(press(shortcut::Action::Section(step)));
            assert_eq!(settings_of(&canard).section, Some(section));
        }
    }
}

#[test]
fn only_sections_that_match_the_search_are_reached() {
    use settings::Section::*;

    let mut canard = canard(vec![fixture::org()]);
    let _ = canard.update(settings(settings::Message::Open));
    let search = |words: &str| settings(settings::Message::Search(words.into()));
    let next = |canard: &mut Canard| {
        let _ = canard.update(press(shortcut::Action::Section(Step::Down)));
        settings_of(canard).section
    };
    let _ = canard.update(search("previews"));
    assert_eq!(next(&mut canard), None, "there is no other match");
    // Two sections match. The first one is shown, though none was selected.
    let _ = canard.update(search("privacy"));
    assert_eq!(next(&mut canard), Some(Previews));
    assert_eq!(next(&mut canard), Some(Notifications));
    assert_eq!(next(&mut canard), Some(Previews));
    let _ = canard.update(search("appearance"));
    assert_eq!(next(&mut canard), Some(Fonts));
    assert_eq!(next(&mut canard), Some(Theme));
    let _ = canard.update(search("general"));
    for section in [App, Notifications, Previews, Account] {
        assert_eq!(next(&mut canard), Some(section));
    }
    let _ = canard.update(search("zebra"));
    let before = settings_of(&canard).section;
    assert_eq!(next(&mut canard), before);
    let _ = canard.update(search(""));
    let _ = canard.update(settings(settings::Message::Select(About)));
    assert_eq!(next(&mut canard), Some(Account));
}

#[test]
fn the_section_stays_while_the_settings_are_closed_or_covered() {
    let mut canard = canard(vec![fixture::org()]);
    let next = || press(shortcut::Action::Section(Step::Down));
    let before = canard.target();
    let _ = canard.update(next());
    assert_eq!(settings_of(&canard).section, None);
    assert!(!settings_of(&canard).is_open() && canard.target() == before);

    let _ = canard.update(settings(settings::Message::Open));
    for cover in [shortcut::Action::Switch, shortcut::Action::List] {
        let _ = canard.update(press(cover));
        let _ = canard.update(next());
        assert_eq!(settings_of(&canard).section, None, "{cover:?}");
        let _ = canard.update(press(cover));
    }
    let _ = canard.update(next());
    let app = Some(settings::Section::App);
    assert_eq!(settings_of(&canard).section, app);
    canard.orgs[0]
        .panes
        .as_mut()
        .unwrap()
        .settings
        .ask_sign_out();
    let _ = canard.update(next());
    assert_eq!(settings_of(&canard).section, app);
}

/// Press a key while the composer has the focus.
async fn type_key(canard: &mut Canard, key: ui::runtime::event::Event) {
    let name = chat::Pane::Main.text();
    let mut frames = testing::Frames::new((1300.0, 900.0));
    frames.run(|| canard.view(), composer::focus(name)).await;
    assert!(frames.is_focused(canard.view(), name));
    for message in frames.send(canard.view(), [key]) {
        finish(canard, message).await;
    }
}

#[tokio::test]
async fn typing_goes_on_at_the_cursor_after_pasting_and_previewing_pictures() {
    let (_server, mut canard) = session().await;
    let channel = named(&canard, "design");
    visit(&mut canard, channel).await;
    let place = chat::Place::topic(channel, "");
    finish(&mut canard, panes(panes::Message::Visit(place.clone()))).await;
    draw(&mut canard, WINDOW).await;
    let mut frames = testing::Frames::new(WINDOW);
    let name = chat::Pane::Main.text();
    frames.run(|| canard.view(), composer::focus(name)).await;
    assert!(frames.is_focused(canard.view(), name));
    let letter = |letter| testing::press(Modifiers::empty(), letter);
    let left = testing::press_named(Modifiers::empty(), Named::ArrowLeft);
    for key in [letter('a'), letter('b'), left] {
        for message in frames.send(canard.view(), [key]) {
            finish(&mut canard, message).await;
        }
    }
    let pasted = chat::composer::Message::ImagePasted {
        place: place.clone(),
        image: testing::bitmap(),
    };
    let paste = chat(chat::Message::Composer(pasted));
    finish(&mut canard, paste.clone()).await;
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    assert_eq!(panes.chat.composer.draft(&place).attachments.len(), 1);
    for message in frames.send(canard.view(), [letter('x')]) {
        finish(&mut canard, message).await;
    }
    assert_eq!(written(&canard), "axb");

    finish(&mut canard, paste).await;
    let mut point = frames.find(canard.view(), "paste-1.png").unwrap().center();
    point.y -= 80.0; // The thumbnail sits above its filename.
    for message in frames.send_at(canard.view(), testing::left_click(), point) {
        let task = canard.update(message);
        frames.run(|| canard.view(), task).await;
    }
    let opened = |app: &Canard| app.orgs[0].panes.as_ref().unwrap().gallery.is_open();
    assert!(opened(&canard));
    assert!(!frames.is_focused(canard.view(), name));
    for key in [Named::ArrowLeft, Named::Escape] {
        let key = testing::press_named(Modifiers::empty(), key);
        for message in frames.send(canard.view(), [key]) {
            let task = canard.update(message);
            frames.run(|| canard.view(), task).await;
        }
    }
    assert!(!opened(&canard));
    frames.send(canard.view(), []);
    assert!(frames.is_focused(canard.view(), name));
    for message in frames.send(canard.view(), [letter('y')]) {
        finish(&mut canard, message).await;
    }
    assert_eq!(written(&canard), "axyb");
}

fn written(canard: &Canard) -> String {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    let place = panes.conversation_in(panes.chat.pane()).unwrap();
    panes.chat.composer.text(&place).text().trim().to_owned()
}

fn is_editing(canard: &Canard) -> bool {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    let place = panes.conversation_in(panes.chat.pane()).unwrap();
    panes.chat.composer.is_editing(&place)
}

#[tokio::test]
async fn up_edits_the_last_message_of_ones_own_if_nothing_is_written() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let channel = named(&canard, "design");
    for words in ["the first", "the second"] {
        let sent = canard_client::api::message::send(&client, channel, "", words);
        sent.await.unwrap();
    }
    visit(&mut canard, channel).await;
    draw(&mut canard, (1300.0, 900.0)).await;
    let up = || testing::press_named(Modifiers::empty(), Named::ArrowUp);

    type_key(&mut canard, testing::press(Modifiers::empty(), 'h')).await;
    type_key(&mut canard, up()).await;
    assert!(!is_editing(&canard) && written(&canard) == "h");
    let erase = testing::press_named(Modifiers::empty(), Named::Backspace);
    type_key(&mut canard, erase).await;
    type_key(&mut canard, up()).await;
    assert!(is_editing(&canard));
    assert_eq!(written(&canard), "the second");
}

#[tokio::test]
async fn up_does_nothing_where_the_message_can_not_be_edited() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let channel = named(&canard, "design");
    let sent = canard_client::api::message::send(&client, channel, "", "ahoy");
    sent.await.unwrap();
    visit(&mut canard, channel).await;
    // Much later, the message can't be edited any more.
    canard.now += 10 * 365 * 86_400;
    canard.orgs[0].rights.edit = event_queue::rights::Right::Within(600);
    let up = testing::press_named(Modifiers::empty(), Named::ArrowUp);
    type_key(&mut canard, up).await;
    assert!(!is_editing(&canard));
}

#[tokio::test]
async fn escape_marks_the_open_place_as_read_once_nothing_is_left_to_close() {
    let (_server, mut canard) = session().await;
    let unread = |canard: &Canard, id| {
        let place = chat::Place::channel(id);
        canard.orgs[0].tally(&place) != org::unread::Tally::default()
    };
    let escape = || press(shortcut::Action::Read);
    let channel = named(&canard, "releases");
    visit(&mut canard, channel).await;
    assert!(unread(&canard, channel));

    finish(&mut canard, press(shortcut::Action::Search)).await;
    finish(&mut canard, escape()).await;
    assert!(unread(&canard, channel));

    finish(&mut canard, chat(answer())).await;
    assert!(is_answering(&canard, chat::Pane::Main));
    finish(&mut canard, escape()).await;
    assert!(!is_answering(&canard, chat::Pane::Main));
    assert!(unread(&canard, channel));

    finish(&mut canard, escape()).await;
    assert!(!unread(&canard, channel));
}

/// Whether the draft in a pane is a reply.
fn is_answering(canard: &Canard, pane: chat::Pane) -> bool {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    let place = panes
        .chat
        .place_in(pane, panes.sidebar.selected.as_ref().unwrap());
    panes.chat.composer.draft(&place).reply.is_some()
}

fn answer() -> chat::Message {
    chat::Message::StartReply(chat::composer::Reply {
        message_id: 1,
        sender: "Ines".into(),
        content: "ahoy".into(),
        ..Default::default()
    })
}

#[tokio::test]
async fn escape_in_the_message_cancels_the_answer_before_anything_else() {
    let (_server, mut canard) = session().await;
    let channel = named(&canard, "releases");
    visit(&mut canard, channel).await;
    let place = chat::Place::channel(channel);
    let before = canard.orgs[0].tally(&place);
    finish(&mut canard, chat(answer())).await;
    draw(&mut canard, (1300.0, 900.0)).await;
    let escape = testing::press_named(Modifiers::empty(), Named::Escape);
    type_key(&mut canard, escape).await;
    assert!(!is_answering(&canard, chat::Pane::Main));
    assert_eq!(canard.orgs[0].tally(&place), before);
}

#[tokio::test]
async fn escape_cancels_an_edit_and_leaves_the_rest_unread() {
    let (_server, mut canard) = session().await;
    let client = canard.orgs[0].client.clone();
    let channel = named(&canard, "design");
    let sent = canard_client::api::message::send(&client, channel, "", "ahoy");
    sent.await.unwrap();
    visit(&mut canard, channel).await;
    let place = chat::Place::channel(channel);
    let before = canard.orgs[0].tally(&place);
    let up = testing::press_named(Modifiers::empty(), Named::ArrowUp);
    type_key(&mut canard, up).await;
    assert!(is_editing(&canard));
    finish(&mut canard, press(shortcut::Action::Read)).await;
    assert!(!is_editing(&canard));
    assert_eq!(canard.orgs[0].tally(&place), before);
}

#[tokio::test]
async fn escape_beside_the_channel_cancels_the_answer_and_then_leaves_the_topic() {
    let (_server, mut canard) = session().await;
    let channel = named(&canard, "general");
    visit(&mut canard, channel).await;
    let select = chat::Message::SelectTopic("lunch".into());
    finish(&mut canard, chat(select)).await;
    let pane = |canard: &Canard| canard.orgs[0].panes.as_ref().unwrap().chat.pane();
    assert_eq!(pane(&canard), chat::Pane::Beside);
    finish(&mut canard, panes(panes::Message::Beside(answer()))).await;
    assert!(is_answering(&canard, chat::Pane::Beside));
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert!(!is_answering(&canard, chat::Pane::Beside));
    assert_eq!(pane(&canard), chat::Pane::Beside);
    finish(&mut canard, panes(panes::Message::Escape)).await;
    assert_eq!(pane(&canard), chat::Pane::Main);
}

/// The keys that the composer doesn't handle, so that they work as shortcuts of
/// the window.
#[tokio::test]
async fn the_composer_does_not_use_escape_and_the_arrows_with_alt() {
    let (_server, mut canard) = session().await;
    let channel = named(&canard, "general");
    visit(&mut canard, channel).await;
    draw(&mut canard, (1300.0, 900.0)).await;
    let mut ui = testing::view(canard.view(), (1300.0, 900.0));
    let mut press = |modifiers, name| {
        let status = ui.simulate([testing::press_named(modifiers, name)]);
        status[0]
    };
    let none = Modifiers::empty();
    // The composer handles Up only if it has the focus and is empty.
    assert_eq!(press(none, Named::ArrowUp), Status::Ignored);
    testing::click(&mut ui, 700.0, 860.0);
    let mut press = |modifiers, name| {
        let status = ui.simulate([testing::press_named(modifiers, name)]);
        status[0]
    };
    for modifiers in [Modifiers::ALT, Modifiers::ALT | Modifiers::SHIFT] {
        assert_eq!(press(modifiers, Named::ArrowUp), Status::Ignored);
        assert_eq!(press(modifiers, Named::ArrowDown), Status::Ignored);
    }
    assert_eq!(press(none, Named::ArrowUp), Status::Captured);
    assert_eq!(press(none, Named::Escape), Status::Ignored);
    assert_eq!(press(Modifiers::SHIFT, Named::Escape), Status::Ignored);

    drop(ui);
    // Shortcuts don't type their letter into the composer.
    let mut ui = testing::view(canard.view(), (1300.0, 900.0));
    testing::click(&mut ui, 700.0, 860.0);
    for letter in ['k', 'f', '1', '/'] {
        ui.simulate([testing::press(Modifiers::COMMAND, letter)]);
    }
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        finish(&mut canard, message).await;
    }
    assert_eq!(written(&canard), "");
}

#[tokio::test]
async fn the_arrows_scroll_the_sidebar_to_a_channel_out_of_sight() {
    let (_server, mut canard) = session().await;
    let names = channels(&canard);
    let first = named(&canard, &names[0]);
    visit(&mut canard, first).await;
    let mut frames = testing::Frames::new((1200.0, 400.0));
    let shown = |canard: &Canard, frames: &mut testing::Frames, name: &str| {
        frames.find(canard.view(), name).is_some()
    };
    let last = names.last().unwrap();
    assert!(!shown(&canard, &mut frames, last));
    let up = canard.update(press(shortcut::Action::Go(Step::Up)));
    for message in frames.run(|| canard.view(), up).await {
        finish(&mut canard, message).await;
    }
    assert_eq!(open_channel(&canard), named(&canard, last));
    assert!(!shown(&canard, &mut frames, &names[1]));
}
