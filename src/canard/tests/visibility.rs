//! Right-click targets and saved visibility in the channel sidebar.

use ui::theme;

use super::*;
use crate::panes::context;

const ITEMS: [&str; 3] = ["Hide Muted Channels", "Hide Recent", "Hide Feed"];

fn right_click(app: &mut Canard, x: f32, y: f32) {
    let mut ui = testing::view(app.view(), WINDOW);
    testing::click_right_at(&mut ui, x, y);
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = app.update(message);
    }
}

fn background(app: &mut Canard, checked: usize) {
    right_click(app, theme::RAIL + 80.0, WINDOW.1 - 140.0);
    let mut ui = testing::view(app.view(), WINDOW);
    for item in ITEMS {
        assert!(ui.find(item).is_ok(), "{item}");
    }
    let words = testing::words(&mut ui);
    let checks = words
        .iter()
        .filter(|word| *word == testing::symbol("check"));
    assert_eq!(checks.count(), checked);
}

#[test]
fn the_sidebar_menu_restores_both_rows_and_shares_the_organization_mute_setting() {
    let mut org = fixture::org();
    org.streams[2].is_muted = true;
    let account = org.account.clone();
    let mut app = canard(vec![org]);
    let open = place(&app);
    for (row, item, other) in [
        ("Recent", "Hide Recent", "Hide Feed"),
        ("Feed", "Hide Feed", "Hide Recent"),
    ] {
        let mut ui = testing::view(app.view(), WINDOW);
        let button = ui.find(row).unwrap().bounds().center();
        drop(ui);
        right_click(&mut app, button.x, button.y);
        assert!(shows(&app, item));
        assert!(!shows(&app, other));
        assert!(!shows(&app, "Hide Muted Channels"));
        press(&mut app, item);
        assert!(!shows(&app, row));
        assert_eq!(place(&app), open);
    }
    background(&mut app, 2);
    press(&mut app, "Hide Muted Channels");
    assert!(!shows(&app, "general"));
    let saved = org::Org::new(org::Id(0), account).panes.unwrap().sidebar;
    assert!(saved.hides_recent && saved.hides_feed && saved.hides_muted);
    choose(&mut app, "Hide Muted Channels");
    assert!(shows(&app, "general"));
    background(&mut app, 2);
    press(&mut app, "Hide Recent");
    assert!(shows(&app, "Recent") && !shows(&app, "Feed"));
    background(&mut app, 1);
    press(&mut app, "Hide Feed");
    assert!(shows(&app, "Recent") && shows(&app, "Feed"));
}

#[test]
fn the_sidebar_menu_works_even_when_it_has_no_rows() {
    let mut org = fixture::org();
    org.streams.clear();
    let sidebar = &mut org.panes.as_mut().unwrap().sidebar;
    sidebar.selected = None;
    sidebar.hides_recent = true;
    sidebar.hides_feed = true;
    let mut app = canard(vec![org]);
    background(&mut app, 2);
    press(&mut app, "Hide Feed");
    assert!(shows(&app, "Feed"));
}

#[test]
fn margins_and_group_spacing_get_the_background_menu_but_buttons_keep_their_own() {
    let mut org = fixture::org();
    org.streams[0].is_pinned = true;
    let mut app = canard(vec![org]);
    let mut ui = testing::view(app.view(), WINDOW);
    let recent = ui.find("Recent").unwrap().bounds();
    let feed = ui.find("Feed").unwrap().bounds();
    let group = ui.find("Pinned").unwrap().bounds();
    let channel = ui.find("general").unwrap().bounds();
    let topic = ui.find("night shift").unwrap().bounds();
    drop(ui);

    let x = theme::RAIL + 65.0;
    let margin = theme::RAIL + 4.0;
    for (x, y) in [
        (x, recent.center_y() - theme::ROW / 2.0 - 4.0),
        (margin, recent.center_y()),
        (x, (recent.center_y() + feed.center_y()) / 2.0),
        (x, feed.center_y() + theme::ROW / 2.0 + 5.0),
        (margin, group.center_y()),
        (margin, channel.center_y()),
    ] {
        right_click(&mut app, x, y);
        for item in ITEMS {
            assert!(shows(&app, item), "{item} missing at {x}, {y}");
        }
        let _ = app.update(panes(panes::Message::Context(context::Message::Close)));
    }
    for (row, item) in [
        (group, "Collapse"),
        (channel, "Copy Channel ID"),
        (topic, "Open in Split View"),
    ] {
        right_click(&mut app, x, row.center_y());
        assert!(shows(&app, item), "{item}");
        assert!(!shows(&app, "Hide Recent"));
        let _ = app.update(panes(panes::Message::Context(context::Message::Close)));
    }
}

#[test]
fn a_scrolled_list_still_opens_the_background_menu_in_its_margin() {
    use ui::font::typography::Field;

    let mut org = fixture::org();
    for id in 10..50 {
        org.streams
            .push(fixture::channel(id, &format!("channel {id}"), ""));
    }
    let mut app = canard(vec![org]);
    app.appearance.typography.set(Field::InterfaceSize, 18.0);
    let size = (720.0, 520.0);
    let mut ui = testing::view(app.view(), size);
    for row in ["Recent", "Feed"] {
        let bounds = ui.find(row).unwrap().visible_bounds().unwrap();
        assert!(bounds.x + bounds.width <= theme::RAIL + theme::SIDEBAR);
    }
    testing::hover(&mut ui, theme::RAIL + 45.0, 200.0);
    testing::scroll(&mut ui, -25.0);
    testing::wait(&mut ui);
    let recent = ui.find("Recent").ok().and_then(|row| row.visible_bounds());
    assert!(recent.is_none());
    testing::click_right_at(&mut ui, theme::RAIL + 4.0, 200.0);
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = app.update(message);
    }
    let mut ui = testing::view(app.view(), size);
    for item in ITEMS {
        ui.find(item).unwrap().visible_bounds().unwrap();
    }
}
