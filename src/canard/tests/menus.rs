//! Tests of the context menus and their actions.

use canard_client::event_queue::rights::{Right, Rights};
use canard_client::event_queue::{Event, subscription};
use canard_model::people::People;
use canard_model::topic::Visibility;

use super::*;
use crate::panes::context::{self, Part, Request, Target};
use crate::panes::{activity, search};

/// The rights of a user who is allowed to do everything.
fn rights() -> Rights {
    Rights {
        edit: Right::Granted,
        delete: Right::Granted,
        rename: Right::Granted,
        resolve: Right::Granted,
        ..Rights::default()
    }
}

fn harbor() -> Canard {
    let mut org = fixture::org();
    org.rights = rights();
    canard(vec![org])
}

fn context(message: context::Message) -> Message {
    panes(panes::Message::Context(message))
}

/// Right-click the last text with these words.
fn press_right(canard: &mut Canard, words: &str) {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::click_right(&mut ui, words);
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = canard.update(message);
    }
}

/// Click an item of the open menu, or a button of a dialog.
fn choose_last(canard: &mut Canard, words: &str) {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::click_last(&mut ui, words);
    let messages: Vec<_> = ui.into_messages().collect();
    for message in messages {
        let _ = canard.update(message);
    }
}

fn open(canard: &mut Canard, target: Target) {
    let _ = canard.update(context(context::Message::Open(target)));
}

fn post(id: i64, part: Part) -> Target {
    let pane = chat::Pane::Main;
    Target::Post { id, pane, part }
}

/// The items of the open menu.
fn items(canard: &Canard) -> Vec<String> {
    let org = &canard.orgs[0];
    let panes = org.panes.as_ref().unwrap();
    let groups = context::groups(panes, org, canard.now).unwrap_or_default();
    let menu = ui::component::context::area(
        ui::component::text::body("").into(),
        Some(groups),
        context::Message::Close,
    );
    let mut ui = testing::view(menu, WINDOW);
    let words = testing::words(&mut ui).into_iter();
    // Icons and emoji are characters too, so they are left out.
    let is_item = |words: &String| words.chars().any(|c| c.is_ascii_alphabetic());
    words.filter(is_item).collect()
}

fn draft(canard: &Canard) -> String {
    let panes = canard.orgs[0].panes.as_ref().unwrap();
    let place = panes.conversation_in(panes.chat.pane()).unwrap();
    panes.chat.composer.text(&place).text()
}

/// Saves pictures of the menus and their dialogs.
pub fn previews(folder: &std::path::Path, only: Option<&str>, mut canard: Canard) {
    canard.orgs[0].rights = rights();
    canard.orgs[0].emoji = fixture::emoji();
    let path = |name: &str, scale: u8| folder.join(format!("{name}@{scale}x.png"));
    let is_wanted = |name: &str| only.is_none_or(|only| name.starts_with(only));
    let save = |path: std::path::PathBuf, picture: testing::Picture| {
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let theme = canard.theme();
    let mut opened = harbor();
    opened.orgs[0].emoji = fixture::emoji();
    for (name, target, point) in [
        ("menu-message", post(7, Part::Whole), (560.0, 900.0)),
        ("menu-edge", post(7, Part::Whole), (1190.0, 1170.0)),
        (
            "menu-link",
            post(2, Part::Link("/board".into())),
            (560.0, 240.0),
        ),
        (
            "menu-channel",
            Target::Channel(fixture::OPEN),
            (150.0, 106.0),
        ),
        (
            "menu-topic",
            Target::Topic(chat::Place::topic(fixture::OPEN, "night shift")),
            (150.0, 140.0),
        ),
        ("menu-person", Target::Person(5), (1100.0, 300.0)),
        ("menu-organization", Target::Organization, (36.0, 56.0)),
    ] {
        if !is_wanted(name) {
            continue;
        }
        open(&mut opened, target);
        for scale in [1, 2] {
            let before = canard.view();
            let after = opened.view();
            let factor = f32::from(scale);
            let picture = testing::picture_after(before, after, WINDOW, point, &theme, factor);
            save(path(name, scale), picture);
        }
    }
    // Hovered items, with the menu in the corner of the window.
    open(&mut opened, Target::Channel(fixture::OPEN));
    for (name, y) in [("menu-hover", 133.0), ("menu-danger", 206.0)] {
        if is_wanted(name) {
            let view = [(opened.view(), Some((60.0, y)))];
            save(
                path(name, 1),
                testing::picture_in_turn(view, WINDOW, &theme),
            );
        }
    }
    // The settings, opened while a message is hovered.
    if is_wanted("above") {
        let main = harbor();
        let point = Some((700.0, 940.0));
        let before = main.view();
        let mut later = harbor();
        let _ = later.update(panes(panes::Message::Settings(
            panes::settings::Message::Open,
        )));
        let views = [(before, point), (later.view(), point)];
        let picture = testing::picture_in_turn(views, WINDOW, &theme);
        save(path("above", 1), picture);
    }
    let ask = [
        ("ask-delete", post(7, Part::Whole), "Delete Message"),
        (
            "ask-rename",
            Target::Topic(chat::Place::topic(fixture::OPEN, "night shift")),
            "Edit Thread",
        ),
        ("ask-leave", Target::Channel(4), "Leave Channel"),
        ("ask-edit", post(7, Part::Whole), "Edit Message"),
    ];
    for (name, target, item) in ask {
        open(&mut canard, target);
        choose_last(&mut canard, item);
        for scale in [1, 2] {
            if is_wanted(name) {
                let factor = f32::from(scale);
                let picture = testing::picture(canard.view(), WINDOW, None, &theme, factor);
                save(path(name, scale), picture);
            }
        }
        let _ = canard.update(context(context::Message::Dialog(
            context::dialog::Message::Dismiss,
        )));
    }
}

#[test]
fn everything_has_a_menu_of_its_own() {
    for (words, expected) in [
        ("boat repair", "Copy Channel ID"),
        ("night shift", "Mark as Resolved"),
        ("Noor Haddad", "Copy User ID"),
        ("Harbor Works", "Copy Server Address"),
        ("HW", "Copy Server Address"),
        ("Ferry times change on Monday.", "Copy Message ID"),
        ("Bartholomew Featherstonehaugh-Quill", "Copy User ID"),
    ] {
        let mut canard = harbor();
        press_right(&mut canard, words);
        let mut ui = testing::view(canard.view(), WINDOW);
        assert!(ui.find(expected).is_ok(), "{words}");
    }
}

#[test]
fn only_what_a_person_may_do_is_offered() {
    let mut canard = harbor();
    let has = |canard: &mut Canard, id, item: &str| {
        open(canard, post(id, Part::Whole));
        items(canard).iter().any(|it| it == item)
    };
    // The signed-in user wrote message 7, and another user wrote message 5.
    assert!(has(&mut canard, 7, "Edit Message"));
    assert!(has(&mut canard, 7, "Delete Message"));
    assert!(!has(&mut canard, 5, "Edit Message"));
    assert!(!has(&mut canard, 5, "Delete Message"));
    assert!(has(&mut canard, 5, "Reply"));
    canard.orgs[0].rights.delete_any = true;
    assert!(has(&mut canard, 5, "Delete Message"));
    // The time limit for edits is over.
    canard.orgs[0].rights = rights();
    canard.orgs[0].rights.edit = Right::Within(60);
    canard.orgs[0].rights.delete = Right::Denied;
    assert!(!has(&mut canard, 7, "Edit Message"));
    assert!(!has(&mut canard, 7, "Delete Message"));
    // Messages in an archived channel can't be changed.
    canard.orgs[0].rights = rights();
    canard.orgs[0].streams[0].is_archived = true;
    for item in ["Edit Message", "Delete Message", "Reply", "Add Reaction"] {
        assert!(!has(&mut canard, 7, item), "{item}");
    }
    assert!(has(&mut canard, 7, "Copy Text"));
}

#[test]
fn links_pictures_and_reactions_have_items_of_their_own() {
    let mut canard = harbor();
    open(
        &mut canard,
        post(2, Part::Link("https://harbor.example".into())),
    );
    let link = items(&canard);
    assert!(link.contains(&"Open Link".to_owned()) && link.contains(&"Copy Text".to_owned()));

    let path =
        canard_client::upload::Path::parse("https://harbor.example", "/user_uploads/2/ab/cat.png");
    let selected = gallery::Selection::at([path.unwrap()].into(), 0).unwrap();
    open(&mut canard, post(2, Part::Picture(selected)));
    let picture = items(&canard);
    for item in ["Open Image", "Copy Image", "Save Image", "Copy Image Link"] {
        assert!(picture.contains(&item.to_owned()), "{item}");
    }

    let tada = emoji::Emoji {
        name: "tada".into(),
        code: "1f389".into(),
        kind: emoji::Kind::Unicode,
    };
    open(&mut canard, post(8, Part::Reaction(tada)));
    assert_eq!(
        items(&canard),
        ["Ada Novak and Teo Marchetti", "Remove Reaction"]
    );
}

#[test]
fn open_image_keeps_the_neighbours_of_the_right_clicked_picture() {
    let mut canard = harbor();
    let paths = ["one.png", "two.png"].map(|name| {
        let link = format!("/user_uploads/2/ab/{name}");
        canard_client::upload::Path::parse("https://harbor.example", &link).unwrap()
    });
    let selected = gallery::Selection::at(paths.into(), 1).unwrap();
    open(&mut canard, post(2, Part::Picture(selected)));
    choose_last(&mut canard, "Open Image");
    let gallery = &canard.orgs[0].panes.as_ref().unwrap().gallery;
    let base = ui::component::text::body("behind").into();
    let mut ui = testing::view(gallery.over(base, |message| message), WINDOW);
    testing::wait(&mut ui);
    assert!(ui.find(testing::symbol("chevron_left")).is_ok());
    assert!(ui.find(testing::symbol("chevron_right")).is_err());
}

#[test]
fn a_message_is_edited_in_place_of_what_is_written() {
    let mut canard = harbor();
    let typed = |text: &str| {
        let paste = text_editor::Edit::Paste(std::sync::Arc::new(text.to_owned()));
        let typed = chat::composer::Message::Typed(text_editor::Action::Edit(paste));
        chat(chat::Message::Composer(typed))
    };
    let _ = canard.update(typed("a draft"));
    open(&mut canard, post(7, Part::Whole));
    choose_last(&mut canard, "Edit Message");
    assert!(shows(&canard, "Editing message"));
    assert!(draft(&canard).starts_with("Ordered."));
    let _ = canard.update(typed("!"));
    assert!(draft(&canard).ends_with("anyway.!"));

    // The server refuses the edit, and the text stays.
    let failed = |number| {
        let result = Err(canard_client::error::Error::Api {
            msg: "Too late".into(),
            code: None,
        });
        let saved = chat::composer::Message::EditSaved { number, result };
        chat(chat::Message::Composer(saved))
    };
    let save = || chat(chat::Message::Composer(chat::composer::Message::SaveEdit));
    let _ = canard.update(save());
    let _ = canard.update(failed(1));
    assert!(shows(&canard, "Couldn't save. Too late"));
    assert!(draft(&canard).ends_with("anyway.!"));

    // After the edit is saved, the earlier draft is restored.
    let _ = canard.update(save());
    let saved = chat::composer::Message::EditSaved {
        number: 1,
        result: Ok(()),
    };
    let _ = canard.update(chat(chat::Message::Composer(saved)));
    assert_eq!(draft(&canard), "a draft");
}

#[test]
fn an_edit_ends_with_its_message_and_with_escape() {
    let mut canard = harbor();
    let edit = |canard: &mut Canard| {
        open(canard, post(7, Part::Whole));
        choose_last(canard, "Edit Message");
        assert!(shows(canard, "Editing message"));
    };
    edit(&mut canard);
    let cancel = chat::composer::Message::CancelEdit;
    let _ = canard.update(chat(chat::Message::Composer(cancel)));
    assert!(!shows(&canard, "Editing message"));
    edit(&mut canard);
    let deleted = Event::DeleteMessage {
        message_ids: vec![7],
    };
    let _ = canard.orgs[0].handle_event(deleted);
    assert!(!shows(&canard, "Editing message"));
}

#[test]
fn deleting_asks_first_and_says_what_went_wrong() {
    let mut canard = harbor();
    open(&mut canard, post(7, Part::Whole));
    choose_last(&mut canard, "Delete Message");
    let question = "Are you sure you want to delete this message?";
    assert!(shows(&canard, question));
    choose_last(&mut canard, "Cancel");
    assert!(!shows(&canard, question));

    open(&mut canard, post(7, Part::Whole));
    choose_last(&mut canard, "Delete Message");
    choose_last(&mut canard, "Delete");
    let done = |result| {
        context(context::Message::Done {
            request: Request::Delete(7),
            result,
        })
    };
    let refused = canard_client::error::Error::Api {
        msg: "You are too late".into(),
        code: None,
    };
    let _ = canard.update(done(Err(refused.into())));
    assert!(shows(&canard, "You are too late"));
    choose_last(&mut canard, "Delete");
    let _ = canard.update(done(Ok(None)));
    assert!(!shows(&canard, question));
}

#[test]
fn a_reply_waits_for_an_edit_and_says_so() {
    const WAIT: &str = "Finish your current message first.";

    let mut canard = harbor();
    open(&mut canard, post(7, Part::Whole));
    choose_last(&mut canard, "Edit Message");
    let typed = |letter| {
        let typed = text_editor::Action::Edit(text_editor::Edit::Insert(letter));
        chat(chat::Message::Composer(chat::composer::Message::Typed(
            typed,
        )))
    };
    let _ = canard.update(typed('!'));
    assert!(!shows(&canard, WAIT));
    open(&mut canard, post(2, Part::Whole));
    choose_last(&mut canard, "Reply");
    assert!(draft(&canard).ends_with('!'));
    assert!(shows(&canard, "Editing message") && shows(&canard, WAIT));
    let _ = canard.update(typed('?'));
    assert!(!shows(&canard, WAIT));
}

#[test]
fn an_open_menu_and_a_question_follow_their_topic() {
    let relocation = |from: &str, to: &str| Event::UpdateMessage {
        message_id: 5,
        content: None,
        rendered_content: None,
        topic: Some(to.into()),
        message_ids: vec![10, 11],
        new_stream_id: None,
        stream_id: Some(fixture::OPEN),
        old_topic: Some(from.into()),
        is_whole_topic: true,
    };
    let mut canard = harbor();
    let topic = Target::Topic(chat::Place::topic(fixture::OPEN, "night shift"));
    open(&mut canard, topic);
    let _ = canard.orgs[0].handle_event(relocation("night shift", "late shift"));
    choose_last(&mut canard, "Edit Thread");
    let confirmed = |canard: &Canard| {
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        let mut dialog = panes.context.dialog().unwrap().clone();
        // Without a change, the dialog can't be confirmed.
        assert_eq!(dialog.confirm(), None);
        dialog.rename("early shift".into());
        dialog.confirm().unwrap()
    };
    let expected = |topic: &str| Request::Rename {
        place: chat::Place::topic(fixture::OPEN, topic),
        name: "early shift".into(),
        is_post: false,
    };
    assert_eq!(confirmed(&canard), expected("late shift"));
    let _ = canard.orgs[0].handle_event(relocation("late shift", "dog watch"));
    assert_eq!(confirmed(&canard), expected("dog watch"));
}

#[test]
fn a_topic_gets_a_name_that_is_not_empty_and_not_the_same() {
    let mut canard = harbor();
    let topic = Target::Topic(chat::Place::topic(fixture::OPEN, "night shift"));
    open(&mut canard, topic);
    choose_last(&mut canard, "Edit Thread");
    let asks = |canard: &mut Canard, name: &str| {
        let _ = canard.update(context(context::Message::Dialog(
            context::dialog::Message::Rename(name.into()),
        )));
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        panes.context.dialog().unwrap().clone().confirm()
    };
    assert_eq!(asks(&mut canard, "night shift "), None);
    assert_eq!(asks(&mut canard, "  "), None);
    let expected = Request::Rename {
        place: chat::Place::topic(fixture::OPEN, "night shift"),
        name: "early shift".into(),
        is_post: false,
    };
    assert_eq!(asks(&mut canard, " early shift "), Some(expected));
}

#[test]
fn a_person_is_mentioned_where_one_writes() {
    let mut canard = harbor();
    for expected in ["@**Noor Haddad** ", "@**Noor Haddad** @**Noor Haddad** "] {
        press_right(&mut canard, "Noor Haddad");
        choose_last(&mut canard, "Mention");
        assert_eq!(draft(&canard), expected);
    }
    // If two users have the same name, the mention contains the id.
    canard.orgs[0].users[1].full_name = "Noor Haddad".into();
    open(&mut canard, Target::Person(5));
    choose_last(&mut canard, "Mention");
    assert!(draft(&canard).ends_with("@**Noor Haddad|5** "));
    // A forum that shows its posts has no composer for the mention.
    let select = sidebar::Message::Select(fixture::FORUM);
    let _ = canard.update(panes(panes::Message::Sidebar(select)));
    open(&mut canard, Target::Person(5));
    assert!(!items(&canard).contains(&"Mention".to_owned()));
}

#[test]
fn a_topic_is_muted_and_followed() {
    let mut canard = harbor();
    let place = chat::Place::topic(fixture::OPEN, "night shift");
    open(&mut canard, Target::Topic(place.clone()));
    choose_last(&mut canard, "Mute Thread");
    assert_eq!(canard.orgs[0].chosen(&place), Visibility::Muted);
    let mute = context::Message::Mute(place.clone(), Visibility::Followed);
    let _ = canard.update(context(mute));
    assert_eq!(canard.orgs[0].chosen(&place), Visibility::Followed);
}

#[test]
fn a_thread_or_a_post_opens_beside_its_channel_from_any_place() {
    let recent = sidebar::Message::Activity(activity::View::Recent);
    let feed = sidebar::Message::Activity(activity::View::Feed);
    let direct = sidebar::Message::Direct(People::new([5]));
    let places = [
        sidebar::Message::Select(fixture::OPEN),
        sidebar::Message::Select(fixture::FORUM),
        recent,
        feed,
        direct,
    ];
    let search = search::Message::Open(window::Room::Beside);
    let places = places.map(panes::Message::Sidebar).into_iter();
    let places = places.chain([panes::Message::Search(search)]);
    let mut canard = harbor();
    for message in places {
        for (channel, name) in [
            (fixture::OPEN, "night shift"),
            (fixture::FORUM, "Spare propeller"),
        ] {
            let place = chat::Place::topic(channel, name);
            let beside = chat::Spot {
                place: place.clone(),
                pane: chat::Pane::Beside,
            };
            // It was beside its channel before the user went elsewhere.
            let split = sidebar::Message::Split {
                stream_id: channel,
                topic: name.into(),
            };
            let _ = canard.update(panes(panes::Message::Sidebar(split)));
            open(&mut canard, Target::Topic(place.clone()));
            assert!(items(&canard).contains(&"Open in Full View".to_owned()));
            let _ = canard.update(panes(message.clone()));
            open(&mut canard, Target::Topic(place));
            assert!(!items(&canard).contains(&"Open in Full View".to_owned()));
            choose_last(&mut canard, "Open in Split View");
            let spot = canard.orgs[0].panes.as_ref().unwrap().spot();
            assert_eq!(spot, Some(beside), "after {message:?}");
        }
    }
}

#[test]
fn another_channel_opens_after_the_open_one_was_left() {
    let mut canard = harbor();
    open(&mut canard, Target::Channel(fixture::OPEN));
    choose_last(&mut canard, "Leave Channel");
    assert!(shows(
        &canard,
        "Are you sure you want to leave announcements?"
    ));
    let gone = canard.orgs[0].streams[0].clone();
    let _ = canard.orgs[0].handle_event(Event::Subscription {
        op: subscription::Op::Remove,
        subscriptions: vec![gone],
    });
    assert_eq!(super::place(&canard), Some((fixture::FORUM, None)));
}

#[test]
fn a_star_shows_in_the_menu() {
    let mut canard = harbor();
    for (is_starred, item) in [(true, "Unstar Message"), (false, "Star Message")] {
        let _ = canard.orgs[0].handle_event(Event::Starred {
            message_ids: vec![5],
            is_starred,
        });
        open(&mut canard, post(5, Part::Whole));
        assert!(items(&canard).contains(&item.to_owned()));
    }
}

#[test]
fn selected_words_can_be_copied() {
    let canard = harbor();
    let mut ui = testing::view(canard.view(), WINDOW);
    let bounds = ui
        .find("Ferry times change on Monday.")
        .unwrap()
        .visible_bounds()
        .unwrap();
    let y = bounds.center_y();
    testing::drag(
        &mut ui,
        [
            (bounds.x + 1.0, y),
            (bounds.x + 60.0, y),
            (bounds.x + bounds.width - 1.0, y),
        ],
    );
    testing::click_right(&mut ui, "Ferry times change on Monday.");
    let opened = ui.into_messages().find_map(|message| match message {
        Message::Org {
            msg: org::Message::Panes(panes::Message::Chat(chat::Message::Context(target))),
            ..
        } => Some(target),
        _ => None,
    });
    let Some(Target::Post {
        id: 1,
        part: Part::Selection(words),
        ..
    }) = opened
    else {
        panic!("{opened:?}");
    };
    assert!(words.starts_with("Ferry times"), "{words}");
}

#[test]
fn the_menu_of_another_organization_acts_on_that_one() {
    let mut other = fixture::org();
    other.id = org::Id(1);
    other.account.email = "imke@harbor.example".into();
    other.info.name = "Quarry Lake".into();
    let mut canard = canard(vec![fixture::org(), other]);
    press_right(&mut canard, "QL");
    assert_eq!(canard.active_org, 0);
    choose_last(&mut canard, "Sign Out");
    assert_eq!(canard.active_org, 1);
    assert!(shows(&canard, "Sign out of Quarry Lake?"));
    assert!(shows(&canard, "Signed in as imke@harbor.example"));
    // Without a name, the dialog shows the address.
    canard.orgs[1].info.name.clear();
    assert!(shows(&canard, "Sign out of harbor.example?"));
}

#[test]
fn the_text_is_cut_and_selected_by_its_menu() {
    let mut canard = harbor();
    let _ = canard.update(chat(chat::Message::Composer(
        chat::composer::Message::Typed(text_editor::Action::Edit(text_editor::Edit::Insert('a'))),
    )));
    let menu = Target::Text(chat::Pane::Main);
    open(&mut canard, menu.clone());
    assert_eq!(items(&canard), ["Paste", "Select All"]);
    choose_last(&mut canard, "Select All");
    open(&mut canard, menu);
    choose_last(&mut canard, "Cut");
    assert_eq!(draft(&canard), "");
}
