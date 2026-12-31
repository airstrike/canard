use canard_model::linkifier::Linkifier;
use canard_model::message;
use canard_model::people::People;
use canard_model::topic::Visibility;
use ui::testing;

use super::*;
use crate::fixture::{self, NOW, OPEN};

fn channel(id: i64, topic: &str, words: &str) -> message::Message {
    fixture::message(id, 2, topic, NOW + id, words)
}

fn page(request: u64, messages: Vec<message::Message>) -> Message {
    Message::Loaded {
        request,
        page: Ok(Page {
            messages,
            ..Page::default()
        }),
    }
}

#[test]
fn recent_groups_topics_by_channel_and_name() {
    let other = message::Message {
        stream_id: Some(2),
        ..channel(2, "Rigging", "Different channel")
    };
    let mut history = history::State::default();
    let first = history.extend(
        vec![
            channel(1, "Rigging", "Same channel"),
            other,
            fixture::message(3, 3, "rigging", NOW + 3, "Same topic"),
        ],
        &[],
    );
    let order = || history.recent.iter().map(|it| it.last).collect::<Vec<_>>();
    assert_eq!(first, Some(1));
    assert_eq!(order(), [3, 2]);
    assert_eq!(history.recent[0].authors, [3, 2]);
    assert_eq!(history.messages.len(), 3);
    history.follow(
        &Event::DeleteMessage {
            message_ids: vec![3],
        },
        false,
    );
    assert_eq!(history.recent.last().unwrap().last, 1);
    assert_eq!(history.recent.last().unwrap().authors, [2]);
}

#[test]
fn pages_and_live_events_keep_direct_messages_out_of_both_indexes_and_the_cursor() {
    let client = fixture::nowhere();
    let mut state = State::default();
    let _ = state.enter(View::Recent, &client);
    let direct = |id| fixture::direct(id, 2, &[1, 2], NOW + id, "Private");
    let group = |id| fixture::direct(id, 3, &[1, 2, 3], NOW + id, "Group");
    state.follow(&Event::Message(direct(5)));
    let messages = vec![direct(1), group(2), channel(3, "Crew", "Public"), direct(4)];
    let _ = state.update(page(1, messages), &client);
    let _ = state.enter(View::Feed, &client);
    state.follow(&Event::Message(group(6)));
    assert_eq!(state.oldest, Some(3));
    assert_eq!(state.history.messages.len(), 1);
    assert_eq!(state.history.recent.len(), 1);
    assert_eq!(state.history.recent[0].last, 3);
}

#[test]
fn events_during_a_fetch_take_precedence_over_the_page() {
    let client = fixture::nowhere();
    let mut state = State::default();
    let _ = state.enter(View::Recent, &client);
    let _ = state.enter(View::Feed, &client);
    assert_eq!(state.asked, 1);

    state.follow(&Event::Message(channel(4, "Crew", "Live")));
    state.follow(&Event::DeleteMessage {
        message_ids: vec![3],
    });
    state.follow(&Event::UpdateMessage {
        message_id: 2,
        message_ids: vec![2],
        stream_id: Some(OPEN),
        new_stream_id: Some(3),
        topic: Some("Shipyard".into()),
        old_topic: Some("Dock".into()),
        is_whole_topic: true,
        content: Some("Changed".into()),
        rendered_content: None,
    });
    state.follow(&Event::Message(channel(
        5,
        "Dock",
        "New topic with the same name",
    )));
    let loaded = page(
        1,
        vec![
            channel(1, "Dock", "First"),
            channel(2, "Dock", "Before"),
            channel(3, "Dock", "Deleted"),
            channel(4, "Crew", "Stale duplicate"),
        ],
    );
    let _ = state.update(loaded, &client);
    assert_eq!(
        state.history.messages.keys().copied().collect::<Vec<_>>(),
        [1, 2, 4, 5]
    );
    assert_eq!(state.history.messages[&4].text.summary, "Live");
    assert_eq!(state.history.messages[&2].text.words, "changed");
    assert_eq!(state.history.messages[&1].text.summary, "First");
    for id in [1, 2] {
        assert_eq!(
            state.history.messages[&id].place,
            Place::topic(3, "Shipyard")
        );
    }
    assert_eq!(state.history.messages[&5].place, Place::topic(OPEN, "Dock"));
    assert_eq!(state.history.recent.len(), 3);
    assert_eq!(state.load, Load::More);
    assert!(state.pending.is_empty());
}

#[test]
fn retries_preserve_the_cursor_and_reconnect_rejects_stale_pages() {
    let client = fixture::nowhere();
    let mut state = State::default();
    let _ = state.enter(View::Feed, &client);
    let _ = state.update(page(1, vec![channel(9, "Crew", "New")]), &client);
    let _ = state.update(Message::More, &client);
    let _ = state.update(
        Message::Loaded {
            request: 2,
            page: Err(Error::Slow),
        },
        &client,
    );
    assert_eq!(state.load, Load::Failed);
    assert_eq!(state.oldest, Some(9));
    let _ = state.update(Message::More, &client);
    let _ = state.update(
        page(
            3,
            vec![channel(5, "Deck", "Old"), channel(9, "Crew", "New")],
        ),
        &client,
    );
    assert_eq!(state.history.messages.len(), 2);
    assert_eq!(state.oldest, Some(5));

    let _ = state.update(Message::More, &client);
    let _ = state.resume(&client);
    let _ = state.update(page(4, vec![channel(1, "Stale", "Removed")]), &client);
    assert_eq!(state.load, Load::Loading(5));
    assert!(state.history.messages.is_empty());
    let _ = state.update(page(5, vec![]), &client);
    assert_eq!(state.load, Load::Done);
    assert_eq!(state.oldest, None);
}

#[test]
fn activity_honors_current_subscriptions_and_muting_with_topic_exceptions() {
    let shows = |org: &Org, place: &Place| source(org, channel::Style::Plain, place).is_some();
    let mut org = fixture::org();
    let dock = Place::topic(OPEN, "Dock");
    let boat = Place::topic(OPEN, "Boat");
    org.receive_mute(&dock, Visibility::Muted);
    assert!(!shows(&org, &dock));
    assert!(shows(&org, &boat));

    org.receive_mute(&Place::Channel(OPEN), Visibility::Muted);
    org.receive_mute(&dock, Visibility::Unmuted);
    assert!(shows(&org, &dock));
    assert!(!shows(&org, &boat));

    org.streams.retain(|it| it.id != OPEN);
    assert!(!shows(&org, &dock));
    assert!(!shows(&org, &Place::Direct(People::new([2, 3]))));
    assert!(!shows(&org, &Place::Direct(People::new([1, 3]))));
}

#[test]
fn messages_in_feed_get_links_when_the_linkifiers_arrive() {
    let org = fixture::org();
    let mut state = State::default();
    let _ = state.enter(View::Feed, &org.client);
    let _ = state.update(page(1, vec![channel(1, "Crew", "#12")]), &org.client);
    let pressed = |state: &State| {
        let mut ui = panel(state, &org, true);
        let place = ui.find("#12").unwrap().bounds();
        testing::click(&mut ui, place.x + 4.0, place.center_y());
        ui.into_messages().find_map(|message| match message {
            Message::Link(url) => Some(url),
            _ => None,
        })
    };
    assert_eq!(pressed(&state), None);
    let numbers = linkifier::List::new(vec![Linkifier {
        pattern: r"#(?P<id>\d+)".into(),
        template: "https://a.example/{id}".into(),
    }]);
    state.reread(&Arc::default(), &Arc::new(numbers));
    assert_eq!(pressed(&state), Some("https://a.example/12".into()));
}

fn visible(state: &State, org: &Org) -> String {
    testing::words(&mut panel(state, org, true)).join(" ")
}

fn panel<'a>(state: &'a State, org: &'a Org, is_compact: bool) -> testing::View<'a, Message> {
    let mut ui = testing::view(content(state, org, is_compact), SIZE);
    testing::wait(&mut ui);
    ui
}

const SIZE: (f32, f32) = (640., 560.);

fn content<'a>(state: &'a State, org: &'a Org, is_compact: bool) -> Element<'a, Message> {
    let settings = Settings {
        theme: &testing::theme(),
        palette: &testing::palette(),
        names: Default::default(),
        channels: Default::default(),
        is_compact,
        hides_timestamps: true,
        now: NOW,
        several: false,
        previews: false,
    };
    view(state, state.active.unwrap(), org, settings)
}

#[test]
fn recent_filters_do_not_hide_feed_messages_or_mark_them_read() {
    let mut org = fixture::org();
    let mut state = State::default();
    let _ = state.enter(View::Recent, &org.client);
    let crew = channel(1, "Crew", "Red sail");
    org.unread.receive(&crew, org.me(), false);
    let messages = vec![crew, channel(2, "Dock", "Blue sail")];
    let _ = state.update(page(1, messages), &org.client);
    assert!(visible(&state, &org).contains("Blue sail"));
    let _ = state.update(Message::Unread(true), &org.client);
    let recent = visible(&state, &org);
    assert!(recent.contains("Red sail"));
    assert!(!recent.contains("Blue sail"));
    let _ = state.update(Message::Filter("not found".into()), &org.client);
    assert!(!visible(&state, &org).contains("Red sail"));
    let _ = state.enter(View::Feed, &org.client);
    let feed = visible(&state, &org);
    assert!(feed.contains("Blue sail"));
    assert!(feed.contains("Red sail"));
    let _ = state.update(Message::Filter("  BlUe ".into()), &org.client);
    let filtered = visible(&state, &org);
    assert!(filtered.contains("Blue sail"));
    assert!(!filtered.contains("Red sail"));
    assert!(org.unread.is_unread(1));
}

#[test]
fn the_badge_in_recent_counts_all_unread_messages_and_is_red_while_one_is_a_mention() {
    let mut org = fixture::org();
    let mut state = State::default();
    let _ = state.enter(View::Recent, &org.client);
    let mention = message::Message {
        flags: vec!["mentioned".into()],
        ..channel(1, "Crew", "Are you there?")
    };
    let mut messages = vec![mention];
    messages.extend((2..=4).map(|id| channel(id, "Crew", "Here")));
    for message in &messages {
        org.unread.receive(message, org.me(), false);
    }
    let _ = state.update(page(1, messages), &org.client);
    let is_red = |org: &Org, count: &str| {
        let bounds = panel(&state, org, true).find(count).unwrap().bounds();
        let theme = testing::theme();
        let picture = testing::picture(content(&state, org, true), SIZE, None, &theme, 1.0);
        // The upper edge of the circle, above the number.
        let (x, y) = (bounds.center_x() as u32, bounds.y as u32 + 1);
        let start = (y * picture.width + x) as usize * 4;
        let [red, green, _] = picture.pixels[start..start + 3] else {
            unreachable!()
        };
        red > green.saturating_add(60)
    };
    assert!(is_red(&org, "4"));
    let _ = org.read(&Place::topic(OPEN, "Crew"), 1);
    assert!(!is_red(&org, "3"));
}

#[test]
fn markdown_links_keep_the_original_destination() {
    let mut state = State::default();
    let target = "https://harbor.example/board";
    let action = state.update(Message::Link(target.into()), &fixture::nowhere());
    assert!(matches!(action.instruction, Some(Instruction::Follow(uri)) if uri == target));
}

#[test]
fn rows_have_the_full_width_and_grouping_matches_the_chat() {
    let org = fixture::org();
    let mut state = State::default();
    let _ = state.enter(View::Recent, &org.client);
    let messages = vec![
        channel(1, "Crew", "Here"),
        channel(2, "Crew", "There"),
        channel(302, "Crew", "Later"),
        channel(303, "Boat", "Elsewhere"),
    ];
    let _ = state.update(page(1, messages), &org.client);
    {
        let mut ui = panel(&state, &org, false);
        let filter = ui.find("Unread").unwrap().bounds();
        assert!(filter.center_x() > 480., "{filter:?}");
        let y = ui.find("Boat").unwrap().bounds().center_y();
        testing::click(&mut ui, 614., y);
        assert!(ui.drain().any(|event| matches!(event, Message::Open { place, id:None } if place == Place::topic(OPEN,"Boat"))));
    }
    let _ = state.enter(View::Feed, &org.client);
    for compact in [false, true] {
        let mut ui = panel(&state, &org, compact);
        let words = testing::words(&mut ui);
        let senders = words.iter().filter(|name| *name == "Imke Brandt").count();
        assert_eq!(senders, if compact { 4 } else { 3 }, "{words:?}");
        let y = ui.find("There").unwrap().bounds().center_y();
        testing::click(&mut ui, 614., y);
        assert!(
            ui.drain()
                .any(|event| matches!(event, Message::Open { id: Some(2), .. }))
        );
    }
}

#[test]
fn live_history_stays_bounded_and_evicted_messages_can_be_paged_back_in() {
    let client = fixture::nowhere();
    let mut state = State::default();
    let _ = state.enter(View::Feed, &client);
    let full = Page {
        messages: (1..=500).map(|id| channel(id, "Crew", "Here")).collect(),
        has_oldest: true,
        has_newest: true,
    };
    let _ = state.update(
        Message::Loaded {
            request: 1,
            page: Ok(full),
        },
        &client,
    );
    assert_eq!(state.load, Load::Done);
    state.follow(&Event::Message(channel(501, "Crew", "New")));
    assert_eq!(state.load, Load::More);
    assert_eq!(state.oldest, Some(2));
    assert_eq!(state.history.messages.len(), 500);
    let _ = state.update(Message::More, &client);
    let _ = state.update(page(2, vec![channel(1, "Crew", "Here")]), &client);
    assert_eq!(state.oldest, Some(1));
    assert_eq!(state.history.messages.len(), 501);
}
