//! The threads of a channel that has a chat: where each starts in it, the list
//! of all, and the beginning of a new one.

use canard_model::message;
use canard_model::topic::Topic;
use ui::component::{Tone, avatar, context, notice, thread};
use ui::content::text_editor;
use ui::interaction::sensor;
use ui::{Element, Widget};

use super::chat::{self, Place, content, open, time};
use super::context::Target;
use super::forum::cards::{Answers, Cards, Post};
use super::stream::layouts::View;
use super::stream::{self, Listing};
use super::{App, forum, name};
use crate::org::Org;

/// How many cards are added each time the last one scrolls into view.
const PAGE: usize = 40;
/// Threads without a message for this long are listed as older ones.
const OLD: i64 = 30 * time::DAY;
/// How many people a card shows.
const FACES: usize = 5;
/// How far outside the list a card starts to load.
const AHEAD: f32 = 200.0;

/// What happens to the threads of the open channel.
#[derive(Debug, Clone)]
pub enum Message {
    /// Open the list, or close it.
    List(bool),
    /// Filter it by a name.
    Find(String),
    /// Go to a thread.
    Open(String),
    /// The last card scrolled into view.
    More,
    /// Start a thread.
    Compose,
    /// Put the new thread away. What was written stays.
    Leave,
    /// This person came into view.
    Seen(i64),
    /// The same as in a forum: cards that load, and what is written.
    Forum(forum::Message),
}

/// What the parent has to do.
pub enum Instruction {
    /// Open this thread in place of the chat.
    Open(String),
    /// Make room beside the chat for a new thread.
    Compose,
    /// Load the picture of a person.
    RequestAvatar(i64),
    Forum(forum::Message),
}

/// The open list.
struct List {
    /// What the names are filtered by.
    words: String,
    /// How many cards are laid out.
    shown: usize,
}

/// What is shown of the threads, besides those in the chat itself.
#[derive(Default)]
pub struct State {
    list: Option<List>,
    is_composing: bool,
}

impl State {
    /// Whether the list is open.
    pub fn is_listed(&self) -> bool {
        self.list.is_some()
    }

    /// Whether a new thread is being written.
    pub fn is_composing(&self) -> bool {
        self.is_composing
    }

    /// Close the list and the new thread.
    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Write a new thread.
    pub fn compose(&mut self) {
        self.is_composing = true;
    }

    /// Put the new thread away.
    pub fn leave(&mut self) {
        self.is_composing = false;
    }

    /// React to a message.
    pub fn update(&mut self, message: Message) -> Option<Instruction> {
        match message {
            Message::List(is_open) => {
                self.list = is_open.then(|| List {
                    words: String::new(),
                    shown: PAGE,
                });
                None
            }
            Message::Find(words) => {
                if let Some(list) = &mut self.list {
                    list.words = words;
                    list.shown = PAGE;
                }
                None
            }
            Message::More => {
                if let Some(list) = &mut self.list {
                    list.shown += PAGE;
                }
                None
            }
            Message::Open(topic) => {
                self.list = None;
                Some(Instruction::Open(topic))
            }
            Message::Compose => {
                self.list = None;
                self.is_composing = true;
                Some(Instruction::Compose)
            }
            Message::Leave => {
                self.is_composing = false;
                None
            }
            Message::Seen(user_id) => Some(Instruction::RequestAvatar(user_id)),
            Message::Forum(message) => {
                if matches!(
                    message,
                    forum::Message::Context(_) | forum::Message::Arrange { .. }
                ) {
                    self.list = None;
                }
                Some(Instruction::Forum(message))
            }
        }
    }
}

/// A thread whose start is known.
#[derive(Clone, Copy)]
pub struct Thread<'a> {
    pub name: &'a str,
    pub first: &'a message::Message,
    /// The newest message, which can be the first.
    pub latest: &'a message::Message,
    answers: Option<&'a Answers>,
}

impl Thread<'_> {
    /// How many messages it has.
    pub fn count(&self) -> String {
        self.answers.map(Answers::messages).unwrap_or_default()
    }
}

/// The threads of a channel whose start is known, in the order they began.
/// `home` is the topic that is its own chat.
pub fn started<'a>(app: &'a App, stream_id: i64, home: &str) -> Vec<Thread<'a>> {
    let topics = app.streams.listing(stream_id).topics().iter();
    let threads = topics
        .filter(|topic| topic.name != home)
        .filter_map(|topic| {
            let name = topic.name.as_str();
            let Post::Ready(Some(first)) = app.forum.cards.post(stream_id, name)? else {
                return None;
            };
            let latest = app.forum.cards.latest(stream_id, name);
            Some(Thread {
                name,
                first,
                latest: latest.filter(|it| it.id > first.id).unwrap_or(first),
                answers: app.forum.cards.answers(stream_id, name),
            })
        });
    let mut threads: Vec<Thread<'a>> = threads.collect();
    threads.sort_by_key(|thread| thread.first.id);
    threads
}

/// The threads whose start can be near what is in view of the chat in `place`,
/// the last active first. Any that was active since can have started there,
/// but no more are looked for at a time than fit.
pub fn near<'a>(
    chat: &chat::State,
    cards: &Cards,
    place: &Place,
    topics: &'a [Topic],
) -> Vec<&'a Topic> {
    /// How many are looked for besides one for each message.
    const LEAST: usize = 10;

    let (Some(open), Some((near, below))) = (place.as_topic(), chat.near(place)) else {
        return Vec::new();
    };
    let is_near = |topic: &&Topic| {
        topic.name != open.name
            && topic.max_id >= *near.start()
            && match cards.post(open.stream_id, &topic.name) {
                Some(Post::Ready(first)) => first.as_ref().is_some_and(|it| near.contains(&it.id)),
                Some(Post::Loading | Post::Failed) | None => true,
            }
    };
    let mut topics: Vec<&Topic> = topics.iter().filter(is_near).collect();
    topics.sort_by_key(|topic| std::cmp::Reverse(topic.max_id));
    topics.truncate(LEAST + below);
    topics
}

/// Who wrote a message, and in which color their name is.
pub fn author<'a>(
    org: &'a Org,
    message: &'a message::Message,
    names: name::Style,
) -> (&'a str, Tone) {
    let user = org.person(message.sender_id);
    let name = user.map_or(&message.sender_full_name, |user| &user.full_name);
    (name, names.tone(message.sender_id, user))
}

/// The same, with their picture.
pub fn person<'a>(
    org: &'a Org,
    message: &'a message::Message,
    names: name::Style,
) -> thread::Person<'a> {
    let (name, tone) = author(org, message, names);
    let picture = super::avatar::picture(&org.avatar_cache, message.sender_id);
    thread::person(avatar(message.sender_id, name).picture(picture), name, tone)
}

/// The list of the threads of a channel at the time `now`, with this `height`.
pub fn list<'a>(
    app: &'a App,
    channel: open::Channel<'a>,
    org: &'a Org,
    names: name::Style,
    now: i64,
    height: f32,
) -> Element<'a, Message> {
    let stream_id = channel.stream.id;
    let list = app.threads.list.as_ref();
    let words = list.map_or("", |list| list.words.as_str());
    let shown = list.map_or(PAGE, |list| list.shown);
    let can_create = channel.is_read_only().is_none();
    let sought = words.trim().to_lowercase();
    let home = channel.shape.home();
    let as_posts = Message::Forum(forum::Message::Arrange {
        stream_id,
        view: Some(View::Posts(app.streams.layouts.of(stream_id))),
    });
    let topics = match app.streams.listing(stream_id) {
        Listing::Known(topics) => topics,
        Listing::Loading => &[],
        Listing::Failed => {
            let retry = Message::Forum(forum::Message::Reload);
            let problem = notice::problem("Couldn't load threads.", retry);
            let rows = vec![problem];
            let list = thread::list(words, Message::Find, Message::List(false), rows, height);
            return list.on_posts(as_posts).into();
        }
    };
    let topics = topics.iter().filter(|topic| Some(&*topic.name) != home);
    let mut topics: Vec<&Topic> = topics
        .filter(|topic| topic.name.to_lowercase().contains(&sought))
        .collect();
    // Ids grow with time.
    topics.sort_by_key(|topic| std::cmp::Reverse(topic.max_id));
    let joined = app.streams.joined.recent(stream_id, now);
    let activity = |topic: &Topic| app.forum.cards.activity(stream_id, &topic.name);
    // The newest thread known to be old, after which all are.
    let first_old = topics
        .iter()
        .position(|topic| activity(topic).is_some_and(|time| now.saturating_sub(time) > OLD));
    let older = topics.split_off(first_old.unwrap_or(topics.len()));
    let (joined, active): (Vec<&Topic>, Vec<&Topic>) = topics
        .into_iter()
        .partition(|topic| joined.contains(&topic.name.as_str()));
    let threads = |count: usize| if count == 1 { "thread" } else { "threads" };
    let groups = [
        (
            format!("{} joined {}", joined.len(), threads(joined.len())),
            joined,
            false,
        ),
        (String::new(), active, false),
        ("older threads".to_owned(), older, true),
    ];
    let others = if groups[0].1.is_empty() { "" } else { "other " };
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut first = None;
    let mut left = shown;
    for (heading, topics, is_old) in groups {
        if topics.is_empty() || left == 0 {
            continue;
        }
        let count = topics.len();
        rows.push(thread::heading(if heading.is_empty() {
            format!("{count} {others}active {}", threads(count))
        } else {
            heading
        }));
        for topic in topics.into_iter().take(left) {
            first = first.or(Some(&topic.name));
            left -= 1;
            let card = card(app, topic, stream_id, is_old, org, names, now);
            rows.push(if left == 0 {
                let last = sensor(card).key(shown);
                last.on_show(|_| Message::More).boxed()
            } else {
                card
            });
        }
    }
    let is_empty = rows.is_empty();
    let list = thread::list(words, Message::Find, Message::List(false), rows, height)
        .on_enter(
            first
                .filter(|_| !sought.is_empty())
                .cloned()
                .map(Message::Open),
        )
        .on_create(can_create.then_some(Message::Compose))
        .on_posts(as_posts);
    if !is_empty {
        return list.into();
    }
    list.nothing(match app.streams.listing(stream_id) {
        Listing::Loading => "Loading...",
        _ if !sought.is_empty() => "No threads found.",
        _ if can_create => "Start one to talk about something without filling the chat.",
        _ => "Nobody has started one yet.",
    })
    .into()
}

/// A thread in the list, which loads while it is in sight.
fn card<'a>(
    app: &'a App,
    topic: &'a Topic,
    stream_id: i64,
    is_old: bool,
    org: &'a Org,
    names: name::Style,
    now: i64,
) -> Element<'a, Message> {
    let name = topic.name.as_str();
    let place = Place::topic(stream_id, name);
    let tally = org.tally(&place);
    let cards = &app.forum.cards;
    let card = thread::card(stream::topic_name(name), Message::Open(name.to_owned()))
        .unread(tally.is_unread)
        .mentions(tally.mentions)
        .open(app.chat.selected_topic.as_deref() == Some(name));
    let card = match cards.post(stream_id, name) {
        Some(Post::Ready(Some(first))) => {
            let latest = cards.latest(stream_id, name).unwrap_or(first);
            let ago = time::ago(latest.timestamp, now);
            let people = cards.people(stream_id, name);
            let more = people.len().saturating_sub(FACES);
            let faces = people.into_iter().take(FACES).map(|id| {
                let picture = super::avatar::picture(&org.avatar_cache, id);
                let face = avatar(id, org.name_of(id).unwrap_or_default());
                let face = Element::from(face.picture(picture).size(thread::FACE));
                let seen = sensor(face).key(id);
                seen.on_show(move |_| Message::Seen(id)).boxed()
            });
            let card = card.people(faces.collect(), more);
            if is_old {
                card.started(person(org, first, names), ago)
            } else {
                let words = content::gist(
                    &latest.content,
                    &org.account.server_url,
                    &org.emoji.catalog.standard,
                );
                card.latest(person(org, latest, names), words, ago)
            }
        }
        Some(Post::Failed | Post::Ready(None)) => card.missing(),
        Some(Post::Loading) | None => card,
    };
    let forum = |message| Message::Forum(message);
    let menu = forum(forum::Message::Context(Target::Topic(place)));
    let card = context::target(card, menu);
    let shown = topic.clone();
    sensor(Element::from(card))
        .key(topic.name.clone())
        .anticipate(AHEAD)
        .on_show(move |_| forum(forum::Message::Show(shown.clone())))
        .on_hide(forum(forum::Message::Hide(topic.name.clone())))
        .boxed()
}

/// Where a new thread of a channel is written, once that began.
pub fn form<'a>(app: &'a App, stream_id: i64) -> Option<Element<'a, Message>> {
    let draft = app.forum.draft(stream_id)?;
    let write = |action: text_editor::Action| Message::Forum(forum::Message::Write(action));
    let form = thread::form(
        draft.title(),
        |name| Message::Forum(forum::Message::Title(name)),
        draft.content(),
        write,
        Message::Leave,
    );
    let listing = app.streams.listing(stream_id);
    let (on_submit, error) = match listing {
        Listing::Known(topics) if draft.is_taken(topics) => {
            (None, Some("A thread with this name already exists."))
        }
        Listing::Failed => (
            Some(forum::Message::Reload),
            Some("Couldn't check the name. Press Enter to try again."),
        ),
        Listing::Loading => (None, draft.error()),
        Listing::Known(_) => {
            let publish = draft.has_words().then_some(forum::Message::Publish);
            (publish, draft.error())
        }
    };
    let form = form.on_submit(on_submit.map(Message::Forum)).error(error);
    Some(form.into())
}
