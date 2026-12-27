//! Back and Forward across the places shown in one window.

use canard_model::people::People;

use super::harness::{finish, pair, session, visit};
use super::views::{press_on, say, state, write};
use super::*;
use crate::panes::activity::View;
use crate::panes::chat::{Pane, Place};
use crate::panes::context;

const GENERAL: i64 = 2;

#[test]
fn the_window_buttons_skip_repeats_and_a_new_visit_replaces_forward() {
    let mut app = canard(vec![fixture::org()]);
    let start = state(&app).spot().unwrap();
    let back = testing::symbol("chevron_left");
    let forward = testing::symbol("chevron_right");
    press(&mut app, back);
    assert_eq!(state(&app).spot(), Some(start.clone()));

    press(&mut app, "general");
    let general = state(&app).spot().unwrap();
    assert_ne!(general, start);
    press(&mut app, "general");
    press(&mut app, back);
    assert_eq!(state(&app).spot(), Some(start.clone()));
    press(&mut app, forward);
    press(&mut app, forward);
    assert_eq!(state(&app).spot(), Some(general));

    press(&mut app, back);
    press(&mut app, "Recent");
    press(&mut app, forward);
    assert_eq!(state(&app).sidebar.activity, Some(View::Recent));
    press(&mut app, back);
    assert_eq!(state(&app).spot(), Some(start));
}

#[test]
fn dialogs_block_navigation_and_hidden_destinations_are_skipped() {
    let mut app = canard(vec![fixture::org()]);
    let start = state(&app).spot();
    press(&mut app, "Recent");
    press(&mut app, "Feed");

    let open = context::Message::Open(context::Target::Sidebar);
    let _ = app.update(panes(panes::Message::Context(open)));
    assert!(matches!(app.navigation(), (None, None)));
    let _ = app.update(Message::Back);
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    let _ = app.update(panes(panes::Message::Context(context::Message::Close)));

    let _ = app.update(settings(settings::Message::Open));
    assert!(matches!(app.navigation(), (None, None)));
    let _ = app.update(Message::Back);
    assert!(state(&app).settings.is_open());
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    let _ = app.update(settings(settings::Message::Close));
    let hide = sidebar::Message::Hide(View::Recent, true);
    let _ = app.update(panes(panes::Message::Sidebar(hide)));
    let _ = app.update(Message::Back);
    assert_eq!(state(&app).spot(), start);

    let switch = || Message::Shortcut(shortcut::Action::Switch);
    let _ = app.update(switch());
    let _ = app.update(Message::Forward);
    assert!(app.switcher.is_some());
    assert_eq!(state(&app).spot(), start);
    let _ = app.update(switch());
    let _ = app.update(Message::Forward);
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
}

#[tokio::test]
async fn back_restores_both_views_of_a_topic_and_its_unsent_draft() {
    let (_server, mut app) = session().await;
    visit(&mut app, GENERAL).await;
    say(&mut app, GENERAL, "boats", "Who has oars?").await;
    let channel = state(&app).spot();
    finish(&mut app, chat(chat::Message::SelectTopic("boats".into()))).await;
    write(&mut app, Pane::Beside, "I have two").await;
    let open = sidebar::Message::SelectTopic {
        stream_id: GENERAL,
        topic: "boats".into(),
    };
    finish(&mut app, panes(panes::Message::Sidebar(open))).await;
    press_on(&mut app, &["Recent"]).await;
    press_on(&mut app, &["Feed"]).await;
    finish(&mut app, Message::Back).await;
    assert_eq!(state(&app).sidebar.activity, Some(View::Recent));

    // An incoming message behind Recent must not replace the forward visit.
    say(&mut app, GENERAL, "boats", "Found them!").await;
    finish(&mut app, Message::Forward).await;
    assert_eq!(state(&app).sidebar.activity, Some(View::Feed));
    finish(&mut app, Message::Back).await;
    for pane in [Pane::Main, Pane::Beside] {
        finish(&mut app, Message::Back).await;
        let spot = state(&app).spot().unwrap();
        assert_eq!(spot.pane, pane);
        assert_eq!(spot.place, Place::topic(GENERAL, "boats"));
        let draft = state(&app).chat.composer.text(&spot.place).text();
        assert_eq!(draft.trim(), "I have two");
    }
    finish(&mut app, Message::Back).await;
    assert_eq!(state(&app).spot(), channel);
}

#[tokio::test]
async fn the_same_history_includes_people_and_a_dm_in_another_organization() {
    let (_servers, mut app) = pair().await;
    visit(&mut app, GENERAL).await;
    let channel = state(&app).spot();
    finish(&mut app, Message::Home(home::Message::People)).await;
    let dm = home::Conversation {
        org: app.orgs[1].id,
        people: People::new([8, 51]),
    };
    let open = home::Message::Open(dm.clone());
    finish(&mut app, Message::Home(open)).await;
    finish(&mut app, Message::SelectOrg(1)).await;
    finish(&mut app, Message::Back).await;
    assert_eq!(app.home.shown(), Some(&dm));
    assert_eq!(app.active(), 1);
    finish(&mut app, Message::Back).await;
    assert!(app.home.is_people());
    finish(&mut app, Message::Back).await;
    assert!(!app.home.is_shown());
    assert_eq!(app.active_org, 0);
    assert_eq!(state(&app).spot(), channel);

    finish(&mut app, Message::Forward).await;
    assert!(app.home.is_people());
    finish(&mut app, Message::Forward).await;
    assert_eq!(app.home.shown(), Some(&dm));
    finish(&mut app, Message::Forward).await;
    assert!(!app.home.is_shown());
    assert_eq!(app.active_org, 1);

    finish(&mut app, Message::SelectOrg(0)).await;
    app.sign_out(dm.org);
    finish(&mut app, Message::Back).await;
    assert!(app.home.is_people());
}
