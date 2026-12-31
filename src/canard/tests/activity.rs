//! Navigation from Recent and Feed to conversations.

use canard_client::api::message;
use canard_client::event_queue::{Event, Signal, subscription};
use canard_model::people::People;

use super::harness::{finish, receive, session, visit};
use super::views::{press_on, say, state, write};
use super::*;
use crate::panes::activity::{self, View};
use crate::panes::chat::{Pane, Place};
use crate::panes::context::{self, Target};
use crate::panes::profile;

const GENERAL: i64 = 2;

fn hide(view: View) -> Message {
    panes(panes::Message::Sidebar(sidebar::Message::Hide(view, true)))
}

fn filter(words: &str) -> Message {
    panes(panes::Message::Activity(activity::Message::Filter(
        words.into(),
    )))
}

/// Click a summary in Recent or a message in Feed. Summaries can start with
/// the sender's name.
fn click_result(app: &Canard, content: &str) -> Message {
    let mut ui = testing::view(app.view(), WINDOW);
    testing::wait(&mut ui);
    let words = testing::words(&mut ui);
    let label = words.iter().find(|word| word.contains(content)).unwrap();
    let bounds = ui.find(label.as_str()).unwrap().bounds();
    testing::click(&mut ui, bounds.x + 12.0, bounds.center_y());
    destination(ui)
}

fn click_heading(app: &Canard, label: &str, size: (f32, f32)) -> Message {
    let mut ui = testing::view(app.view(), size);
    testing::wait(&mut ui);
    // The filtered activity row follows the sidebar's channel of the same name.
    testing::click_last(&mut ui, label);
    destination(ui)
}

fn destination(ui: testing::View<'_, Message>) -> Message {
    let mut clicks = ui.into_messages().filter(|message| {
        matches!(
            message,
            Message::Org {
                msg: org::Message::Panes(panes::Message::Activity(
                    activity::Message::Open { .. } | activity::Message::Link(_)
                )),
                ..
            }
        )
    });
    let click = clicks.next().expect("a result or a link opens");
    assert!(clicks.next().is_none(), "only one destination opens");
    click
}

fn assert_opens(click: &Message, expected: Place, jump: Option<i64>) {
    let Message::Org {
        msg: org::Message::Panes(panes::Message::Activity(activity::Message::Open { place, id })),
        ..
    } = click
    else {
        panic!("expected a conversation to open");
    };
    assert_eq!(place, &expected);
    assert_eq!(*id, jump);
}

#[tokio::test]
async fn channel_and_topic_names_open_separate_destinations_in_recent_and_feed() {
    let (_server, mut app) = session().await;
    let words = "Check the blue pennant";
    let id = message::send(&app.orgs[0].client, GENERAL, "skiffs", words)
        .await
        .unwrap();

    for (view, compact, size, jump) in [
        ("Recent", false, WINDOW, None),
        ("Feed", true, (720.0, 680.0), Some(id)),
    ] {
        app.appearance.update(appearance::Message::Compact(compact));
        press_on(&mut app, &[view]).await;
        finish(&mut app, filter(words)).await;
        let channel = click_heading(&app, "general", size);
        assert_opens(&channel, Place::Channel(GENERAL), None);
        finish(&mut app, channel).await;
        assert_eq!(state(&app).place(), Some(Place::Channel(GENERAL)));

        press_on(&mut app, &[view]).await;
        let topic = click_heading(&app, "skiffs", size);
        assert_opens(&topic, Place::topic(GENERAL, "skiffs"), jump);
        finish(&mut app, topic).await;
        assert_eq!(state(&app).place(), Some(Place::topic(GENERAL, "skiffs")));
        assert!(state(&app).chat.message(id).is_some());
    }
}

#[tokio::test]
async fn hiding_the_active_view_restores_the_same_pane_and_draft() {
    let (_server, mut app) = session().await;
    visit(&mut app, GENERAL).await;
    say(&mut app, GENERAL, "boats", "Ready to go?").await;
    let open = chat::Message::SelectTopic("boats".into());
    finish(&mut app, chat(open)).await;
    write(&mut app, Pane::Beside, "Just a minute").await;
    let spot = state(&app).spot().unwrap();
    assert_eq!(spot.pane, Pane::Beside);

    for (label, view) in [("Recent", View::Recent), ("Feed", View::Feed)] {
        press_on(&mut app, &[label]).await;
        let panes = state(&app);
        assert_eq!(panes.sidebar.activity, Some(view));
        assert!(panes.sidebar.selected.is_none());
        assert!(app.place().is_none());
        assert_eq!(panes.channel_spot().as_ref(), Some(&spot));
        assert_eq!(app.visits.place(&app.orgs[0].account), Some(&spot));
    }
    finish(&mut app, hide(View::Recent)).await;
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    finish(&mut app, hide(View::Feed)).await;
    let panes = state(&app);
    assert_eq!(panes.sidebar.activity, None);
    assert_eq!(panes.spot().as_ref(), Some(&spot));
    let text = panes.chat.composer.text(&spot.place).text();
    assert_eq!(text.trim(), "Just a minute");
}

/// A member of the organization in `fixture`, who has not written anything.
const NOOR: &str = "Noor Haddad";

#[test]
fn recent_and_feed_share_the_member_list_with_the_channel_and_keep_its_topic_open() {
    let mut app = canard(vec![fixture::org()]);
    let _ = app.update(chat(chat::Message::SelectTopic("night shift".into())));
    let spot = state(&app).spot();
    assert_eq!(state(&app).chat.pane(), Pane::Beside);
    assert!(!shows(&app, NOOR), "the topic is in the place of the list");

    press(&mut app, "Recent");
    assert!(shows(&app, NOOR));
    press(&mut app, testing::symbol("users"));
    assert!(!shows(&app, NOOR));
    press(&mut app, "Feed");
    assert!(!shows(&app, NOOR));
    press(&mut app, testing::symbol("users"));
    assert!(shows(&app, NOOR));
    press(&mut app, testing::symbol("users"));

    for view in [View::Recent, View::Feed] {
        let _ = app.update(hide(view));
    }
    assert_eq!(state(&app).sidebar.activity, None);
    assert_eq!(state(&app).spot(), spot, "the topic is still beside");
    let leave = panes::header::Message::LeaveBeside;
    let _ = app.update(panes(panes::Message::Header(leave)));
    assert!(!shows(&app, NOOR), "the list was hidden in Feed");
}

#[test]
fn members_over_recent_open_profiles_and_menus_and_escape_leaves_the_filter_alone() {
    const NARROW: (f32, f32) = (900.0, 700.0);
    let run = |app: &mut Canard, act: &dyn Fn(&mut testing::View<'_, Message>)| {
        let mut ui = testing::view(app.view(), NARROW);
        act(&mut ui);
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
        let mut ui = testing::view(app.view(), NARROW);
        let is_filtered = ui.find(testing::symbol("x")).is_ok();
        (ui.find(NOOR).is_ok(), is_filtered)
    };
    let mut app = canard(vec![fixture::org()]);
    press(&mut app, "Recent");
    let _ = app.update(filter("boats"));
    let users = testing::symbol("users");
    let toggled = run(&mut app, &|ui| drop(ui.click(users).unwrap()));
    assert_eq!(toggled, (true, true));

    let mut ui = testing::view(app.view(), NARROW);
    ui.click(NOOR).unwrap();
    testing::click_right(&mut ui, NOOR);
    let sent: Vec<_> = ui
        .into_messages()
        .filter_map(|message| match message {
            Message::Org {
                msg: org::Message::Panes(message),
                ..
            } => Some(message),
            _ => None,
        })
        .collect();
    assert!(sent.iter().any(|it| matches!(
        it,
        panes::Message::Profile(profile::Message::Open { id: 5, .. })
    )));
    assert!(sent.iter().any(|it| matches!(
        it,
        panes::Message::Context(context::Message::Open(Target::Person(5)))
    )));

    let escape = |ui: &mut testing::View<'_, Message>| {
        let _ = ui.tap_key(keyboard::key::Named::Escape);
    };
    assert_eq!(run(&mut app, &escape), (false, true));
    assert_eq!(run(&mut app, &escape), (false, false));
}

#[test]
fn losing_the_covered_channel_keeps_recent_open_until_hidden() {
    for all in [false, true] {
        let mut app = canard(vec![fixture::org()]);
        press(&mut app, "Recent");
        let org = &mut app.orgs[0];
        let subscriptions = if all {
            org.streams.clone()
        } else {
            vec![org.streams[0].clone()]
        };
        let _ = org.handle_event(Event::Subscription {
            op: subscription::Op::Remove,
            subscriptions,
        });
        assert_eq!(state(&app).sidebar.activity, Some(View::Recent));
        assert!(state(&app).sidebar.selected.is_none());
        let _ = app.update(hide(View::Recent));
        assert_eq!(state(&app).sidebar.activity, None);
        assert_eq!(
            state(&app).sidebar.channel(),
            (!all).then_some(fixture::FORUM)
        );
    }
}

#[tokio::test]
async fn recent_opens_a_topic_and_feed_jumps_to_the_exact_message() {
    let (_server, mut app) = session().await;
    let client = app.orgs[0].client.clone();
    let words = "Bring the red buoy";
    let id = message::send(&client, GENERAL, "skiffs", words)
        .await
        .unwrap();
    let topic = Place::topic(GENERAL, "skiffs");
    press_on(&mut app, &["Recent"]).await;
    let click = click_result(&app, words);
    finish(&mut app, click).await;
    assert_eq!(state(&app).place().as_ref(), Some(&topic));
    assert!(state(&app).sidebar.activity.is_none());
    assert!(!app.home.is_shown());
    assert!(state(&app).chat.message(id).is_some());

    press_on(&mut app, &["Feed"]).await;
    finish(&mut app, filter("skiffs")).await;
    let click = click_result(&app, words);
    let _ = app.update(click);
    assert_eq!(state(&app).place(), Some(topic));
    assert_eq!(state(&app).chat.marked(), Some(id));
}

#[tokio::test]
async fn a_link_in_a_feed_message_opens_its_destination_instead_of_the_post() {
    let (_server, mut app) = session().await;
    let client = app.orgs[0].client.clone();
    let link = format!(
        "{}/#narrow/channel/2-general/topic/rigging",
        client.base_url()
    );
    let words = format!("[See the rigging plan]({link})");
    message::send(&client, GENERAL, "boats", &words)
        .await
        .unwrap();
    press_on(&mut app, &["Feed"]).await;
    finish(&mut app, filter("rigging plan")).await;
    let click = click_result(&app, "See the rigging plan");
    assert!(app.orgs[0].destination(&link).is_some());
    finish(&mut app, click).await;
    assert_eq!(state(&app).place(), Some(Place::topic(GENERAL, "rigging")));
}

#[tokio::test]
async fn server_activity_requests_only_channel_messages_before_paging() {
    let (_server, client) = fixture::server().await;
    let channel = message::send(&client, GENERAL, "skiffs", "Bring the paddles")
        .await
        .unwrap();
    for people in [People::new([8, 9]), People::new([8, 9, 10])] {
        message::send_direct(&client, &people, "Meet me by the crane")
            .await
            .unwrap();
    }

    // Inspect the server response before the history's local checks. A direct
    // message taking a place on this page would push out an older topic.
    let mut activity = activity::State::default();
    let task = activity.enter(View::Recent, &client);
    let Some(activity::Message::Loaded { page: Ok(page), .. }) = testing::first(task).await else {
        panic!("the first page loads");
    };
    assert_eq!(page.messages.last().unwrap().id, channel);
    assert!(
        page.messages
            .iter()
            .all(|message| message.stream_id.is_some())
    );
}

#[tokio::test]
async fn a_direct_link_in_feed_uses_home_and_returning_keeps_feed() {
    let (_server, mut app) = session().await;
    let before = state(&app).spot();
    let people = People::new([8, 9]);
    let words = "Meet me by the crane";
    let client = app.orgs[0].client.clone();
    message::send_direct(&client, &people, words).await.unwrap();
    let link = format!(
        "[Ask Ines to confirm]({}/#narrow/dm/8,9-dm)",
        client.base_url()
    );
    message::send(&client, GENERAL, "boats", &link)
        .await
        .unwrap();
    press_on(&mut app, &["Feed"]).await;
    assert!(!shows(&app, words));
    finish(&mut app, filter("to confirm")).await;
    let click = click_result(&app, "Ask Ines to confirm");
    finish(&mut app, click).await;
    assert_eq!(app.home.shown().unwrap().people, people);
    assert_eq!(state(&app).sidebar.people(), Some(&people));
    assert_eq!(state(&app).sidebar.activity, None);
    assert!(shows(&app, words));

    finish(&mut app, Message::SelectOrg(0)).await;
    assert!(!app.home.is_shown());
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    assert_eq!(state(&app).channel_spot(), before);
    finish(&mut app, hide(View::Feed)).await;
    assert_eq!(state(&app).spot(), before);
}

#[tokio::test]
async fn browsing_activity_receives_changes_without_reading_the_covered_chat() {
    let (_server, mut app) = session().await;
    visit(&mut app, GENERAL).await;
    press_on(&mut app, &["Recent"]).await;
    finish(&mut app, Message::Focused(true)).await;
    let words = "The dock is open again";
    say(&mut app, GENERAL, "", words).await;
    let id = app.orgs[0].newest.unwrap();
    assert!(app.orgs[0].unread.has(&Place::topic(GENERAL, ""), id));
    assert_opens(&click_result(&app, words), Place::topic(GENERAL, ""), None);
    press_on(&mut app, &["Feed"]).await;
    finish(&mut app, Message::Shortcut(shortcut::Action::Search)).await;
    assert!(!state(&app).search.is_shown(window::Room::Over));
    finish(&mut app, filter("dock is open")).await;
    assert!(shows(&app, words));
    let mut ui = testing::view(app.view(), WINDOW);
    ui.tap_key(keyboard::key::Named::Escape);
    let escaped: Vec<_> = ui.into_messages().collect();
    for message in escaped {
        finish(&mut app, message).await;
    }
    assert!(shows(&app, "Filter messages"));
    finish(&mut app, Message::Shortcut(shortcut::Action::Read)).await;
    assert!(app.orgs[0].unread.is_unread(id));
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));

    let deleted = Event::DeleteMessage {
        message_ids: vec![id],
    };
    receive(&mut app, Signal::Dispatch(deleted)).await;
    assert!(!shows(&app, words));
    visit(&mut app, GENERAL).await;
    assert_eq!(state(&app).sidebar.activity, None);
    assert_eq!(state(&app).sidebar.channel(), Some(GENERAL));
}

#[tokio::test]
async fn reconnect_loads_missing_messages_without_leaving_the_selected_view() {
    let (_server, mut app) = session().await;
    press_on(&mut app, &["Feed"]).await;
    let before = state(&app).channel_spot();
    let client = app.orgs[0].client.clone();
    let words = "Sails ready for pickup";
    message::send(&client, GENERAL, "sailmaker", words)
        .await
        .unwrap();
    let connected = testing::first(start_event_queue(&client, app.orgs[0].id)).await;
    finish(&mut app, connected.unwrap()).await;
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    assert_eq!(state(&app).channel_spot(), before);
    finish(&mut app, filter("sailmaker")).await;
    assert!(shows(&app, words));
}
