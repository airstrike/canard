//! Tests of the setting to show channels as a chat or as posts, against a fake
//! server.

use std::path::PathBuf;

use canard_client::api::message;
use canard_client::event_queue::{Event, Signal};

use super::harness::{draw, finish, receive, session, signed_in, visit};
use super::*;
use crate::panes::chat::{Pane, Place, composer};
use crate::panes::context::{self, Target};
use crate::panes::sidebar::layouts::{Fallback, Layout, View};
use crate::panes::{forum, menu, thread};

const GENERAL: i64 = 2;
const ENGINEERING: i64 = 4;
const HELP: i64 = 6;
const COFFEE: i64 = 17;

const LIST: View = View::Posts(Layout::List);
/// The name of a channel's own chat in the list of posts.
const CHAT: &str = "general chat";

pub fn state(canard: &Canard) -> &Panes {
    canard.orgs[0].panes.as_ref().unwrap()
}

/// Set the view of a channel.
pub async fn choose(canard: &mut Canard, stream_id: i64, view: Option<View>) {
    let arrange = forum::Message::Arrange { stream_id, view };
    finish(canard, panes(panes::Message::Forum(arrange))).await;
}

/// Set the default view for all channels.
async fn choose_all(canard: &mut Canard, common: Fallback) {
    let message = menu::Message::ShowAs(common);
    finish(canard, panes(panes::Message::Menu(message))).await;
}

/// Send a message to a channel as another user, and let the app handle the
/// event.
pub async fn say(canard: &mut Canard, stream_id: i64, topic: &str, words: &str) {
    let client = canard.orgs[0].client.clone();
    let key = format!("fa4e{:028x}", 11);
    let odalys = Client::new(client.base_url(), "odalys@tidepool.test", key.as_str());
    let sent = message::send(&odalys, stream_id, topic, words).await;
    sent.unwrap();
    let sent = message::newest_of_topic(&client, stream_id, topic).await;
    let sent = Event::Message(sent.unwrap().unwrap());
    receive(canard, Signal::Dispatch(sent)).await;
}

/// An app with the chat of a channel open, which has the thread "boats".
async fn boats() -> (fake::Server, Canard) {
    let (server, mut canard) = session().await;
    visit(&mut canard, GENERAL).await;
    say(&mut canard, GENERAL, "boats", "Who has oars?").await;
    (server, canard)
}

/// Click these items one after another, such as a menu item and one of its
/// submenu. Each is the last text with its words.
pub async fn press_on(canard: &mut Canard, items: &[&'static str]) {
    let messages: Vec<_> = {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        for item in items {
            testing::click_last(&mut ui, item);
            testing::wait(&mut ui);
        }
        ui.into_messages().collect()
    };
    for message in messages {
        finish(canard, message).await;
    }
}

pub async fn open_menu(canard: &mut Canard, stream_id: i64) {
    let open = context::Message::Open(Target::Channel(stream_id));
    finish(canard, panes(panes::Message::Context(open))).await;
}

/// The items of the open menu, and of its submenu "View As".
fn items(canard: &Canard) -> Vec<String> {
    let mut ui = testing::view(canard.view(), WINDOW);
    let before = testing::words(&mut ui);
    if !before.iter().any(|it| it == "View As") {
        return Vec::new();
    }
    testing::click_last(&mut ui, "View As");
    testing::wait(&mut ui);
    let all = testing::words(&mut ui);
    let start = all.iter().rposition(|it| it == "Use Organization Default");
    all[start.unwrap()..].to_vec()
}

fn shows_posts(canard: &Canard) -> bool {
    shows(canard, "New Post")
}

fn paste(words: &str) -> text_editor::Action {
    text_editor::Action::Edit(text_editor::Edit::Paste(words.to_owned().into()))
}

pub async fn write(canard: &mut Canard, pane: Pane, words: &str) {
    let typed = chat::Message::Composer(composer::Message::Typed(paste(words)));
    finish(canard, panes(panes::route(pane)(typed))).await;
}

fn draft(canard: &Canard, topic: &str) -> String {
    let place = Place::topic(GENERAL, topic);
    state(canard)
        .chat
        .composer
        .text(&place)
        .text()
        .trim()
        .to_owned()
}

#[tokio::test]
async fn the_menu_of_a_channel_shows_it_as_posts_and_as_a_chat_again() {
    let (_server, mut canard) = boats().await;
    assert!(!shows_posts(&canard));
    open_menu(&mut canard, GENERAL).await;
    press_on(&mut canard, &["View As", "List"]).await;
    assert!(shows_posts(&canard));
    assert!(shows(&canard, "boats"));
    assert!(shows(&canard, CHAT), "its chat is one of the posts");

    open_menu(&mut canard, GENERAL).await;
    press_on(&mut canard, &["View As", "Gallery"]).await;
    let layouts = &state(&canard).sidebar.layouts;
    assert_eq!(layouts.chosen(GENERAL), Some(View::Posts(Layout::Gallery)));
    open_menu(&mut canard, GENERAL).await;
    press_on(&mut canard, &["View As", "Chat"]).await;
    assert!(!shows_posts(&canard));
    assert!(shows(&canard, "started a thread:"));
}

#[tokio::test]
async fn a_menu_offers_only_what_a_channel_can_be() {
    let (_server, mut canard) = session().await;
    for (id, has_topics, has_chat) in [
        (GENERAL, true, true),
        (HELP, true, false),
        (COFFEE, false, false),
    ] {
        visit(&mut canard, id).await;
        open_menu(&mut canard, id).await;
        let items = items(&canard);
        let has = |words: &str| items.iter().any(|it| it == words);
        assert_eq!(has("Gallery"), has_topics, "{id}");
        assert_eq!(has("Unrolled"), has_topics, "{id}");
        assert_eq!(has("Chat"), has_chat, "{id}: {items:?}");
        finish(
            &mut canard,
            panes(panes::Message::Context(context::Message::Close)),
        )
        .await;
    }
}

#[tokio::test]
async fn the_list_of_threads_and_the_posts_link_to_each_other() {
    let (_server, mut canard) = boats().await;
    let list = thread::Message::List(true);
    finish(&mut canard, panes(panes::Message::Threads(list))).await;
    press_on(&mut canard, &[testing::symbol("layout_list")]).await;
    assert!(shows_posts(&canard));
    assert!(!state(&canard).threads.is_listed());
    press_on(&mut canard, &[testing::symbol("message_square")]).await;
    assert!(!shows_posts(&canard));
    // A channel that requires topics has no chat, so there is no button for it.
    visit(&mut canard, HELP).await;
    assert!(shows_posts(&canard));
    let mut ui = testing::view(canard.view(), WINDOW);
    assert!(ui.find(testing::symbol("layout_grid")).is_ok());
    assert!(ui.find(testing::symbol("message_square")).is_err());
}

#[tokio::test]
async fn the_choice_for_all_goes_for_channels_without_one_of_their_own() {
    let (_server, mut canard) = boats().await;
    choose(&mut canard, ENGINEERING, Some(View::Chat)).await;
    let open = context::Message::Open(Target::Organization);
    finish(&mut canard, panes(panes::Message::Context(open))).await;
    press_on(&mut canard, &["View Channels As", "Posts"]).await;
    assert!(shows_posts(&canard), "at once");
    for (id, has_posts) in [(ENGINEERING, false), (HELP, true), (COFFEE, false)] {
        visit(&mut canard, id).await;
        assert_eq!(shows_posts(&canard), has_posts, "{id}");
    }
    visit(&mut canard, ENGINEERING).await;
    open_menu(&mut canard, ENGINEERING).await;
    press_on(&mut canard, &["View As", "Use Organization Default"]).await;
    assert!(shows_posts(&canard));
    choose_all(&mut canard, Fallback::Chats).await;
    assert!(!shows_posts(&canard));
    visit(&mut canard, HELP).await;
    assert!(shows_posts(&canard));
}

#[tokio::test]
async fn the_person_stays_at_their_thread_and_every_draft_is_kept() {
    let (_server, mut canard) = boats().await;
    write(&mut canard, Pane::Main, "for all").await;
    for pane in [Pane::Beside, Pane::Main] {
        let place = Place::topic(GENERAL, "boats");
        let spot = chat::Spot { place, pane };
        let open = if pane == Pane::Main {
            sidebar::Message::SelectTopic {
                stream_id: GENERAL,
                topic: "boats".into(),
            }
        } else {
            sidebar::Message::Split {
                stream_id: GENERAL,
                topic: "boats".into(),
            }
        };
        finish(&mut canard, panes(panes::Message::Sidebar(open))).await;
        write(&mut canard, pane, "oars").await;
        for view in [Some(LIST), Some(View::Chat), Some(LIST), None] {
            choose(&mut canard, GENERAL, view).await;
            assert_eq!(state(&canard).spot().as_ref(), Some(&spot), "{view:?}");
        }
    }
    assert_eq!(draft(&canard, "boats"), "oarsoars");
    assert_eq!(draft(&canard, ""), "for all");

    // In the list of posts, the channel's own chat is a post too. After that,
    // it is shown as the chat again.
    choose(&mut canard, GENERAL, Some(LIST)).await;
    let open = forum::Message::Open("".into());
    finish(&mut canard, panes(panes::Message::Forum(open))).await;
    assert_eq!(state(&canard).chat.topic(Pane::Beside), Some(&"".into()));
    assert!(shows(&canard, "for all"));
    choose(&mut canard, GENERAL, None).await;
    assert_eq!(state(&canard).chat.selected_topic, None);
    assert!(shows(&canard, "for all"));
}

#[tokio::test]
async fn a_new_thread_that_is_being_written_is_a_new_post_and_back() {
    let (_server, mut canard) = boats().await;
    finish(
        &mut canard,
        panes(panes::Message::Threads(thread::Message::Compose)),
    )
    .await;
    for message in [
        forum::Message::Title("Oars".into()),
        forum::Message::Write(paste("Anyone?")),
    ] {
        finish(&mut canard, panes(panes::Message::Forum(message))).await;
    }
    for _ in 0..2 {
        assert!(state(&canard).threads.is_composing());
        choose(&mut canard, GENERAL, Some(LIST)).await;
        assert!(!state(&canard).has_beside());
        assert!(shows(&canard, "Cancel"), "the form of a post");
        choose(&mut canard, GENERAL, None).await;
        assert!(!shows(&canard, "Cancel"));
    }
    let draft = state(&canard).forum.draft(GENERAL).unwrap();
    assert_eq!(draft.title(), "Oars");
    assert_eq!(draft.content().text().trim(), "Anyone?");

    // A search text doesn't become the name of a new thread.
    finish(
        &mut canard,
        panes(panes::Message::Forum(forum::Message::Discard)),
    )
    .await;
    finish(
        &mut canard,
        panes(panes::Message::Threads(thread::Message::Leave)),
    )
    .await;
    choose(&mut canard, GENERAL, Some(LIST)).await;
    let title = forum::Message::Title("boa".into());
    finish(&mut canard, panes(panes::Message::Forum(title))).await;
    choose(&mut canard, GENERAL, None).await;
    assert!(!state(&canard).has_beside());
    assert!(state(&canard).forum.draft(GENERAL).is_none());
}

#[tokio::test]
async fn showing_posts_marks_nothing_as_read() {
    let (_server, mut canard) = boats().await;
    visit(&mut canard, ENGINEERING).await;
    finish(&mut canard, Message::Focused(true)).await;
    say(&mut canard, GENERAL, "", "Lunch is ready.").await;
    let unread = |canard: &Canard| {
        ["", "boats"].map(|name| canard.orgs[0].tally(&Place::topic(GENERAL, name)).is_unread)
    };
    choose(&mut canard, GENERAL, Some(LIST)).await;
    visit(&mut canard, GENERAL).await;
    draw(&mut canard, WINDOW).await;
    assert_eq!(unread(&canard), [true, true]);
    // Both have a row below the channel in the sidebar and a card.
    let mut ui = testing::view(canard.view(), WINDOW);
    let words = testing::words(&mut ui);
    for name in [CHAT, "boats"] {
        assert_eq!(words.iter().filter(|it| *it == name).count(), 2, "{name}");
    }
    drop(ui);
    let list = Some(LIST);
    choose(&mut canard, ENGINEERING, list).await;
    choose_all(&mut canard, Fallback::Posts).await;
    assert_eq!(unread(&canard), [true, true]);
}

#[tokio::test]
async fn a_message_opens_in_the_view_of_its_channel() {
    let (_server, mut canard) = boats().await;
    let chat = Place::topic(GENERAL, "");
    let client = canard.orgs[0].client.clone();
    let newest = message::newest_of_topic(&client, GENERAL, "").await;
    let id = newest.unwrap().unwrap().id;
    let message = panes::Message::GoTo {
        place: chat.clone(),
        id,
    };
    for from in [GENERAL, ENGINEERING] {
        choose(&mut canard, GENERAL, Some(LIST)).await;
        visit(&mut canard, from).await;
        finish(&mut canard, panes(message.clone())).await;
        let main = state(&canard).conversation_in(Pane::Main);
        assert_eq!(main, Some(chat.clone()));
        assert_eq!(
            state(&canard).chat.topic(Pane::Main),
            Some(&"".into()),
            "a post"
        );

        choose(&mut canard, GENERAL, None).await;
        visit(&mut canard, from).await;
        finish(&mut canard, panes(message.clone())).await;
        let main = state(&canard).conversation_in(Pane::Main);
        assert_eq!(main, Some(chat.clone()));
        assert!(state(&canard).chat.is_home(), "the chat");
    }
}

#[tokio::test]
async fn the_chosen_layout_is_there_after_a_restart() {
    let (_server, mut canard) = boats().await;
    choose_all(&mut canard, Fallback::Posts).await;
    choose(&mut canard, ENGINEERING, Some(View::Chat)).await;
    let client = canard.orgs[0].client.clone();
    drop(canard);
    let mut canard = signed_in(&client).await;
    visit(&mut canard, GENERAL).await;
    assert!(shows_posts(&canard));
    visit(&mut canard, ENGINEERING).await;
    assert!(!shows_posts(&canard));

    // The chat was saved while it was shown as a post.
    choose_all(&mut canard, Fallback::Chats).await;
    let place = Place::topic(GENERAL, "");
    let restored = canard.orgs[0].panes.as_mut().unwrap();
    let restored = restored.restore(place.into(), &client);
    for message in testing::finish(restored).await {
        finish(&mut canard, panes(message)).await;
    }
    assert!(state(&canard).chat.is_home());
}

#[tokio::test]
async fn the_switcher_opens_a_channel_in_its_current_layout() {
    let (_server, mut canard) = boats().await;
    choose(&mut canard, GENERAL, Some(LIST)).await;
    let open = sidebar::Message::SelectTopic {
        stream_id: GENERAL,
        topic: "".into(),
    };
    finish(&mut canard, panes(panes::Message::Sidebar(open))).await;
    visit(&mut canard, ENGINEERING).await;
    let found = |canard: &Canard, words: &str| {
        let open = canard.target();
        let mut state = switcher::State::new(&canard.orgs, &canard.visits, open.as_ref());
        let _ = state.update(
            switcher::Message::Find(words.into()),
            &canard.orgs,
            &canard.visits,
            open.as_ref(),
        );
        let view = switcher::view(&state, &canard.orgs, panes::channel::Style::Plain);
        let mut ui = testing::view(view, WINDOW);
        testing::words(&mut ui).iter().any(|it| it == CHAT)
    };
    assert!(found(&canard, "") && found(&canard, CHAT));
    choose(&mut canard, GENERAL, None).await;
    assert!(!found(&canard, "") && !found(&canard, CHAT));
}

/// Saves pictures of the menus with this setting: `PREVIEW=/some/folder cargo
/// test views::previews -- --ignored`.
#[tokio::test]
#[ignore = "draws pictures"]
async fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let (_server, mut canard) = session().await;
    let theme = canard.theme();
    let save = |name: &str, picture: testing::Picture| {
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        let path = folder.join(format!("{name}.png"));
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    visit(&mut canard, ENGINEERING).await;
    draw(&mut canard, WINDOW).await;
    open_menu(&mut canard, ENGINEERING).await;
    let mut ui = testing::view(canard.view(), WINDOW);
    let item = ui.find("View As").unwrap().visible_bounds().unwrap();
    drop(ui);
    let at = item.center();
    let picture = testing::picture_clicked(canard.view(), WINDOW, &[(at.x, at.y)], &theme);
    save("view-menu", picture);
    finish(
        &mut canard,
        panes(panes::Message::Context(context::Message::Close)),
    )
    .await;

    let organization = [(150.0, 52.0)];
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::click(&mut ui, organization[0].0, organization[0].1);
    testing::wait(&mut ui);
    let item = ui
        .find("View Channels As")
        .unwrap()
        .visible_bounds()
        .unwrap();
    drop(ui);
    let points = [organization[0], (item.center().x, item.center().y)];
    let picture = testing::picture_clicked(canard.view(), WINDOW, &points, &theme);
    save("view-organization", picture);

    let list = thread::Message::List(true);
    finish(&mut canard, panes(panes::Message::Threads(list))).await;
    draw(&mut canard, WINDOW).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    save("view-threads", picture);
    visit(&mut canard, GENERAL).await;
    say(&mut canard, GENERAL, "boats", "Who has oars?").await;
    choose(&mut canard, GENERAL, Some(LIST)).await;
    draw(&mut canard, WINDOW).await;
    let picture = testing::picture(canard.view(), WINDOW, None, &theme, 1.0);
    save("view-posts", picture);
}
