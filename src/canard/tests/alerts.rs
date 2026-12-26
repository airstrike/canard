//! Tests of the notification settings in the menus.

use canard_client::event_queue::setting::Name;

use super::*;
use crate::org::alerts::Level;
use crate::panes::context::{self, Target};

/// The default settings on a current server.
fn settings() -> [(Name, bool); 5] {
    [
        (Name::AllMessages, false),
        (Name::Personal, true),
        (Name::FollowedTopics, true),
        (Name::MentionsOfAll, true),
        (Name::MobilePush, true),
    ]
}

fn harbor() -> Canard {
    let mut org = fixture::org();
    org.alerts.reset(settings().into_iter().collect());
    canard(vec![org])
}

/// Open the menu of the button with the icon `first`, and click these items one
/// after another.
fn pick(canard: &mut Canard, first: &'static str, items: &[&'static str]) {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click(testing::symbol(first)).unwrap();
    testing::wait(&mut ui);
    for item in items {
        testing::click_last(&mut ui, item);
        testing::wait(&mut ui);
    }
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = canard.update(message);
    }
}

/// The texts in the window after the same clicks.
fn listed(canard: &Canard, first: &'static str, items: &[&'static str]) -> Vec<String> {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click(testing::symbol(first)).unwrap();
    testing::wait(&mut ui);
    for item in items {
        testing::click_last(&mut ui, item);
        testing::wait(&mut ui);
    }
    testing::words(&mut ui)
}

const SETTINGS: &str = "Notification Settings";

#[test]
fn the_menu_of_the_organization_chooses_what_it_notifies_of() {
    let mut canard = harbor();
    let alerts = |canard: &Canard| {
        let alerts = &canard.orgs[0].alerts;
        (alerts.level(), alerts.get(Name::MentionsOfAll))
    };
    for (item, level) in [
        ("All Messages", Level::All),
        ("Nothing", Level::Nothing),
        ("Only @mentions", Level::Mentions),
    ] {
        pick(&mut canard, "chevron_down", &[SETTINGS, item]);
        assert_eq!(alerts(&canard), (Some(level), Some(true)), "{item}");
    }
    pick(&mut canard, "chevron_down", &[SETTINGS, "Suppress @all"]);
    assert_eq!(alerts(&canard).1, Some(false));
    let push = "Mobile Push Notifications";
    pick(&mut canard, "chevron_down", &[SETTINGS, push]);
    assert_eq!(canard.orgs[0].alerts.get(Name::MobilePush), Some(false));

    pick(&mut canard, "chevron_down", &["Mute Organization"]);
    assert!(canard.orgs[0].alerts.local.is_muted);
    pick(&mut canard, "chevron_down", &["Unmute Organization"]);
    assert!(!canard.orgs[0].alerts.local.is_muted);
}

#[test]
fn an_older_server_has_fewer_items() {
    let mut canard = harbor();
    let menu = |canard: &Canard, items: &[&'static str]| listed(canard, "chevron_down", items);
    let has = |words: &[String], item: &str| words.iter().any(|it| it == item);
    assert!(has(&menu(&canard, &[SETTINGS]), "Suppress @all"));

    let few = [(Name::AllMessages, true)];
    canard.orgs[0].alerts.reset(few.into_iter().collect());
    let words = menu(&canard, &[SETTINGS]);
    assert!(has(&words, "All Messages") && !has(&words, "Suppress @all"));
    assert!(!has(&words, "Mobile Push Notifications"));

    canard.orgs[0].alerts.reset(Default::default());
    let words = menu(&canard, &[]);
    assert!(!has(&words, SETTINGS));
    // These items don't need a setting on the server.
    assert!(has(&words, "Mute Organization") && has(&words, "Hide Muted Channels"));
}

#[test]
fn the_bell_offers_what_can_be_chosen_for_the_open_channel_or_topic() {
    let mut canard = harbor();
    let level = |canard: &Canard| {
        let org = &canard.orgs[0];
        let stream = org.streams.iter().find(|it| it.id == fixture::OPEN);
        org.alerts.level_of(stream.unwrap())
    };
    let select = sidebar::Message::Select(fixture::OPEN);
    let _ = canard.update(panes(panes::Message::Sidebar(select)));
    for (item, expected) in [
        ("All Messages", Some(Level::All)),
        ("Nothing", Some(Level::Nothing)),
        ("Use Organization Default", None),
    ] {
        pick(&mut canard, "bell", &[item]);
        assert_eq!(level(&canard), expected, "{item}");
    }
    let is_muted = |canard: &Canard| {
        let place = canard.orgs[0].panes.as_ref().unwrap().place().unwrap();
        canard.orgs[0].is_muted(&place)
    };
    pick(&mut canard, "bell", &["Mute Channel"]);
    assert!(is_muted(&canard));
    pick(&mut canard, "bell_off", &["Unmute Channel"]);
    assert!(!is_muted(&canard));

    let select = sidebar::Message::SelectTopic {
        stream_id: fixture::OPEN,
        topic: "night shift".into(),
    };
    let _ = canard.update(panes(panes::Message::Sidebar(select)));
    pick(&mut canard, "bell", &["Mute Thread"]);
    assert!(is_muted(&canard));
    pick(&mut canard, "bell_off", &["Unmute Thread"]);
    assert!(!is_muted(&canard));
}

#[test]
fn a_channel_shows_its_current_notification_level() {
    let mut canard = harbor();
    let org = &canard.orgs[0];
    let open = context::Message::Open(Target::Channel(fixture::OPEN));
    let of_menu = |org: &org::Org| {
        let mut panes = Panes::new("https://harbor.example");
        panes.context.open(Target::Channel(fixture::OPEN));
        let groups = context::groups(&panes, org, 0).unwrap();
        let body = ui::component::text::body("").into();
        let close = context::Message::Close;
        let menu = ui::component::context::area(body, Some(groups), close);
        let mut ui = testing::view(menu, WINDOW);
        testing::words(&mut ui)
    };
    let has = |words: &[String], item: &str| words.iter().any(|it| it == item);
    assert!(has(&of_menu(org), "Only @mentions"));
    let _ = canard.update(panes(panes::Message::Context(open)));
    let mut ui = testing::view(canard.view(), WINDOW);
    for item in [SETTINGS, "All Messages"] {
        testing::click_last(&mut ui, item);
        testing::wait(&mut ui);
    }
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = canard.update(message);
    }
    assert!(has(&of_menu(&canard.orgs[0]), "All Messages"));
}

/// Saves pictures of the menus: `PREVIEW=/some/folder THEME=dark cargo test
/// alerts::previews -- --ignored`.
#[test]
#[ignore = "draws pictures"]
fn previews() {
    let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let name = std::env::var("THEME").unwrap();
    let mut canard = harbor();
    let theme = Theme::from(&ui::theme::scheme::find(&name).unwrap());
    let save = |file: &str, canard: &Canard, points: &[(f32, f32)]| {
        let picture = testing::picture_clicked(canard.view(), WINDOW, points, &theme);
        let path = folder.join(format!("{file}-{name}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    save("organization", &canard, &[(150.0, 52.0), (150.0, 172.0)]);
    let bell = testing::view(canard.view(), WINDOW).find(testing::symbol("bell"));
    let bell = bell.unwrap().visible_bounds().unwrap().center();
    save("bell", &canard, &[(bell.x, bell.y)]);
    let _ = canard.update(panes(panes::Message::Context(context::Message::Open(
        Target::Channel(fixture::OPEN),
    ))));
    save("channel", &canard, &[]);
    canard.orgs[0].alerts.local.is_muted = true;
    let _ = canard.update(panes(panes::Message::Context(context::Message::Close)));
    save("muted", &canard, &[]);
}
