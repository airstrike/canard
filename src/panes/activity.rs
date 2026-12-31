//! Recent and Feed share one history of this server's channel messages.
//! Browsing either of them leaves unread state and the open chat alone.

mod history;

use std::sync::Arc;

use canard_client::api::message::{Anchor, Page, Range};
use canard_client::error::Error;
use canard_client::event_queue::Event;
use canard_client::{Client, api};
use ui::component::{activity, avatar, conversation, message, search, text, window};
use ui::content::markdown;
use ui::runtime::Task;
use ui::{Action, Element};

use super::channel;
use super::chat::{Place, Settings, time};
use crate::org::Org;
use crate::org::emoji::catalog::Standard;
use crate::org::linkifier;

#[derive(Debug, Clone)]
pub enum Message {
    Filter(String),
    Unread(bool),
    More,
    Loaded {
        request: u64,
        page: Result<Page, Error>,
    },
    Open {
        place: Place,
        id: Option<i64>,
    },
    Link(markdown::Uri),
    AtEnd(bool),
    Far(bool),
    Latest,
}

pub enum Instruction {
    Follow(markdown::Uri),
    Open { place: Place, id: Option<i64> },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum View {
    Recent,
    Feed,
}

#[derive(Default)]
pub struct State {
    active: Option<View>,
    recent: Filter,
    feed: Filter,
    unread_only: bool,
    away: bool,
    far: bool,
    history: history::State,
    oldest: Option<i64>,
    load: Load,
    asked: u64,
    /// Replay edits and deletions that raced the current page request.
    pending: Vec<Event>,
}

impl State {
    pub fn enter(&mut self, view: View, client: &Client) -> Task<Message> {
        self.active = Some(view);
        if view == View::Feed {
            self.away = false;
            self.far = false;
        }
        if self.asked == 0 {
            self.ask(client)
        } else {
            Task::none()
        }
    }

    /// After reconnecting, the old history can have gaps or deleted messages.
    pub fn resume(&mut self, client: &Client) -> Task<Message> {
        if self.active.is_none() {
            return Task::none();
        }
        self.oldest = None;
        self.history.clear();
        self.load = Load::More;
        self.ask(client)
    }

    pub fn reread(&mut self, emoji: &Arc<Standard>, linkifiers: &Arc<linkifier::List>) {
        self.history.reread(emoji, linkifiers);
    }

    pub fn follow(&mut self, event: &Event) {
        if self.active.is_none()
            || !matches!(
                event,
                Event::Message(_) | Event::UpdateMessage { .. } | Event::DeleteMessage { .. }
            )
        {
            return;
        }
        let loading = matches!(self.load, Load::Loading(_));
        if loading && !matches!(event, Event::Message(_)) {
            self.pending.push(event.clone());
        }
        if let Some(oldest) = self.history.follow(event, loading) {
            self.oldest = Some(oldest);
            self.load = Load::More;
        }
    }

    pub fn update(&mut self, message: Message, client: &Client) -> Action<Instruction, Message> {
        match message {
            Message::Filter(words) => match self.active {
                Some(View::Recent) => self.recent.set(words),
                Some(View::Feed) => self.feed.set(words),
                None => {}
            },
            Message::Unread(value) => self.unread_only = value,
            Message::More => return Action::task(self.ask(client)),
            Message::Loaded { request, page } => {
                if self.load != Load::Loading(request) {
                    return Action::none();
                }
                let pending = std::mem::take(&mut self.pending);
                self.load = match page {
                    Ok(page) => {
                        let first = self.history.extend(page.messages, &pending);
                        let done = page.has_oldest || first.is_none() || first == self.oldest;
                        self.oldest = first.or(self.oldest);
                        if done { Load::Done } else { Load::More }
                    }
                    Err(error) => {
                        tracing::warn!("Could not load activity: {error}");
                        Load::Failed
                    }
                };
            }
            Message::Open { place, id } => {
                return Action::instruction(Instruction::Open { place, id });
            }
            Message::Link(uri) => return Action::instruction(Instruction::Follow(uri)),
            Message::AtEnd(at_end) => self.away = !at_end,
            Message::Far(far) => self.far = far,
            Message::Latest => return Action::task(conversation::scroll_to_end(FEED)),
        }
        Action::none()
    }

    fn ask(&mut self, client: &Client) -> Task<Message> {
        if matches!(self.load, Load::Loading(_) | Load::Done) {
            return Task::none();
        }
        self.asked += 1;
        let request = self.asked;
        self.load = Load::Loading(request);
        self.pending.clear();
        self.history.reader.server = client.base_url().to_owned();
        let anchor = self.oldest.map_or(Anchor::Newest, Anchor::Message);
        let client = client.clone();
        Task::perform(
            async move {
                let narrow =
                    serde_json::json!([api::message::channels_filter(&client)]).to_string();
                let range = Range {
                    anchor,
                    ..Range::newest(&narrow, 100)
                };
                api::message::get(&client, range).await
            },
            move |page| Message::Loaded { request, page },
        )
    }
}

const FEED: &str = "activity feed";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Load {
    #[default]
    More,
    Loading(u64),
    Failed,
    Done,
}

#[derive(Default)]
struct Filter {
    words: String,
    needle: String,
}

impl Filter {
    fn set(&mut self, words: String) {
        self.needle = words.trim().to_lowercase();
        self.words = words;
    }

    fn matches(&self, name: &str) -> bool {
        self.needle.is_empty() || name.to_lowercase().contains(&self.needle)
    }

    fn matches_source(&self, source: &activity::Source<'_, Message>) -> bool {
        self.matches(source.channel) || self.matches(source.topic)
    }
}

/// The field that filters Recent or Feed.
pub fn field(state: &State, view: View) -> Element<'_, Message> {
    let (hint, filter) = match view {
        View::Recent => ("Filter conversations", &state.recent),
        View::Feed => ("Filter messages", &state.feed),
    };
    let submit = Message::Filter(filter.words.clone());
    search::field(hint, &filter.words, Message::Filter, submit)
        .on_close(clear(state, view))
        .into()
}

/// The message that clears the filter of Recent or Feed. `None` if nothing is
/// filtered.
pub fn clear(state: &State, view: View) -> Option<Message> {
    let filter = match view {
        View::Recent => &state.recent,
        View::Feed => &state.feed,
    };
    (!filter.words.is_empty()).then(|| Message::Filter(String::new()))
}

/// The conversations of Recent or the messages of Feed, below the header.
pub fn view<'a>(
    state: &'a State,
    view: View,
    org: &'a Org,
    settings: Settings<'_>,
) -> Element<'a, Message> {
    match view {
        View::Recent => recent(state, org, settings),
        View::Feed => feed(state, org, settings),
    }
}

fn recent<'a>(state: &'a State, org: &'a Org, settings: Settings<'_>) -> Element<'a, Message> {
    let mut rows = Vec::new();
    for group in &state.history.recent {
        let entry = &state.history.messages[&group.last];
        let Some(source) = source(org, settings.channels, &entry.place) else {
            continue;
        };
        let unread = org.unread.count_in(&entry.place);
        if state.unread_only && unread == 0 {
            continue;
        }
        let sender = org
            .name_of(entry.raw.sender_id)
            .unwrap_or(&entry.raw.sender_full_name);
        let filter = &state.recent;
        if !filter.matches_source(&source)
            && !filter.matches(sender)
            && !entry.text.words.contains(&filter.needle)
            && !group
                .authors
                .iter()
                .any(|id| org.name_of(*id).is_some_and(|name| filter.matches(name)))
        {
            continue;
        }
        let mut people = Vec::new();
        if !settings.is_compact {
            for &id in &group.authors {
                let face = avatar(id, org.name_of(id).unwrap_or(sender))
                    .size(22.0)
                    .picture(super::avatar::picture(&org.avatar_cache, id));
                people.push(face.into());
            }
        }
        let time = if settings.hides_timestamps {
            String::new()
        } else {
            time::short(entry.raw.timestamp, settings.now)
        };
        let open = Message::Open {
            place: entry.place.clone(),
            id: None,
        };
        rows.push(activity::recent(
            source,
            format!("{sender}: {}", entry.text.summary),
            time,
            unread,
            org.unread.mentions(&entry.place) > 0,
            people,
            open,
        ));
    }
    let filters = activity::filters(
        rows.len(),
        state.unread_only,
        Message::Unread(!state.unread_only),
    );
    if rows.is_empty() {
        let words = if state.unread_only {
            "No unread conversations"
        } else {
            "No conversations found"
        };
        rows.push(empty(state.load, words));
    } else if let Some(more) = progress(state.load) {
        rows.push(more);
    }
    window::with_header(filters, activity::list(rows))
}

fn feed<'a>(state: &'a State, org: &'a Org, settings: Settings<'_>) -> Element<'a, Message> {
    let mut items = Vec::new();
    let mut previous: Option<&history::Entry> = None;
    let entries = state.history.messages.values().filter_map(|entry| {
        let source = source(org, settings.channels, &entry.place)?;
        let raw = &entry.raw;
        let sender = org.person(raw.sender_id);
        let name = sender.map_or(&raw.sender_full_name, |user| &user.full_name);
        let matches = state.feed.matches_source(&source)
            || state.feed.matches(name)
            || entry.text.words.contains(&state.feed.needle);
        matches.then_some((entry, source, sender, name))
    });
    let mut entries = entries.peekable();
    while let Some((entry, source, sender, name)) = entries.next() {
        let raw = &entry.raw;
        let open = Message::Open {
            place: entry.place.clone(),
            id: Some(raw.id),
        };
        let body =
            entry
                .text
                .body
                .view(org, settings.theme, settings.palette, false, Message::Link);
        let new_day =
            previous.is_none_or(|it| time::day(it.raw.timestamp) != time::day(raw.timestamp));
        let new_source = new_day || previous.is_none_or(|it| it.place != entry.place);
        let starts_group = settings.is_compact
            || new_source
            || entry.text.reply.is_some()
            || previous.is_none_or(|it| {
                it.raw.sender_id != raw.sender_id
                    || raw.timestamp.saturating_sub(it.raw.timestamp) >= super::chat::GROUP_SECONDS
            });
        let mut post = message::post(body);
        if starts_group {
            let author = if settings.is_compact {
                message::compact(name)
            } else {
                let face = avatar(raw.sender_id, name)
                    .picture(super::avatar::picture(&org.avatar_cache, raw.sender_id));
                message::author(name, face.into())
            }
            .tone(settings.names.tone(raw.sender_id, sender))
            .app(sender.is_some_and(|user| user.is_bot));
            post = post.author(author);
        }
        if starts_group || settings.hides_timestamps {
            post = post.time(settings.time(raw.timestamp), settings.hides_timestamps);
        }
        if let Some(reply) = &entry.text.reply {
            let (quote, link) = super::chat::quote(reply, None, org, settings);
            post = post.reply(quote, link.map(Message::Link));
        }
        if !entry.text.body.pictures.is_empty() {
            let files = entry
                .text
                .body
                .pictures
                .iter()
                .map(|it| text::small(&it.name).into());
            post = post.pictures(Some(activity::stack(files)));
        }
        let day = new_day.then(|| conversation::day(time::date(raw.timestamp, settings.now)));
        let origin = new_source.then(|| activity::origin(source, open.clone()));
        let message = activity::jump(post.into(), open, entries.peek().is_none());
        let row = activity::stack(day.into_iter().chain(origin).chain([message]));
        items.push(conversation::item(raw.id.cast_unsigned(), row));
        previous = Some(entry);
    }
    if items.is_empty() {
        return empty(state.load, "No messages found");
    }
    if let Some(more) = progress(state.load) {
        items.insert(0, conversation::item(u64::MAX, more));
    }
    conversation::list(
        FEED,
        items,
        conversation::Opening::End,
        conversation::End {
            is_followed: !state.away,
            has_button: state.far,
            has_composer: false,
        },
        |viewport| Message::AtEnd(viewport.is_at_end),
        Message::Far,
        Message::Latest,
    )
}

/// The channel and topic of a message in Recent or Feed. `None` if it is a
/// direct message, or if the topic is muted or the channel is gone.
fn source<'a>(
    org: &'a Org,
    channels: channel::Style,
    place: &'a Place,
) -> Option<activity::Source<'a, Message>> {
    let topic = place.as_topic()?;
    if org.is_muted(place) {
        return None;
    }
    let stream = org.streams.iter().find(|it| it.id == topic.stream_id)?;
    Some(activity::Source {
        channel: &stream.name,
        color: channels.color(stream),
        topic: org.spelled(topic.stream_id, &topic.name).as_str(),
        open_channel: Message::Open {
            place: Place::channel(topic.stream_id),
            id: None,
        },
    })
}

fn progress(load: Load) -> Option<Element<'static, Message>> {
    match load {
        Load::More => Some(activity::more(Message::More)),
        Load::Loading(_) => Some(search::searching()),
        Load::Failed => Some(conversation::problem(
            "Could not load messages.",
            Message::More,
        )),
        Load::Done => None,
    }
}

fn empty(load: Load, words: &'static str) -> Element<'static, Message> {
    let title = activity::empty(words);
    match progress(load) {
        Some(body) if load == Load::More => activity::stack([title, body]),
        Some(body) => body,
        None => title,
    }
}

#[cfg(test)]
mod tests;
