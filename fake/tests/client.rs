//! Tests of Canard's own client with the fake server.

use std::time::Duration;

use canard_client::api::search::Scope;
use canard_client::event_queue::{
    Event, Initial, Signal, channel, connect, direct, reaction, setting, subscription, typing,
    unread, user,
};
use canard_client::{Client, api};
use canard_model::emoji::{Custom, Emoji, Kind};
use canard_model::linkifier::Linkifier;
use canard_model::message;
use canard_model::people::People;
use canard_model::place::Place;
use canard_model::topic::Visibility;
use canard_model::user::Role;
use fake::{Community, Server};
use reqwest::Method;
use sipper::Sipper;
use tokio::time::timeout;

const GENERAL: i64 = 2;
const HELP: i64 = 6;
const BUOY_LOG: i64 = 11;

async fn server() -> Server {
    Server::start(Community::Tidepool, 0).await.unwrap()
}

async fn sign_in(server: &Server, name: &str) -> Client {
    let email = format!("{name}@tidepool.test");
    let known = api::auth::fetch_api_key(server.url(), &email, &"anything".into())
        .await
        .unwrap();
    Client::new(server.url(), email, known.api_key)
}

async fn next(signals: &mut (impl Sipper<sipper::Never, Signal> + Unpin)) -> Signal {
    timeout(Duration::from_secs(5), signals.sip())
        .await
        .expect("a signal arrives in time")
        .expect("the queue never ends")
}

async fn connected(signals: &mut (impl Sipper<sipper::Never, Signal> + Unpin)) -> Initial {
    match next(signals).await {
        Signal::Connected(initial) => initial,
        other => panic!("expected to connect, got {other:?}"),
    }
}

/// Wait for the next event for which `pick` returns a value.
async fn event<T>(
    signals: &mut (impl Sipper<sipper::Never, Signal> + Unpin),
    pick: impl Fn(Event) -> Option<T>,
) -> T {
    loop {
        if let Signal::Dispatch(event) = next(signals).await
            && let Some(picked) = pick(event)
        {
            return picked;
        }
    }
}

/// A request about a message, signed by Wren, for requests that Canard's client
/// doesn't support yet.
fn plainly(server: &Server, method: Method, message: i64) -> reqwest::RequestBuilder {
    reqwest::Client::new()
        .request(
            method,
            format!("{}/api/v1/messages/{message}", server.url()),
        )
        .basic_auth(
            "wren@tidepool.test",
            Some("fa4e0000000000000000000000000008"),
        )
}

fn in_channel(id: i64) -> String {
    format!(r#"[{{"operator": "stream", "operand": {id}}}]"#)
}

#[tokio::test]
async fn any_password_signs_in_except_the_wrong_one() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let me = api::user::get_me(&client).await.unwrap();
    assert_eq!(me.full_name, "Wren Halloway");
    assert!(
        api::auth::fetch_api_key(server.url(), "wren@tidepool.test", &"wrong".into())
            .await
            .is_err()
    );
    let stranger = Client::new(server.url(), "wren@tidepool.test", "nonsense");
    assert!(api::user::get_me(&stranger).await.is_err());
}

#[tokio::test]
async fn connecting_describes_the_organization() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client).pin();
    let initial = connected(&mut signals).await;
    assert_eq!(initial.realm_name, "Tidepool Workshop");
    assert_eq!(initial.self_user_id, 8);
    assert!(initial.realm_users.len() >= 25);
    assert!(initial.subscriptions.iter().any(|stream| stream.is_muted));
    assert!(initial.presences.len() > 10);
    assert!(initial.realm_icon_url.is_some());
}

#[tokio::test]
async fn a_new_role_reaches_everyone_connected() {
    let server = server().await;
    let mut signals = connect(sign_in(&server, "wren").await).pin();
    connected(&mut signals).await;
    let control = format!("{}/fake/role?from=juniper&role=moderator", server.url());
    reqwest::Client::new().post(control).send().await.unwrap();
    let change = event(&mut signals, |event| match event {
        Event::User(user::Change::Role { user_id, role }) => Some((user_id, role)),
        _ => None,
    })
    .await;
    assert_eq!(change, (14, Role::Moderator));
}

#[tokio::test]
async fn the_right_to_post_comes_and_goes_with_a_role() {
    let server = server().await;
    let mut signals = connect(sign_in(&server, "noa").await).pin();
    let initial = connected(&mut signals).await;
    let announcements = initial.subscriptions.iter().find(|it| it.id == 1).unwrap();
    assert!(announcements.is_closed);
    for (role, closed) in [("admin", false), ("member", true)] {
        let control = format!("{}/fake/role?from=noa&role={role}", server.url());
        reqwest::Client::new().post(control).send().await.unwrap();
        let change = event(&mut signals, |event| match event {
            Event::Channel {
                stream_id,
                change: channel::Change::Closed(is_closed),
            } => Some((stream_id, is_closed)),
            _ => None,
        })
        .await;
        assert_eq!(change, (1, closed), "{role}");
    }
}

#[tokio::test]
async fn private_channels_show_only_to_their_members() {
    let server = server().await;
    let names = async |who| {
        let client = sign_in(&server, who).await;
        let streams = api::stream::list_subscribed(&client).await.unwrap();
        streams
            .into_iter()
            .map(|stream| stream.name)
            .collect::<Vec<_>>()
    };
    assert!(names("wren").await.iter().any(|name| name == "leads"));
    assert!(!names("noa").await.iter().any(|name| name == "leads"));
}

#[tokio::test]
async fn a_sent_message_reaches_everyone_connected() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let ines = sign_in(&server, "ines").await;
    let mut signals = connect(ines.clone()).pin();
    connected(&mut signals).await;

    let id = api::message::send(&wren, GENERAL, "tea", "Is there *any* left?")
        .await
        .unwrap();
    let message = event(&mut signals, |event| match event {
        Event::Message(message) => Some(message),
        _ => None,
    })
    .await;
    assert_eq!((message.id, message.sender_id), (id, 8));
    assert_eq!(
        (message.topic.as_str(), message.stream_id),
        ("tea", Some(GENERAL))
    );
    assert_eq!(message.content, "Is there *any* left?");
    assert!(message.flags.is_empty(), "it is unread");

    let emoji = |name: &str, code: &str, kind| Emoji {
        name: name.into(),
        code: code.into(),
        kind,
    };
    let tada = emoji("tada", "1f389", Kind::Unicode);
    api::reaction::add(&ines, id, &tada).await.unwrap();
    assert!(api::reaction::add(&ines, id, &tada).await.is_err());
    api::reaction::remove(&ines, id, &tada).await.unwrap();
    let ducky = emoji("ducky", "3", Kind::Custom);
    api::reaction::add(&ines, id, &ducky).await.unwrap();
    // Like Zulip, the server rejects a name with the code of another emoji.
    let mixed = emoji("tada", "1f44d", Kind::Unicode);
    assert!(api::reaction::add(&ines, id, &mixed).await.is_err());
    for expected in ["Add", "Remove"] {
        let op: reaction::Op = event(&mut signals, |event| match event {
            Event::Reaction { op, message_id, .. } if message_id == id => Some(op),
            _ => None,
        })
        .await;
        assert_eq!(format!("{op:?}"), expected);
    }
}

#[tokio::test]
async fn a_deleted_message_is_named_to_everyone_connected() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let mut signals = connect(sign_in(&server, "ines").await).pin();
    connected(&mut signals).await;
    let id = api::message::send(&wren, GENERAL, "tea", "Never mind")
        .await
        .unwrap();
    let response = plainly(&server, Method::DELETE, id).send().await.unwrap();
    assert!(response.status().is_success());
    let deleted = event(&mut signals, |event| match event {
        Event::DeleteMessage { message_ids } => Some(message_ids),
        _ => None,
    })
    .await;
    assert_eq!(deleted, [id]);
}

#[tokio::test]
async fn renaming_a_topic_names_every_message_in_it() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let mut signals = connect(sign_in(&server, "ines").await).pin();
    connected(&mut signals).await;
    let mut sent = Vec::new();
    for text in ["One", "Two", "Three"] {
        let id = api::message::send(&wren, GENERAL, "lost gloves", text).await;
        sent.push(id.unwrap());
    }
    let fields = [("topic", "found gloves"), ("propagate_mode", "change_all")];
    let request = plainly(&server, Method::PATCH, sent[1]).form(&fields);
    assert!(request.send().await.unwrap().status().is_success());
    let (id, moved, name) = event(&mut signals, |event| match event {
        Event::UpdateMessage {
            message_id,
            message_ids,
            topic,
            ..
        } => Some((message_id, message_ids, topic)),
        _ => None,
    })
    .await;
    assert_eq!((id, moved), (sent[1], sent));
    assert_eq!(name, Some("found gloves".into()));
}

#[tokio::test]
async fn long_history_comes_in_pages() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let narrow = in_channel(BUOY_LOG);
    let latest = api::message::get(&client, api::message::Range::newest(&narrow, 100))
        .await
        .unwrap()
        .messages;
    assert_eq!(latest.len(), 100);
    assert!(latest.is_sorted_by_key(|message| message.id));

    let first = latest[0].id;
    let earlier = api::message::get(
        &client,
        api::message::Range {
            anchor: api::message::Anchor::Message(first),
            ..api::message::Range::newest(&narrow, 100)
        },
    )
    .await
    .unwrap()
    .messages;
    assert_eq!(earlier.len(), 101, "the anchor comes along");
    assert_eq!(earlier[100].id, first);

    let everything = api::message::get(&client, api::message::Range::oldest(&narrow, 5_000))
        .await
        .unwrap()
        .messages;
    assert!(everything.len() > 300);
}

#[tokio::test]
async fn forums_need_a_topic() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    assert!(api::message::send(&client, HELP, "", "How?").await.is_err());
    api::message::send(&client, HELP, "Lid won't close", "How?")
        .await
        .unwrap();
    let topics = api::stream::get_topics(&client, HELP).await.unwrap();
    assert_eq!(topics[0].name.as_str(), "Lid won't close");
    assert!(topics.len() >= 4);
}

#[tokio::test]
async fn uploads_can_be_fetched_with_a_key() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let path = api::upload::post(&client, "paste 1.png", vec![1, 2, 3])
        .await
        .unwrap();
    assert!(path.starts_with("/user_uploads/") && path.ends_with("paste-1.png"));

    let url = format!("{}{path}", server.url());
    let refused = reqwest::get(&url).await.unwrap();
    assert_eq!(refused.status(), 401);
    let key = "fa4e0000000000000000000000000008";
    let file = reqwest::get(format!("{url}?api_key={key}")).await.unwrap();
    assert_eq!(file.bytes().await.unwrap().as_ref(), [1, 2, 3]);
}

#[tokio::test]
async fn pictures_are_downloaded_small_or_as_they_were_uploaded() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let path = |name: &str| {
        let link = format!("/user_uploads/2/seed/{name}");
        canard_client::upload::Path::parse(server.url(), &link).unwrap()
    };
    let small = api::upload::thumbnail(&client, &path("harbour.png")).await;
    let whole = api::upload::original(&client, &path("harbour.png")).await;
    assert!(small.unwrap().len() < whole.unwrap().len());
    for name in ["torn.png", "gone.png"] {
        let small = api::upload::thumbnail(&client, &path(name)).await;
        assert!(small.is_err(), "{name}");
    }
    assert!(
        api::upload::original(&client, &path("torn.png"))
            .await
            .is_ok()
    );
    assert!(
        api::upload::original(&client, &path("gone.png"))
            .await
            .is_err()
    );

    let stranger = canard_client::Client::new(server.url(), "wren@tidepool.test", "wrong");
    let refused = api::upload::thumbnail(&stranger, &path("harbour.png")).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn links_come_with_what_the_server_shows_of_them() {
    const PROJECTS: i64 = 20;

    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut ids = Vec::new();
    for topic in [
        "A clock that shows the tide instead of the time",
        "Buoy drop, filmed from the kayak",
        "Slipway camera, mark two",
    ] {
        let first = api::message::first_of_topic(&client, PROJECTS, topic).await;
        ids.push(first.unwrap().unwrap().id);
    }
    let one_by_one = api::message::previews(&client, &ids).await.unwrap();

    // Once connected, the client knows what the server supports, and fetches
    // all messages with one request.
    let mut signals = connect(client.clone()).pin();
    let _ = connected(&mut signals).await;
    let together = api::message::previews(&client, &ids).await.unwrap();
    assert_eq!(one_by_one, together);

    let [(_, page), (_, video), (_, upload)] = &together[..] else {
        panic!("an answer for each");
    };
    assert_eq!(page[0].url, "https://example.com/tide-clock");
    let description = page[0].description.as_deref();
    assert!(description.unwrap().contains("files & firmware"));
    assert!(video[0].is_video);
    assert!(upload.is_empty());
    let picture = page[0].picture.as_ref().unwrap();
    assert!(api::upload::external(&client, picture).await.is_ok());
}

#[tokio::test]
async fn pictures_need_no_key() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    for user in api::user::list(&client).await.unwrap() {
        let Some(path) = user.avatar_url else {
            continue;
        };
        let response = reqwest::get(format!("{}{path}", server.url()))
            .await
            .unwrap();
        assert_eq!(response.headers()["content-type"], "image/png");
    }
}

#[tokio::test]
async fn an_expired_queue_makes_the_client_register_again() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client).pin();
    connected(&mut signals).await;
    server.expire_queues();
    assert!(matches!(next(&mut signals).await, Signal::Disconnected));
    connected(&mut signals).await;
}

#[tokio::test]
async fn idle_clients_get_a_heartbeat() {
    let server = Server::pulse(Community::Tidepool, 0, Duration::from_millis(80))
        .await
        .unwrap();
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client).pin();
    connected(&mut signals).await;
    for _ in 0..2 {
        event(&mut signals, |event| {
            matches!(event, Event::Heartbeat).then_some(())
        })
        .await;
    }
}

#[tokio::test]
async fn going_offline_breaks_requests_and_waiting_polls() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client.clone()).pin();
    connected(&mut signals).await;
    server.set("offline", "true").unwrap();
    assert!(matches!(next(&mut signals).await, Signal::Disconnected));
    assert!(api::user::get_me(&client).await.is_err());
    server.set("offline", "false").unwrap();
    assert!(api::user::get_me(&client).await.is_ok());
}

#[tokio::test]
async fn failures_come_when_asked_for() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    server.set("sends", "once").unwrap();
    let send = async || api::message::send(&client, GENERAL, "tea", "Hello?").await;
    assert!(send().await.is_err());
    assert!(send().await.is_ok());

    server.set("loads", "fail").unwrap();
    server.set("uploads", "fail").unwrap();
    assert!(api::stream::get_topics(&client, GENERAL).await.is_err());
    assert!(
        api::message::get(&client, api::message::Range::newest("[]", 5))
            .await
            .is_err()
    );
    assert!(api::upload::post(&client, "a.png", vec![0]).await.is_err());
}

#[tokio::test]
async fn chatter_types_before_it_writes() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client).pin();
    connected(&mut signals).await;
    server.set("chatter", "0.02").unwrap();
    let op: typing::Op = event(&mut signals, |event| match event {
        Event::Typing(notice) => Some(notice.op),
        _ => None,
    })
    .await;
    assert_eq!(format!("{op:?}"), "Start");
    event(&mut signals, |event| match event {
        Event::Message(message) if message.stream_id.is_none() => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn muting_reaches_every_client_of_the_person() {
    const RANDOM: i64 = 12;

    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client.clone()).pin();
    let initial = connected(&mut signals).await;
    let [known] = &initial.topics[..] else {
        panic!("one topic is muted from the start");
    };
    assert_eq!(known.topic.as_str(), "lost and found");
    assert_eq!(known.visibility, Visibility::Muted);

    api::stream::mute(&client, RANDOM, true).await.unwrap();
    let is_muted = event(&mut signals, |event| match event {
        Event::Channel {
            stream_id: RANDOM,
            change: channel::Change::Muted(is_muted),
        } => Some(is_muted),
        _ => None,
    });
    assert!(is_muted.await);

    let policy = Visibility::Unmuted;
    let chosen = api::stream::set_visibility(&client, RANDOM, "ferries", policy);
    chosen.await.unwrap();
    let topic = event(&mut signals, |event| match event {
        Event::Topic(topic) => Some(topic),
        _ => None,
    });
    let topic = topic.await;
    assert_eq!((topic.stream_id, topic.visibility), (RANDOM, policy));
    assert_eq!(topic.topic.as_str(), "ferries");
}

#[tokio::test]
async fn the_emoji_come_with_their_names_and_pictures() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client.clone()).pin();
    let initial = connected(&mut signals).await;
    let url = initial.emoji_names_url.unwrap();
    let names = api::emoji::names(&client, &url).await.unwrap();
    assert!(names.len() > 1_800);
    let up = names.iter().find(|(code, _)| code == "1f44d").unwrap();
    assert_eq!(up.1[0], "+1");

    let find = |emoji: &[Custom]| emoji.iter().find(|it| it.name == "tide").cloned();
    let tide = find(&initial.custom_emoji).unwrap();
    let picture = api::emoji::picture(&client, &tide.source_url).await;
    assert!(picture.unwrap().starts_with(b"\x89PNG"));
    assert!(!tide.deactivated);
    assert!(
        api::emoji::picture(&client, "file:///etc/hosts")
            .await
            .is_err()
    );

    let retired = reqwest::Client::new()
        .delete(format!("{}/api/v1/realm/emoji/tide", server.url()))
        .basic_auth(
            "wren@tidepool.test",
            Some("fa4e0000000000000000000000000008"),
        )
        .send();
    retired.await.unwrap().error_for_status().unwrap();
    let emoji = event(&mut signals, |event| match event {
        Event::CustomEmoji(emoji) => Some(emoji),
        _ => None,
    });
    assert!(find(&emoji.await).unwrap().deactivated);
}

#[tokio::test]
async fn the_linkifiers_come_in_their_order_and_after_each_change() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = connect(client.clone()).pin();
    let mut linkifiers = connected(&mut signals).await.linkifiers;
    assert_eq!(linkifiers.len(), 2);
    assert!(linkifiers[0].pattern.contains("gauge-firmware"));

    let url = format!("{}/api/v1/realm/filters", server.url());
    let key = Some("fa4e0000000000000000000000000008");
    let change = async |request: reqwest::RequestBuilder| {
        let answer = request.basic_auth("wren@tidepool.test", key).send().await;
        answer.unwrap().error_for_status().unwrap();
    };
    let pick = |event| match event {
        Event::Linkifiers(linkifiers) => Some(linkifiers),
        _ => None,
    };
    let http = reqwest::Client::new();
    let added = Linkifier {
        pattern: r"TG-(?P<id>\d+)".into(),
        template: "https://a.example/{id}".into(),
    };
    let fields = [
        ("pattern", &added.pattern),
        ("url_template", &added.template),
    ];
    change(http.post(&url).form(&fields)).await;
    linkifiers.push(added);
    assert_eq!(event(&mut signals, pick).await, linkifiers);
    change(http.delete(format!("{url}/1"))).await;
    assert_eq!(event(&mut signals, pick).await, linkifiers[1..]);
}

#[tokio::test]
async fn messages_are_changed_starred_and_read_by_those_who_may() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = Box::pin(connect(client.clone()));
    let initial = connected(&mut signals).await;
    assert!(initial.rights.edit.covers(1_000_000) && initial.rights.rename.covers(0));

    let sent = api::message::send(&client, GENERAL, "tides", "High at nine").await;
    let id = sent.unwrap();
    api::message::edit(&client, id, "High at ten")
        .await
        .unwrap();
    let words = event(&mut signals, |event| match event {
        Event::UpdateMessage { content, .. } => content,
        _ => None,
    });
    assert_eq!(words.await, "High at ten");
    for is_starred in [true, false] {
        api::flag::star(&client, id, is_starred).await.unwrap();
        let starred = event(&mut signals, |event| match event {
            Event::Starred {
                message_ids,
                is_starred,
            } => Some((message_ids, is_starred)),
            _ => None,
        });
        assert_eq!(starred.await, (vec![id], is_starred));
    }

    api::message::rename_topic(&client, id, "low tides")
        .await
        .unwrap();
    let topic = event(&mut signals, |event| match event {
        Event::UpdateMessage { topic, .. } => topic,
        _ => None,
    });
    assert_eq!(topic.await.as_str(), "low tides");
    api::message::delete(&client, id).await.unwrap();
    let deleted = event(&mut signals, |event| match event {
        Event::DeleteMessage { message_ids } => Some(message_ids),
        _ => None,
    });
    assert_eq!(deleted.await, [id]);

    let unread = r#"[{"operator": "is", "operand": "unread"}]"#;
    let count = async || {
        let page = api::message::get(&client, api::message::Range::newest(unread, 5000)).await;
        page.unwrap().messages.len()
    };
    api::flag::read(&client, None, None).await.unwrap();
    assert_eq!(count().await, 0);
    let page = api::message::get(
        &client,
        api::message::Range::newest(&in_channel(GENERAL), 1),
    )
    .await;
    let last = &page.unwrap().messages[0];
    api::flag::unread_from(&client, GENERAL, last.topic.as_str(), last.id)
        .await
        .unwrap();
    assert_eq!(count().await, 1);
    api::flag::read(&client, Some(GENERAL), Some(last.topic.as_str()))
        .await
        .unwrap();
    assert_eq!(count().await, 0);
}

#[tokio::test]
async fn marking_channels_read_preserves_one_to_one_and_group_direct_messages() {
    let server = server().await;
    let current = sign_in(&server, "wren").await;
    let mut signals = connect(current.clone()).pin();
    connected(&mut signals).await;
    // A client that hasn't registered uses feature level zero. The fake
    // server's "old" setting still supports changing flags by narrow.
    let legacy = sign_in(&server, "wren").await;
    assert!(api::flag::can_unread(&current));
    assert!(!api::flag::can_unread(&legacy));
    let unread = async || {
        let narrow = r#"[{"operator":"is","operand":"unread"}]"#;
        let range = api::message::Range::newest(narrow, 5000);
        api::message::get(&current, range).await.unwrap().messages
    };
    for client in [&legacy, &current] {
        // More than one page of channel history on older servers.
        api::flag::unread_from(&current, BUOY_LOG, "", 1)
            .await
            .unwrap();
        let before = unread().await;
        assert!(before.iter().filter(|it| it.stream_id.is_some()).count() > 300);
        assert!(before.iter().any(|it| it.people.len() == 2));
        assert!(before.iter().any(|it| it.people.len() > 2));
        let direct: Vec<_> = before
            .iter()
            .filter(|it| it.stream_id.is_none())
            .map(|it| it.id)
            .collect();

        api::flag::read_channels(client).await.unwrap();
        let remaining: Vec<_> = unread().await.iter().map(|it| it.id).collect();
        assert_eq!(remaining, direct);
    }
}

#[tokio::test]
async fn a_channel_is_pinned_and_left() {
    let server = server().await;
    let client = sign_in(&server, "wren").await;
    let mut signals = Box::pin(connect(client.clone()));
    let initial = connected(&mut signals).await;
    let general = initial.subscriptions.iter().find(|it| it.id == GENERAL);
    let is_pinned = !general.unwrap().is_pinned;
    api::stream::pin(&client, GENERAL, is_pinned).await.unwrap();
    let pinned = event(&mut signals, |event| match event {
        Event::Channel {
            stream_id: GENERAL,
            change: channel::Change::Pinned(is_pinned),
        } => Some(is_pinned),
        _ => None,
    });
    assert_eq!(pinned.await, is_pinned);
    api::stream::leave(&client, GENERAL).await.unwrap();
    let left = event(&mut signals, |event| match event {
        Event::Subscription {
            op: subscription::Op::Remove,
            subscriptions,
        } => subscriptions.first().map(|stream| stream.id),
        _ => None,
    });
    assert_eq!(left.await, GENERAL);
}

#[tokio::test]
async fn messages_are_found_by_their_words_newest_first() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let page = api::search::search(&wren, &Scope::Channels, "trim register", None).await;
    let page = page.unwrap();
    assert!(page.has_oldest);
    assert!(page.found.len() >= 3);
    for found in &page.found {
        assert!(found.message.stream_id.is_some());
        let mut matches = found.text.iter().filter(|part| part.is_match);
        let is_whole = |text: &str| ["trim", "register"].contains(&&*text.to_lowercase());
        assert!(matches.all(|part| is_whole(&part.text)), "{found:?}");
        assert!(!found.text.iter().any(|part| part.text.contains('<')));
    }

    // All results, one page at a time.
    let mut ids: Vec<i64> = Vec::new();
    loop {
        let page = api::search::search(&wren, &Scope::Channels, "a", ids.last().copied()).await;
        let page = page.unwrap();
        ids.extend(page.found.iter().map(|found| found.message.id));
        if page.has_oldest {
            break;
        }
    }
    assert!(ids.len() > 50);
    assert!(ids.is_sorted_by(|newer, older| newer > older));

    let none = api::search::search(&wren, &Scope::Channels, "zyzzyva", None)
        .await
        .unwrap();
    assert!(none.found.is_empty() && none.has_oldest);
}

#[tokio::test]
async fn a_direct_conversation_is_searched_apart_from_the_others() {
    const WREN: i64 = 8;
    const INES: i64 = 9;
    const ODALYS: i64 = 11;
    const BRAM: i64 = 12;

    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    for others in [&[INES][..], &[ODALYS, BRAM]] {
        let people = People::new(others.iter().copied().chain([WREN]));
        let sent = api::message::send_direct(&wren, &people, "The heron is back.").await;
        let id = sent.unwrap();
        let page = api::search::search(&wren, &Scope::Direct(people), "heron", None).await;
        let page = page.unwrap();
        let ids: Vec<i64> = page.found.iter().map(|it| it.message.id).collect();
        assert_eq!(ids, [id]);
        assert!(page.has_oldest);
        assert!(page.found[0].text.iter().any(|part| part.is_match));
    }
}

#[tokio::test]
async fn what_is_unread_is_known_from_the_start_and_followed() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let ines = sign_in(&server, "ines").await;
    let mut signals = Box::pin(connect(wren.clone()));
    let unread = connected(&mut signals).await.unread;
    let is_direct = |it: &unread::Message| matches!(it.place, unread::Place::Direct(_));
    assert!(unread.iter().any(is_direct));
    assert!(unread.iter().any(|it| it.is_mention && !is_direct(it)));

    let words = "@**Wren Halloway** the pump is back";
    let id = api::message::send(&ines, GENERAL, "Pump", words).await;
    let id = id.unwrap();
    let change = |event| match event {
        Event::Unread(change) => Some(change),
        _ => None,
    };
    api::flag::read_messages(&wren, &[id]).await.unwrap();
    let read = event(&mut signals, change).await;
    assert_eq!(read, unread::Change::Read(vec![id]));

    api::flag::unread_from(&wren, GENERAL, "Pump", id)
        .await
        .unwrap();
    let place = unread::Place::Topic {
        stream_id: GENERAL,
        topic: "Pump".into(),
    };
    let expected = unread::Message {
        id,
        place,
        is_mention: true,
    };
    let again = event(&mut signals, change).await;
    assert_eq!(again, unread::Change::Unread(vec![expected]));

    // The event of a direct message lists everyone in the conversation.
    let sent = reqwest::Client::new()
        .post(format!("{}/api/v1/messages", server.url()))
        .basic_auth(ines.email(), Some("fa4e0000000000000000000000000009"))
        .form(&[("type", "direct"), ("to", "[8]"), ("content", "Psst")]);
    assert!(sent.send().await.unwrap().status().is_success());
    let people = event(&mut signals, |event| match event {
        Event::Message(message) if message.stream_id.is_none() => Some(message.people),
        _ => None,
    });
    assert_eq!(people.await.len(), 2);
}

const WREN: i64 = 8;
const INES: i64 = 9;

async fn control(server: &Server, request: &str) {
    let address = format!("{}/fake/{request}", server.url());
    let sent = reqwest::Client::new().post(address).send().await;
    assert!(sent.unwrap().status().is_success(), "{request}");
}

#[tokio::test]
async fn a_direct_conversation_is_read_written_and_marked() {
    for old in ["false", "true"] {
        let server = server().await;
        server.set("old", old).unwrap();
        let wren = sign_in(&server, "wren").await;
        let ines = sign_in(&server, "ines").await;
        let mut signals = Box::pin(connect(wren.clone()));
        let initial = connected(&mut signals).await;
        let people = People::new([WREN, INES]);
        let recent = &initial.recent;
        assert!(recent.iter().any(|it| it.people == people));
        assert!(recent.iter().any(|it| it.people == People::new([WREN])));
        assert!(recent.iter().any(|it| it.people.is_group()));
        assert!(initial.others.iter().any(|person| !person.is_active));
        assert!(initial.realm_users.iter().all(|person| person.is_active));

        let id = api::message::send_direct(&ines, &people, "Psst").await;
        let id = id.unwrap();
        let place = event(&mut signals, |event| match event {
            Event::Message(message) if message.id == id => message.place(),
            _ => None,
        });
        assert_eq!(place.await, Place::Direct(people.clone()));
        let narrow = api::message::direct_narrow(&wren, &people);
        let get = async || {
            let range = api::message::Range::newest(&narrow, 100);
            api::message::get(&wren, range).await.unwrap().messages
        };
        let page = get().await;
        let is_here = |it: &message::Message| it.conversation() == Some(people.clone());
        assert!(page.iter().all(is_here) && page.last().unwrap().id == id);

        let is_unread = |it: &message::Message| !it.flags.iter().any(|flag| flag == "read");
        api::flag::read_direct(&wren, &people).await.unwrap();
        assert!(!get().await.iter().any(is_unread));
        api::flag::unread_direct_from(&wren, &people, id)
            .await
            .unwrap();
        assert_eq!(get().await.into_iter().filter(is_unread).count(), 1);

        let own = api::message::send_direct(&wren, &people, "Hush").await;
        let own = own.unwrap();
        let found = api::message::find_sent(&wren, "Hush", id).await.unwrap();
        assert!(found.iter().any(|it| it.id == own && it.is_with(&people)));
        // A conversation with oneself has no other people in it.
        let notes = People::new([WREN]);
        api::message::send_direct(&wren, &notes, "Milk")
            .await
            .unwrap();
        let narrow = api::message::direct_narrow(&wren, &notes);
        let page = api::message::get(&wren, api::message::Range::newest(&narrow, 1)).await;
        assert_eq!(page.unwrap().messages[0].content, "Milk");
    }
}

#[tokio::test]
async fn typing_is_reported_in_its_conversation() {
    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let ines = sign_in(&server, "ines").await;
    let mut signals = Box::pin(connect(wren.clone()));
    connected(&mut signals).await;
    let mut own = Box::pin(connect(ines.clone()));
    assert!(connected(&mut own).await.typing.is_sent_direct);
    let topic = Place::Topic {
        stream_id: GENERAL,
        topic: "Pump".into(),
    };
    for place in [Place::Direct(People::new([WREN, INES])), topic] {
        for op in [typing::Op::Start, typing::Op::Stop] {
            api::typing::send(&ines, &place, op).await.unwrap();
            let notice = event(&mut signals, |event| match event {
                Event::Typing(notice) => Some(notice),
                _ => None,
            });
            let expected = typing::Notice {
                sender_id: INES,
                place: place.clone(),
                op,
            };
            assert_eq!(notice.await, expected);
        }
    }
    let request = "setting?from=ines&name=send_private_typing_notifications&value=false";
    control(&server, request).await;
    let policy = event(&mut own, |event| match event {
        Event::TypingPolicy(policy) => Some(policy),
        _ => None,
    });
    let policy = policy.await;
    assert!(!policy.is_sent_direct && policy.is_sent_in_channels);
}

#[tokio::test]
async fn who_can_be_written_to_is_known_and_enforced() {
    let server = server().await;
    let bram = sign_in(&server, "bram").await;
    let mut signals = Box::pin(connect(bram.clone()));
    let initial = connected(&mut signals).await;
    assert_eq!(initial.direct, direct::Rights::default());
    let id = |name: &str| {
        let people = initial.realm_users.iter();
        let mut people = people.filter(|it| it.full_name.starts_with(name));
        people.next().unwrap().id
    };
    let me = initial.self_user_id;
    let (ines, priya) = (id("Ines"), id("Priya"));
    let send =
        async |other| api::message::send_direct(&bram, &People::new([me, other]), "Hi").await;
    let rights = |event| match event {
        Event::Direct(rights) => Some(rights),
        _ => None,
    };

    control(&server, "direct?start=admins").await;
    assert!(!event(&mut signals, rights).await.starts);
    assert!(send(priya).await.is_err());

    control(&server, "direct?start=everyone&with=admins").await;
    let known = event(&mut signals, rights).await;
    assert!(known.starts);
    let with = known.with.unwrap();
    assert!(with.contains(&ines) && !with.contains(&priya));
    assert!(send(priya).await.is_err());
    send(ines).await.unwrap();

    control(&server, "deactivate?from=ines").await;
    let change = event(&mut signals, |event| match event {
        Event::User(user::Change::Active { user_id, is_active }) => Some((user_id, is_active)),
        _ => None,
    });
    assert_eq!(change.await, (ines, false));
    assert!(send(ines).await.is_err());
}

#[tokio::test]
async fn a_server_says_how_one_can_sign_in() {
    use canard_client::address;

    let server = server().await;
    let address = address::Server::parse(server.url()).unwrap();
    let known = api::server::fetch(&address).await.unwrap();
    assert_eq!(known.name, "Tidepool Workshop");
    assert_eq!(known.address, address);
    assert!(known.icon.is_some_and(|icon| address.has(&icon)));
    assert_eq!(known.password, Some(api::server::Password::Email));
    assert_eq!(known.methods.len(), 1);

    server.set("entrance", "browser").unwrap();
    let known = api::server::fetch(&address).await.unwrap();
    assert_eq!(known.password, None);
    let names: Vec<_> = known.methods.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["GitHub", "GitLab"]);
    let password = "any".into();
    let refused = api::auth::fetch_api_key(server.url(), "wren@tidepool.test", &password);
    assert!(matches!(
        refused.await,
        Err(canard_client::Error::Api { .. })
    ));
}

#[tokio::test]
async fn the_page_of_communities_is_searched() {
    let server = server().await;
    let page = format!("{}/communities/", server.url());
    let known = api::community::list(&page).await.unwrap();
    assert_eq!(
        known.len(),
        6,
        "those without encryption or a name are left out"
    );
    let found = api::community::search(&known, "wick");
    assert_eq!(found[0].name, "Lantern & Wick");
    let icon = found[0].icon.as_ref().unwrap().as_str();
    assert_eq!(icon, format!("{}/static/communities/2.png", server.url()));
    assert_eq!(known.iter().filter(|it| it.icon.is_some()).count(), 4);
    server.set("communities", "fail").unwrap();
    assert!(api::community::list(&page).await.is_err());
    let other = api::community::list(server.url()).await;
    assert!(other.is_err(), "another page has none");
}

#[tokio::test]
async fn notification_settings_are_saved_and_reported() {
    use setting::Name;

    let server = server().await;
    let wren = sign_in(&server, "wren").await;
    let mut signals = Box::pin(connect(wren.clone()));
    let initial = connected(&mut signals).await;
    assert_eq!(initial.settings.get(Name::AllMessages), Some(false));
    assert_eq!(initial.settings.get(Name::MentionsOfAll), Some(true));
    let general = initial.subscriptions.iter().find(|it| it.id == GENERAL);
    assert_eq!(general.unwrap().notifies_all, None);

    for (name, value) in [
        (Name::AllMessages, true),
        (Name::MentionsOfAll, false),
        (Name::MobilePush, false),
    ] {
        api::setting::set(&wren, name, value).await.unwrap();
        let change = event(&mut signals, |event| match event {
            Event::Setting { name, value } => Some((name, value)),
            _ => None,
        });
        assert_eq!(change.await, (name, value));
    }

    for all in [true, false] {
        api::stream::notify_all(&wren, GENERAL, all).await.unwrap();
        let change = event(&mut signals, |event| match event {
            Event::Channel { stream_id, change } => Some((stream_id, change)),
            _ => None,
        });
        let expected = channel::Change::AllMessages(Some(all));
        assert_eq!(change.await, (GENERAL, expected));
    }
    let channels = api::stream::list_subscribed(&wren).await.unwrap();
    let general = channels.iter().find(|it| it.id == GENERAL).unwrap();
    assert_eq!(general.notifies_all, Some(false));

    control(&server, "set?changes=once").await;
    let refused = api::setting::set(&wren, Name::AllMessages, false).await;
    assert!(refused.is_err());
    let again = sign_in(&server, "wren").await;
    let initial = connected(&mut Box::pin(connect(again))).await;
    assert_eq!(initial.settings.get(Name::AllMessages), Some(true));
    assert_eq!(initial.settings.get(Name::MobilePush), Some(false));
}
