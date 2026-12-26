//! A made-up organization for tests of whole screens.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::mpsc;

use canard_client::Client;
use canard_client::address::Url;
use canard_client::api::message::Page;
use canard_client::presence::Status;
use canard_client::site::Visitor;
use canard_model::emoji::{Custom, Kind};
use canard_model::message;
use canard_model::reaction::Reaction;
use canard_model::stream::{Stream, topics};
use canard_model::topic::Topic;
use canard_model::user::{Role, User};
use ui::content::image::Handle;

use crate::org::emoji::catalog::Standard;
use crate::org::unread::hidden;
use crate::panes::sidebar::joined::Author;
use crate::panes::{Panes, chat, forum, sidebar};
use crate::{org, session};

/// The emoji of a server, with two custom ones.
pub fn emoji() -> org::emoji::State {
    let names = include_str!("../fake/src/organization/emoji.json");
    let mut file: serde_json::Value = serde_json::from_str(names).unwrap();
    let names: BTreeMap<_, _> = serde_json::from_value(file["code_to_names"].take()).unwrap();
    let custom = |id: &str, name: &str| Custom {
        id: id.into(),
        name: name.into(),
        source_url: String::new(),
        still_url: None,
        deactivated: false,
    };
    let mut emoji = org::emoji::State::new(vec![custom("1", "buoy"), custom("2", "flag")]);
    emoji.catalog.standard =
        Standard::new(names.into_iter().collect(), ui::component::emoji::can_draw).into();
    for (code, color) in [("1", [220, 90, 60]), ("2", [60, 140, 210])] {
        let is_inside = |x: u32, y: u32| match code {
            "1" => x.abs_diff(32).pow(2) + y.abs_diff(32).pow(2) < 900,
            _ => y > 12 && y < 52,
        };
        let pixels = (0..64 * 64_u32).flat_map(|at| {
            let alpha = if is_inside(at % 64, at / 64) { 255 } else { 0 };
            [color[0], color[1], color[2], alpha]
        });
        emoji.draw(code, Handle::from_rgba(64, 64, pixels.collect::<Vec<u8>>()));
    }
    emoji
}

/// The id of the channel that is open.
pub const OPEN: i64 = 1;

/// The current time in the tests, a day after the messages.
pub const NOW: i64 = START + 2 * DAY;

const DAY: i64 = 86_400;
/// Noon in UTC, so that the messages have the same date in most time zones.
const START: i64 = 1_760_000_400 / DAY * DAY + DAY / 2;

/// An account on a server that doesn't exist.
pub fn account() -> session::Account {
    session::Account {
        server_url: "https://harbor.example".into(),
        email: "ada@harbor.example".into(),
        api_key: "none".into(),
    }
}

/// Save an unread state for an account, as if it had been in Canard for a
/// while. Otherwise, messages that are unread on the server wouldn't show as
/// unread.
pub fn prepare(account: &session::Account) {
    if org::disk::load::<hidden::Start>(org::disk::Folder::Unread, account).is_none() {
        let start = hidden::Start::default();
        org::disk::save(org::disk::Folder::Unread, account, &start);
    }
}

/// A connected organization with an open channel.
pub fn org() -> org::Org {
    let mut org = org::Org::new(org::Id(0), account());
    org.unread.hidden.restore(Default::default());
    org.info.name = "Harbor Works".into();
    org.users = [
        (1, "Ada Novak", Some(Status::Active)),
        (2, "Imke Brandt", Some(Status::Active)),
        (3, "Teo Marchetti", Some(Status::Idle)),
        (
            4,
            "Bartholomew Featherstonehaugh-Quill",
            Some(Status::Active),
        ),
        (5, "Noor Haddad", None),
        (6, "Sunniva Lie", None),
    ]
    .into_iter()
    .map(|(id, name, presence)| {
        org.presence.extend(presence.map(|presence| (id, presence)));
        user(id, name)
    })
    .collect();
    org.self_user = Some(user(1, "Ada Novak"));
    org.streams = vec![
        channel(1, "announcements", "Ferry times, closures and other news"),
        Stream {
            topics_policy: Some(topics::Policy::DisableEmptyTopic),
            ..channel(2, "boat repair", "One topic for each boat")
        },
        channel(3, "general", ""),
        Stream {
            invite_only: true,
            ..channel(4, "night crew", "")
        },
        channel(5, "a channel with a name that does not fit", ""),
    ];

    let mut panes = Panes::new(&org.account.server_url);
    panes.chat.me = Some(1);
    let _ = panes.sidebar.select(chat::Base::Channel(OPEN), &nowhere());
    let topics = [("night shift", 11), ("timetable", 9), ("", 8)]
        .map(|(name, max_id)| Topic {
            name: name.into(),
            max_id,
        })
        .to_vec();
    // The channel has a chat without a topic, and two threads.
    org.streams[0].topics_policy = Some(topics::Policy::AllowEmptyTopic);
    panes.sidebar.update(sidebar::Message::TopicsLoaded {
        stream_id: OPEN,
        topics: Ok(topics),
    });
    for topic in ["", "timetable", "night shift"] {
        let messages = messages().into_iter().chain(threads());
        let history = chat::Message::HistoryLoaded {
            place: chat::Place::topic(OPEN, topic),
            page: Ok(Page {
                messages: messages.filter(|it| it.topic == topic.into()).collect(),
                has_oldest: true,
                has_newest: true,
            }),
        };
        let open = chat::Base::Channel(OPEN);
        let _ = panes
            .chat
            .update(history, &nowhere(), Some(&open), chat::Pane::Main);
    }
    for message in messages().into_iter().chain(threads()) {
        panes
            .sidebar
            .record(&message, author(message.sender_id == 1));
    }
    for first in threads().into_iter().take(2) {
        let loaded = forum::Message::Loaded(forum::cards::Loaded {
            stream_id: OPEN,
            topic: first.topic.clone(),
            result: Ok(forum::cards::Preview {
                first: Some(Box::new(first)),
                newest: None,
                answers: forum::cards::Answers::default(),
            }),
        });
        let _ = panes.forum.update(loaded, &nowhere(), Some(OPEN));
    }
    panes.forum.record(&threads());
    let topics = posts().into_iter().map(|(topic, _)| topic).collect();
    panes.sidebar.update(sidebar::Message::TopicsLoaded {
        stream_id: FORUM,
        topics: Ok(topics),
    });
    for (topic, mut first) in posts().into_iter().take(3) {
        if topic.max_id == 90 {
            first.reactions.push(Reaction {
                emoji_name: "tada".into(),
                emoji_code: "1f389".into(),
                kind: Kind::Unicode,
                user_id: 1,
            });
        }
        panes.sidebar.record(&first, author(topic.max_id == 80));
        let loaded = forum::Message::Loaded(forum::cards::Loaded {
            stream_id: FORUM,
            topic: topic.name,
            result: Ok(forum::cards::Preview {
                first: Some(Box::new(first)),
                newest: None,
                answers: forum::cards::Answers::default(),
            }),
        });
        let _ = panes.forum.update(loaded, &nowhere(), Some(FORUM));
    }
    panes
        .forum
        .record(posts().iter().skip(3).map(|(_, first)| first));
    org.panes = Some(panes);
    let _ = org.arrange_channel();
    org
}

/// Whether the signed-in user wrote a message.
fn author(is_own: bool) -> Author {
    if is_own {
        Author::Oneself
    } else {
        Author::Other
    }
}

/// The id of the channel with the forum layout.
pub const FORUM: i64 = 2;

/// The topics of the forum with their first messages, sorted by newest
/// activity.
pub fn posts() -> Vec<(Topic, message::Message)> {
    [
        (
            "The Heron takes on water",
            2,
            90,
            NOW - 19 * 60,
            "Two buckets an hour, *only* when the engine runs. See [the photo](https://harbor.example/p/1).",
        ),
        (
            "Paint for the Tern: how many coats does the hull need before the winter storms?",
            4,
            80,
            NOW - DAY,
            "The tin says two. The last crew did four and it still came off at the bow, so I would like to hear from someone who has actually done this before the cold sets in.",
        ),
        ("Spare propeller", 3, 70, NOW - 12 * DAY, "```rust\nlet blades = 3;\n```"),
        ("Oars", 5, 60, NOW - 40 * DAY, "Who has them?"),
    ]
    .into_iter()
    .map(|(name, sender, id, time, text)| {
        let topic = Topic {
            name: name.into(),
            max_id: id,
        };
        let mut first = message(id, sender, name, time, text);
        first.stream_id = Some(FORUM);
        (topic, first)
    })
    .collect()
}

/// The messages in the two threads of the open channel.
pub fn threads() -> Vec<message::Message> {
    vec![
        message(
            9,
            3,
            "timetable",
            START + DAY + 2000,
            "Where does the winter table hang?",
        ),
        message(
            10,
            4,
            "night shift",
            START + DAY + 2400,
            "Who can take the night shift on Friday?",
        ),
        message(
            11,
            1,
            "night shift",
            START + DAY + 2700,
            "I can, if someone else takes Sunday.",
        ),
    ]
}

/// The messages in the chat of the open channel, outside its threads.
pub fn messages() -> Vec<message::Message> {
    let mut messages = vec![
        message(1, 2, "", START, "Ferry times change on Monday."),
        message(
            2,
            2,
            "",
            START + 40,
            "The first boat leaves at `05:40` now, *not* `06:10`. Details are on [the notice board](https://harbor.example/board).",
        ),
        message(
            3,
            3,
            "",
            START + 400,
            "Here is the new table as code:\n\n```rust\n/// Minutes past the hour.\nfn departures(day: Day) -> Vec<u8> {\n    match day {\n        Day::Sunday => vec![10],\n        _ => vec![10, 40], // every half hour\n    }\n}\n```",
        ),
        message(
            4,
            1,
            "",
            START + 900,
            "@_**Teo Marchetti|3** [said](https://harbor.example/#narrow/near/3):\n```quote\nHere is the new table as code\n```\nThanks, that is much easier to read.",
        ),
        message(5, 4, "", START + DAY, "The north light is out again."),
        message(
            6,
            4,
            "",
            START + DAY + 30,
            "@**Ada Novak** can you order a lamp? We need:\n\n- two bulbs\n- one fuse\n\n> Keep the old one for parts",
        ),
        message(
            7,
            1,
            "",
            START + DAY + 700,
            "Ordered. It should be here before the weekend, and the lamp from the south pier can stand in for it meanwhile, because nobody lands there after dark at this time of year anyway.",
        ),
        message(
            8,
            2,
            "",
            START + DAY + 1300,
            "**Perfect**, thank you! \u{1F389}",
        ),
    ];
    for (user_id, emoji_name, emoji_code) in [
        (1, "tada", "1f389"),
        (3, "tada", "1f389"),
        (4, "heart", "2764"),
    ] {
        messages[7].reactions.push(Reaction {
            emoji_name: emoji_name.into(),
            emoji_code: emoji_code.into(),
            kind: Kind::Unicode,
            user_id,
        });
    }
    messages
}

/// A message in the open channel.
pub fn message(
    id: i64,
    sender: i64,
    topic: &str,
    timestamp: i64,
    content: &str,
) -> message::Message {
    message::Message {
        id,
        sender_id: sender,
        stream_id: Some(OPEN),
        people: Vec::new(),
        topic: topic.into(),
        content: content.into(),
        rendered_content: String::new(),
        timestamp,
        sender_full_name: String::new(),
        sender_email: String::new(),
        client: String::new(),
        avatar_url: None,
        reactions: Vec::new(),
        flags: Vec::new(),
    }
}

/// A direct message between these users, who include the sender.
pub fn direct(
    id: i64,
    sender: i64,
    people: &[i64],
    timestamp: i64,
    content: &str,
) -> message::Message {
    message::Message {
        stream_id: None,
        people: people.to_vec(),
        ..message(id, sender, "", timestamp, content)
    }
}

pub fn user(id: i64, name: &str) -> User {
    User {
        id,
        email: format!("{id}@harbor.example"),
        full_name: name.into(),
        avatar_url: None,
        is_bot: false,
        is_active: true,
        role: Role::default(),
        ..canard_model::user::User::default()
    }
}

/// A channel in no folder, where everyone can write.
pub fn channel(id: i64, name: &str, description: &str) -> Stream {
    Stream {
        id,
        name: name.into(),
        description: description.into(),
        invite_only: false,
        is_muted: false,
        color: None,
        topics_policy: None,
        folder_id: None,
        is_archived: false,
        is_pinned: false,
        is_announcements: false,
        is_closed: false,
        notifies_all: None,
        notifies_mentions_of_all: None,
    }
}

/// The API key for the user of [`server`].
pub const KEY: &str = "fa4e0000000000000000000000000008";

/// A new fake server, and a client that is signed in to it.
pub async fn server() -> (fake::Server, Client) {
    let server = fake::Server::start(fake::Community::Tidepool, 0)
        .await
        .expect("a free port");
    let client = Client::new(server.url(), "wren@tidepool.test", KEY);
    (server, client)
}

/// A client of a server that does not answer.
pub fn nowhere() -> Client {
    Client::new("http://127.0.0.1:1", "a@b.example", "none")
}

/// A visitor for link previews that only knows one site, the one of
/// [`external`].
pub fn visitor() -> Visitor {
    Visitor::within(&[("pages.example", Ipv4Addr::LOCALHOST.into())])
}

/// The address of web pages on a host that is not a Zulip server, although the
/// fake server serves them.
pub fn external(server: &fake::Server) -> Url {
    let mut url = Url::parse(server.url()).expect("a server has an address");
    url.set_host(Some("pages.example")).expect("a name");
    url.join("/pages/").expect("a path")
}

/// Everything that is logged while `act` runs.
pub fn logged(act: impl FnOnce()) -> String {
    struct Log(mpsc::Sender<Vec<u8>>);

    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            // After `act`, nobody reads the log any more.
            let _ = self.0.send(bytes.to_vec());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let (sender, pieces) = mpsc::channel();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || Log(sender.clone()))
        .finish();
    tracing::subscriber::with_default(subscriber, act);
    let bytes = pieces.try_iter().flatten().collect();
    String::from_utf8(bytes).unwrap()
}

/// The error of a request that got no response.
pub fn lost() -> canard_client::Error {
    canard_client::Error::Missing("answer")
}
