//! What an organization shows once its server has answered: its channels, the
//! open one, and what goes on between them.

pub mod avatar;
pub mod chat;
pub mod context;
pub mod delivery;
pub mod direct;
pub mod forum;
pub mod gallery;
pub mod header;
mod hearing;
pub mod members;
pub mod menu;
pub mod name;
pub mod profile;
pub mod reacted;
pub(crate) mod relocation;
mod saved;
pub mod search;
pub mod settings;
pub mod stream;
pub mod thread;
pub mod typing;
mod unsent;

use std::collections::HashSet;
use std::slice;
use std::time::Instant;

use canard_client::api::search::Scope;
use canard_client::{Client, event_queue, upload};
use canard_model::message;
use canard_model::people::People;
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use ui::component::{self, window};
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use self::chat::content;
use self::gallery::Gallery;
use self::reacted::Reacted;
use self::relocation::{Relocation, Topic};
use crate::appearance;
use crate::notification;
use crate::org;
use crate::org::hearing::Wish;
use crate::update;

pub use saved::Saved;

/// What happens on the main screen.
#[derive(Debug, Clone)]
pub enum Message {
    Stream(stream::Message),
    Chat(chat::Message),
    /// The same of the thread beside the channel.
    Beside(chat::Message),
    Forum(forum::Message),
    Threads(thread::Message),
    Settings(settings::Message),
    Menu(menu::Message),
    Gallery(gallery::Message),
    Header(header::Message),
    Search(search::Message),
    Context(context::Message),
    /// The card of a person.
    Profile(profile::Message),
    /// The dialog with everyone who reacted to a message.
    Reacted(reacted::Message),
    Typing(typing::Message),
    /// Close the members, or a search, on top of the conversation.
    LeaveMembers,
    /// Go to a place from somewhere else, see [`App::pane_for`].
    Visit(chat::Place),
    /// The same, to one of its messages.
    GoTo {
        place: chat::Place,
        id: i64,
    },
    /// The border of the thread beside the channel is dragged.
    Drag(window::Drag),
    /// Mark the open place as read, unless something is there to close or to
    /// cancel first.
    Escape,
}

/// Instructions that `App` cannot handle alone and bubble up to the parent.
///
/// Realm-scoped state (users, presence, avatar cache, identity info) lives
/// on [`crate::org::Org`]; anything that needs it must reach the parent.
pub enum Instruction {
    /// Load the avatar for a user. The org owns the cache + user list.
    AvatarRequest(i64),
    /// Change how the whole app looks.
    Appearance(appearance::Message),
    /// About new versions of the app.
    Update(update::Message),
    /// Change what goes for notifications.
    Notification(notification::setting::Change),
    /// Forget what is in memory of the previews of websites, everywhere.
    ForgetSites,
    /// Choose how much to hear of a place. The org knows which are muted.
    Hear(chat::Place, Visibility),
    /// Choose what to be notified of.
    Wish(Wish),
    /// Bring this organization to the front.
    Come,
    /// Collapse every group of channels. The org knows which there are.
    CollapseGroups,
    /// Go where a link leads. The org knows which places there are.
    Follow(String),
    /// Mark a place as read. The org knows what is unread there.
    Read(chat::Place),
    /// Edit the last message of one's own in a pane. The org knows whether
    /// that is allowed.
    EditLast(chat::Pane),
    /// Put the address of the server on the clipboard.
    CopyAddress,
    /// Show the server in the browser.
    OpenInBrowser,
    /// Forget the account that the org is used with.
    SignOut,
    /// A stream's topic list was just (re)loaded. The parent updates
    /// `org.topic_counts` and persists the cache.
    TopicsUpdated { stream_id: i64, count: usize },
    /// What the cache holds of the app changed.
    Persist,
}

/// The panes of an open organization, without what is known of the organization
/// itself, which its [`crate::org::Org`] has.
pub struct App {
    pub streams: stream::State,
    pub chat: chat::State,
    pub forum: forum::State,
    pub threads: thread::State,
    pub settings: settings::State,
    pub gallery: Gallery,
    pub members: members::State,
    pub search: search::State,
    pub context: context::State,
    pub typing: typing::State,
    /// Who a direct conversation is with, beside it. That is hidden and shown
    /// in all organizations at once.
    pub profile: members::State,
    /// Whose card is open over the window.
    pub card: Option<profile::Card>,
    /// Whose reactions are listed over the window.
    reacted: Option<Reacted>,
    /// The channel that is open below a direct conversation.
    below: Option<chat::Spot>,
    /// How wide the topic beside a channel was made.
    beside: Option<f32>,
    /// The place that was opened again after a restart.
    restored: Option<chat::Place>,
    /// Whether it is not known yet if that is still there.
    is_unsure: bool,
}

/// What a channel opens to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Front {
    /// The topic that is its own chat.
    Chat(String),
    /// The messages of all its topics. The one for messages without a topic is
    /// `unnamed`, where it allows them.
    Unrolled {
        unnamed: Option<String>,
    },
    Posts,
    /// Its topics are still loading.
    Unknown,
}

impl From<stream::Shape<'_>> for Front {
    fn from(shape: stream::Shape<'_>) -> Self {
        match shape {
            stream::Shape::Chat { home, .. } => Self::Chat(home.to_owned()),
            stream::Shape::Unrolled { unnamed } => Self::Unrolled {
                unnamed: unnamed.map(str::to_owned),
            },
            stream::Shape::Posts => Self::Posts,
            stream::Shape::Unknown => Self::Unknown,
        }
    }
}

impl App {
    /// Build a fresh `App` holding only UI state. Realm-scoped data
    /// (users, streams, presence, avatars) lives on the parent `Org`.
    pub fn new(server: &str) -> Self {
        Self {
            streams: stream::State::new(),
            chat: chat::State::new(server),
            forum: forum::State::new(),
            threads: thread::State::default(),
            settings: settings::State::default(),
            gallery: Gallery::default(),
            members: members::State::default(),
            search: search::State::default(),
            context: context::State::default(),
            typing: typing::State::default(),
            profile: members::State::default(),
            card: None,
            reacted: None,
            below: None,
            beside: None,
            restored: None,
            is_unsure: false,
        }
    }

    /// An `App` that goes on with what the cache kept.
    pub fn restored(server: &str, saved: Saved) -> Self {
        let mut app = Self::new(server);
        app.streams.joined = saved.joined;
        app.streams.collapsed = saved.collapsed;
        app.streams.hides_muted = saved.hides_muted;
        app.members = members::State::new(saved.hides_members);
        app.beside = saved.beside;
        app.chat.reactions.favorites = saved.favorites;
        app.streams.layouts = saved.layouts.into();
        app
    }

    /// What the cache keeps.
    pub fn saved(&self) -> Saved {
        Saved {
            joined: self.streams.joined.clone(),
            collapsed: self.streams.collapsed.clone(),
            hides_muted: self.streams.hides_muted,
            hides_members: self.members.is_hidden,
            beside: self.beside,
            favorites: self.chat.reactions.favorites.clone(),
            layouts: Vec::new(),
        }
    }

    /// React to a message.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        let (place, main) = (self.place(), self.main_place());
        let action = self.apply(message, client);
        // What loads for a place is of no use at another. A channel stays
        // while its topics are opened beside it.
        if self.main_place() != main {
            self.gallery.leave();
        }
        if self.place() != place {
            self.members.leave();
            self.profile.leave();
            self.search.put_away();
            self.card = None;
            self.reacted = None;
        }
        if self.chat.pane() == chat::Pane::Beside {
            // The thread takes the place of what was found.
            self.search.close();
            self.threads.leave();
        }
        let channel = self.streams.channel();
        if channel.and_then(|id| self.forum.draft(id)).is_none() {
            self.threads.leave();
        }
        self.keep_reacted();
        action
    }

    fn apply(&mut self, message: Message, client: Option<&Client>) -> Action<Instruction, Message> {
        match message {
            Message::Gallery(msg) => Action::task(self.look(msg, client)),
            Message::Typing(msg) => {
                Action::task(self.typing.update(msg, client).map(Message::Typing))
            }
            Message::LeaveMembers => {
                self.members.leave();
                self.profile.leave();
                self.search.put_away();
                Action::none()
            }
            Message::Search(msg) => {
                if matches!(msg, search::Message::Open(_)) {
                    // It takes the place of a topic and of the members.
                    self.close_beside();
                    self.members.leave();
                    self.profile.leave();
                }
                let action = self.search.update(msg, client);
                let task = action.task.map(Message::Search);
                match action.instruction {
                    Some(search::Instruction::GoTo { place, id }) => {
                        let went = self.go_to(place, id, client);
                        Action::task(Task::batch([task, went]))
                    }
                    None => Action::task(task),
                }
            }
            Message::Header(msg) => match msg {
                header::Message::Leave => Action::task(self.chat.go_up().map(Message::Chat)),
                header::Message::LinkClicked(link) => {
                    Action::instruction(Instruction::Follow(link))
                }
                header::Message::LeaveBeside => {
                    self.close_beside();
                    Action::none()
                }
                header::Message::Threads(msg) => self.apply(Message::Threads(msg), client),
                header::Message::Context(target) => self.open_menu(target),
                header::Message::Search(msg) => self.apply(Message::Search(msg), client),
                header::Message::Menu(msg) => self.command(msg, client),
                header::Message::ToggleMembers(room) => {
                    let is_taken = self.has_beside() || self.search.is_shown(room);
                    if is_taken {
                        // They take their place back.
                        self.close_beside();
                        self.search.close();
                    }
                    let shown = match self.streams.people() {
                        Some(_) => &mut self.profile,
                        None => &mut self.members,
                    };
                    if is_taken {
                        shown.show(room);
                    } else {
                        shown.toggle(room);
                    }
                    Action::instruction(Instruction::Persist)
                }
            },
            Message::Context(msg) => self.command(msg, client),
            Message::Profile(msg) => self.tell(msg, client),
            Message::Reacted(msg) => match msg {
                reacted::Message::Select(emoji) => {
                    if let Some(reacted) = &mut self.reacted {
                        reacted.emoji = emoji;
                    }
                    Action::none()
                }
                reacted::Message::Seen(id) => Action::instruction(Instruction::AvatarRequest(id)),
                reacted::Message::Profile { id, reach } => {
                    self.tell(profile::Message::Open { id, reach }, client)
                }
                reacted::Message::Close => {
                    self.card = None;
                    self.reacted = None;
                    Action::none()
                }
            },
            Message::Escape => {
                let over = window::Room::Over;
                if self.search.is_shown(over)
                    || self.members.is_shown(over)
                    || self.profile.is_shown(over)
                {
                    return self.apply(Message::LeaveMembers, client);
                }
                if self.is_covered() {
                    return Action::none();
                }
                if self.threads.is_composing() {
                    self.threads.leave();
                    return Action::none();
                }
                let pane = self.chat.pane();
                let open = self.streams.selected.as_ref();
                let place = open.map(|open| self.chat.written_in(pane, open));
                if let Some(cancel) = place.and_then(|it| self.chat.composer.cancel(&it)) {
                    return self.converse(chat::Message::Composer(cancel), pane, client);
                }
                if pane == chat::Pane::Beside {
                    self.chat.close_beside();
                    return Action::none();
                }
                if self.search.is_shown(window::Room::Beside) {
                    return Action::none();
                }
                self.converse(chat::Message::MarkAsRead, pane, client)
            }
            Message::Drag(window::Drag::To(width)) => {
                self.beside = Some(width);
                Action::none()
            }
            Message::Drag(window::Drag::Done) => Action::instruction(Instruction::Persist),
            Message::Visit(place) => {
                let pane = self.pane_for(&place);
                Action::task(self.open(chat::Spot { place, pane }, client))
            }
            Message::GoTo { place, id } => Action::task(self.go_to(place, id, client)),
            Message::Settings(msg) => {
                let action = self.settings.update(msg, Instant::now());
                action
                    .map(Message::Settings)
                    .map_instruction(|instruction| match instruction {
                        settings::Instruction::Notification(change) => {
                            Instruction::Notification(change)
                        }
                        settings::Instruction::Update(msg) => Instruction::Update(msg),
                        settings::Instruction::Appearance(msg) => Instruction::Appearance(msg),
                        settings::Instruction::ForgetSites => Instruction::ForgetSites,
                        settings::Instruction::OpenInBrowser => Instruction::OpenInBrowser,
                        settings::Instruction::SignOut => Instruction::SignOut,
                    })
            }
            Message::Menu(msg) => match msg {
                menu::Message::HideMuted(hides_muted) => {
                    self.streams.hides_muted = hides_muted;
                    Action::instruction(Instruction::Persist)
                }
                menu::Message::ShowAs(common) => {
                    self.streams.layouts.common = common;
                    Action::instruction(Instruction::Persist)
                }
                menu::Message::Wish(wish) => Action::instruction(Instruction::Wish(wish)),
                menu::Message::CollapseGroups => Action::instruction(Instruction::CollapseGroups),
                menu::Message::CopyAddress => Action::instruction(Instruction::CopyAddress),
                menu::Message::OpenInBrowser => Action::instruction(Instruction::OpenInBrowser),
                menu::Message::ReadAll => {
                    let read = context::Request::Read(None);
                    let asked = self.command(context::Message::Ask(read), client);
                    asked.with_instruction(Instruction::Come)
                }
                menu::Message::Settings => {
                    self.settings.open();
                    Action::instruction(Instruction::Come)
                }
                menu::Message::SignOut => {
                    self.settings.ask_sign_out();
                    Action::instruction(Instruction::Come)
                }
            },
            Message::Stream(stream::Message::JoinedLoaded(joined)) => {
                let newest = joined.own.iter().chain(&joined.recent);
                if let Some(id) = newest.map(|message| message.id).max() {
                    self.chat.learn_newest(id);
                }
                let loaded = stream::Message::JoinedLoaded(joined);
                self.hear_of_streams(loaded, client)
            }
            Message::Stream(msg) => self.hear_of_streams(msg, client),
            Message::Forum(msg) => {
                let action = self.forum.update(msg, client, self.streams.channel());
                let task = action.task.map(Message::Forum);
                let beside = |stream_id, topic: String| chat::Spot {
                    place: chat::Place::topic(stream_id, &topic),
                    pane: chat::Pane::Beside,
                };
                let followed = match (action.instruction, self.streams.channel()) {
                    (Some(forum::Instruction::Open(topic)), Some(stream_id)) => {
                        self.open(beside(stream_id, topic), client)
                    }
                    // Someone who went on to read something else stays there.
                    (Some(forum::Instruction::Published { stream_id, title }), Some(open))
                        if stream_id == open
                            && self.chat.selected_topic.is_none()
                            && (self.threads.is_composing() || !self.chat.is_home()) =>
                    {
                        self.open(beside(stream_id, title), client)
                    }
                    (Some(forum::Instruction::Pictures(msg)), _) => self.look(msg, client),
                    (Some(forum::Instruction::Arrange { stream_id, view }), _) => {
                        self.streams.layouts.choose(stream_id, view);
                        self.arrange(stream_id);
                        return Action::task(task).with_instruction(Instruction::Persist);
                    }
                    (Some(forum::Instruction::Loaded { stream_id, linked }), _) => {
                        let links = client.map_or_else(Task::none, |client| {
                            let links = self.gallery.read_links(linked, client);
                            links.map(Message::Gallery)
                        });
                        let action = Action::task(Task::batch([task, links]));
                        // Once it is known what fits, that stays while one looks.
                        if self.streams.layouts.is_open(stream_id) && self.arrange(stream_id) {
                            return action.with_instruction(Instruction::Persist);
                        }
                        return action;
                    }
                    (Some(forum::Instruction::Reactions { message_id, emoji }), _) => {
                        self.reacted = Some(Reacted { message_id, emoji });
                        Task::none()
                    }
                    (Some(forum::Instruction::Context(target)), _) => {
                        self.context.open(target);
                        Task::none()
                    }
                    (Some(forum::Instruction::Reload), Some(stream_id)) => match client {
                        Some(client) => self.streams.reload(stream_id, client).map(Message::Stream),
                        None => Task::none(),
                    },
                    _ => Task::none(),
                };
                Action::task(Task::batch([task, followed]))
            }
            Message::Threads(msg) => {
                let is_opened = matches!(msg, thread::Message::List(true));
                match self.threads.update(msg) {
                    Some(thread::Instruction::Open(topic)) => {
                        let Some(stream_id) = self.streams.channel() else {
                            return Action::none();
                        };
                        let place = chat::Place::topic(stream_id, &topic);
                        Action::task(self.open(place.into(), client))
                    }
                    Some(thread::Instruction::Compose) => {
                        let Some(stream_id) = self.streams.channel() else {
                            return Action::none();
                        };
                        // It is written beside the chat, also where that was
                        // not open.
                        let chat = if self.chat.topic(chat::Pane::Main).is_some() {
                            self.chat.go_up().map(Message::Chat)
                        } else {
                            self.chat.close_beside();
                            Task::none()
                        };
                        self.search.close();
                        self.forum.begin(stream_id);
                        let focus = component::thread::form::focus();
                        Action::task(Task::batch([chat, focus]))
                    }
                    Some(thread::Instruction::RequestAvatar(id)) => {
                        Action::instruction(Instruction::AvatarRequest(id))
                    }
                    Some(thread::Instruction::Forum(msg)) => {
                        self.apply(Message::Forum(msg), client)
                    }
                    None if is_opened => Action::task(component::thread::list::focus()),
                    None => Action::none(),
                }
            }
            Message::Chat(msg) => self.converse(msg, chat::Pane::Main, client),
            Message::Beside(msg) => self.converse(msg, chat::Pane::Beside, client),
        }
    }

    /// Take in a message of the sidebar.
    fn hear_of_streams(
        &mut self,
        message: stream::Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        match self.streams.update(message) {
            Some(stream::Instruction::Open(place)) => Action::task(self.open(place, client)),
            Some(stream::Instruction::Learn(messages)) => {
                self.forum.record(&messages);
                Action::instruction(Instruction::Persist)
            }
            Some(stream::Instruction::TopicsUpdated { stream_id, count }) => {
                self.leave_missing_topic(stream_id);
                Action::instruction(Instruction::TopicsUpdated { stream_id, count })
            }
            Some(stream::Instruction::Persist) => Action::instruction(Instruction::Persist),
            Some(stream::Instruction::Context(target)) => self.open_menu(target),
            None => Action::none(),
        }
    }

    /// Take in a message of one of the conversations.
    fn converse(
        &mut self,
        message: chat::Message,
        pane: chat::Pane,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        let open = self.streams.selected.as_ref();
        if let chat::Message::Composer(message) = &message
            && message.is_edit()
            && let Some(open) = open
        {
            let place = match message {
                chat::composer::Message::TextPasted { place, .. }
                    if *place != self.chat.written_in(pane, open) =>
                {
                    place.clone()
                }
                _ => self.chat.place_in(pane, open),
            };
            self.typing.press(chat::Spot { place, pane });
        }
        let action = self.chat.update(message, client, open, pane);
        let task = action.task.map(route(pane));
        let mut out: Action<Instruction, Message> = Action::task(task);
        match action.instruction {
            Some(chat::Instruction::RequestAvatar(id)) => {
                out = out.with_instruction(Instruction::AvatarRequest(id));
            }
            Some(chat::Instruction::Loaded(base)) => {
                let messages = self.chat.messages(&base);
                self.forum.record(messages);
                if let Some(client) = client {
                    let messages = messages.iter().chain(self.chat.passage_messages());
                    let linked = messages.filter(|it| content::has_link(&it.content));
                    let links = self.gallery.read_links(linked.map(|it| it.id), client);
                    out = Action::task(Task::batch([out.task, links.map(Message::Gallery)]));
                }
            }
            Some(chat::Instruction::Located {
                relocations,
                channels,
            }) => {
                if let Some(client) = client {
                    let followed = self.follow(relocations, &channels, client);
                    out = Action::task(Task::batch([out.task, followed]));
                }
            }
            Some(chat::Instruction::Persist) => {
                out = out.with_instruction(Instruction::Persist);
            }
            Some(chat::Instruction::Pictures(msg)) => {
                out = Action::task(self.look(msg, client));
            }
            Some(chat::Instruction::Uploaded(chat::composer::Uploaded { url, thumbnail })) => {
                let path = client.and_then(|it| upload::Path::parse(it.base_url(), &url));
                if let Some(path) = path {
                    self.gallery.keep(&path, thumbnail);
                }
            }
            Some(chat::Instruction::Context(target)) => self.context.open(target),
            Some(chat::Instruction::Strip { id, is_sure }) => {
                let request = context::Request::Strip(id);
                let message = if is_sure {
                    context::Message::Send(request)
                } else {
                    context::Message::Ask(request)
                };
                return self.command(message, client);
            }
            Some(chat::Instruction::ShowThreads) => {
                let shown = thread::Message::List(true);
                return self.apply(Message::Threads(shown), client);
            }
            Some(chat::Instruction::Profile { id, reach }) => {
                let opened = self.tell(profile::Message::Open { id, reach }, client);
                out = Action::task(Task::batch([out.task, opened.task]));
            }
            Some(chat::Instruction::Reactions { message_id, emoji }) => {
                self.reacted = Some(Reacted { message_id, emoji });
            }
            Some(chat::Instruction::Follow(link)) => {
                out = out.with_instruction(Instruction::Follow(link));
            }
            Some(chat::Instruction::Read(place)) => {
                out = out.with_instruction(Instruction::Read(place));
            }
            Some(chat::Instruction::EditLast(pane)) => {
                out = out.with_instruction(Instruction::EditLast(pane));
            }
            None => {}
        }
        out
    }

    /// Take in a message of the card of a person.
    fn tell(
        &mut self,
        message: profile::Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        match message {
            profile::Message::Open { id, reach } => {
                self.card = Some(profile::Card::new(id, reach));
                Action::task(component::profile::focus())
            }
            profile::Message::Close => {
                self.card = None;
                Action::none()
            }
            profile::Message::Escape => {
                self.card = None;
                if self.reacted.is_some() {
                    return Action::none();
                }
                Action::task(component::composer::focus(self.chat.pane().text()))
            }
            profile::Message::Write(words) => {
                if let Some(card) = &mut self.card {
                    card.write(words);
                }
                Action::none()
            }
            profile::Message::Send => {
                let letter = self.card.as_ref().and_then(profile::Card::letter);
                let letter = letter.map(|(id, words)| (id, words.to_owned()));
                let (Some((id, words)), Some(client)) = (letter, client) else {
                    return Action::none();
                };
                self.card = None;
                self.reacted = None;
                let people = People::new(self.chat.me.into_iter().chain([id]));
                let place = chat::Place::Direct(people.clone());
                let opened = self.open(place.into(), Some(client));
                let sent = self.chat.say(delivery::To::Direct(people), &words, client);
                Action::task(Task::batch([opened, sent.map(Message::Chat)]))
            }
            profile::Message::Context(msg) => {
                self.card = None;
                self.reacted = None;
                self.command(msg, client)
            }
        }
    }

    /// Lay out a forum the way that fits its posts. Returns whether that
    /// changed something.
    fn arrange(&mut self, stream_id: i64) -> bool {
        let topics = self.streams.listing(stream_id).topics();
        let server = self.chat.server();
        let fitting = self.forum.cards.fitting(stream_id, topics, server);
        fitting.is_some_and(|layout| self.streams.layouts.fit(stream_id, layout))
    }

    fn open_menu(&mut self, target: context::Target) -> Action<Instruction, Message> {
        self.context.open(target);
        Action::none()
    }

    /// Do what was chosen in a menu, or in what it asked.
    fn command(
        &mut self,
        message: context::Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        let action = self.context.update(message, client);
        let Some(instruction) = action.instruction else {
            return Action::task(action.task.map(Message::Context));
        };
        match instruction {
            context::Instruction::Chat(pane, msg) => self.converse(msg, pane, client),
            context::Instruction::Stream(msg) => self.apply(Message::Stream(msg), client),
            context::Instruction::Gallery(msg) => Action::task(self.look(msg, client)),
            context::Instruction::Forum(msg) => self.apply(Message::Forum(msg), client),
            context::Instruction::Organization(msg) => self.apply(Message::Menu(msg), client),
            context::Instruction::Hear(place, value) => {
                Action::instruction(Instruction::Hear(place, value))
            }
            context::Instruction::Wish(wish) => Action::instruction(Instruction::Wish(wish)),
            context::Instruction::Edit { id, pane } => match &self.streams.selected {
                Some(open) => Action::task(self.chat.edit(id, pane, open).map(route(pane))),
                None => Action::none(),
            },
            context::Instruction::Write(words) => match &self.streams.selected {
                Some(open) => {
                    let pane = self.chat.pane();
                    Action::task(self.chat.insert(&words, open).map(route(pane)))
                }
                None => Action::none(),
            },
        }
    }

    /// Whether the posts of the open channel are listed in the main pane, in
    /// place of a conversation.
    pub fn lists(&self, org: &org::Org, stream: &Stream) -> bool {
        self.chat.topic(chat::Pane::Main).is_none()
            && stream::Shape::of(&self.streams, org, stream) == stream::Shape::Posts
    }

    /// Take in what the open channel opens to, and load that if it is a
    /// conversation in sight. With a chat of its own come the threads that
    /// started there.
    pub fn settle(&mut self, front: &Front, client: &Client) -> Task<Message> {
        // What is being written for a new thread or post stays in sight.
        if let Some(stream_id) = self.streams.channel() {
            if *front == Front::Posts {
                self.threads.close();
                self.forum.post_drafts(stream_id);
            } else if *front != Front::Unknown
                && self.forum.thread_drafts(stream_id)
                && self.chat.selected_topic.is_none()
            {
                self.search.close();
                self.threads.compose();
            }
        }
        let Some(base) = &self.streams.selected else {
            return Task::none();
        };
        let (home, unnamed) = match front {
            Front::Chat(home) => (Some(home.as_str()), None),
            Front::Unrolled { unnamed } => (None, Some(unnamed.as_deref())),
            Front::Posts | Front::Unknown => (None, None),
        };
        self.chat.unroll(unnamed);
        let settled = self.chat.settle(base, home, Some(client));
        let settled = settled.map(Message::Chat);
        let has_chat = home.is_some() && self.chat.is_home();
        let Some(stream_id) = base.channel().filter(|_| has_chat) else {
            return settled;
        };
        let place = self.chat.place_in(chat::Pane::Main, base);
        let topics = self.streams.listing(stream_id).topics();
        let near = thread::near(&self.chat, &self.forum.cards, &place, topics);
        let threads = self.forum.seek(stream_id, near, client);
        Task::batch([settled, threads.map(Message::Forum)])
    }

    /// Whether a thread is beside the channel, or a new one is written there.
    pub fn has_beside(&self) -> bool {
        self.chat.pane() == chat::Pane::Beside || self.threads.is_composing()
    }

    /// Close what is beside the channel. What was written there stays.
    fn close_beside(&mut self) {
        self.chat.close_beside();
        self.threads.leave();
    }

    /// Where a place opens for someone who comes from elsewhere: a thread
    /// beside its chat if that is what is open, and all else in the window.
    fn pane_for(&self, place: &chat::Place) -> chat::Pane {
        let is_here = self.chat.is_home() && self.streams.channel() == place.stream_id();
        let is_home = || self.main_place().as_ref() == Some(place);
        if is_here && place.as_topic().is_some() && !is_home() {
            chat::Pane::Beside
        } else {
            chat::Pane::Main
        }
    }

    fn look(&mut self, message: gallery::Message, client: Option<&Client>) -> Task<Message> {
        match client {
            Some(client) => self.gallery.update(message, client).map(Message::Gallery),
            None => Task::none(),
        }
    }

    /// Whether the members are in this room, or whom a direct conversation is
    /// with. A thread beside the channel or an open search has their place.
    pub fn shows_members(&self, room: window::Room) -> bool {
        !self.has_beside()
            && !self.search.is_shown(room)
            && match self.streams.people() {
                Some(_) => self.profile.is_shown(room),
                None => self.members.is_shown(room),
            }
    }

    /// What is open in the main pane.
    fn main_place(&self) -> Option<chat::Place> {
        let selected = self.streams.selected.as_ref();
        selected.map(|it| self.chat.place_in(chat::Pane::Main, it))
    }

    /// The conversation in a pane, unless posts are listed there or nothing is
    /// open.
    pub fn conversation_in(&self, pane: chat::Pane) -> Option<chat::Place> {
        let open = self.streams.selected.as_ref()?;
        let is_there = pane == chat::Pane::Main || self.chat.pane() == pane;
        let place = is_there.then(|| self.chat.place_in(pane, open))?;
        let is_whole = matches!(place, chat::Place::Channel(_));
        (!is_whole || self.chat.is_unrolled()).then_some(place)
    }

    /// Where the person is, and where that is in the window.
    pub fn spot(&self) -> Option<chat::Spot> {
        let pane = self.chat.pane();
        self.place().map(|place| chat::Spot { place, pane })
    }

    /// Where the person is among the channels, which can be below a direct
    /// conversation.
    pub fn channel_spot(&self) -> Option<chat::Spot> {
        match self.streams.people() {
            Some(_) => self.below.clone(),
            None => self.spot(),
        }
    }

    /// Where the person is.
    pub fn place(&self) -> Option<chat::Place> {
        let selected = self.streams.selected.as_ref();
        selected.map(|it| self.chat.place(it))
    }

    /// What is open, if it is there.
    pub fn opened<'a>(&'a self, org: &'a org::Org) -> Option<chat::Open<'a>> {
        Some(match self.streams.selected.as_ref()? {
            chat::Base::Channel(id) => {
                let stream = org.streams.iter().find(|stream| stream.id == *id)?;
                chat::Open::Channel(chat::open::Channel {
                    stream,
                    kind: stream::kind(&self.streams, org, stream),
                    shape: stream::Shape::of(&self.streams, org, stream),
                    topics: self.streams.listing(stream.id).topics(),
                })
            }
            chat::Base::Direct(people) => chat::Open::Direct(chat::open::Direct { people, org }),
        })
    }

    /// Where the text goes that the last key was pressed in, if there is any
    /// left, that is known and the conversation is still open.
    pub fn writes_to(&self, org: &org::Org) -> Option<delivery::To> {
        let chat::Spot { place, pane } = self.typing.at()?;
        let open = self.opened(org)?;
        let is_there = self.conversation_in(*pane).as_ref() == Some(place);
        is_there.then(|| self.chat.writes_to(open, *pane))?
    }

    /// Whether the person is still in the channel where they were put after a
    /// restart.
    pub fn is_restored(&self) -> bool {
        let place = self.channel_spot().map(|spot| spot.place);
        self.restored.is_some() && self.restored == place
    }

    /// Go where the person was before a restart.
    pub fn restore(&mut self, spot: chat::Spot, client: &Client) -> Task<Message> {
        self.restored = Some(spot.place.clone());
        self.is_unsure = true;
        if self.streams.people().is_some() {
            self.below = Some(spot);
            return Task::none();
        }
        self.open(spot, Some(client))
    }

    /// Leave the channels, as there is none.
    pub fn close_channel(&mut self) {
        self.below = None;
        if self.streams.people().is_none() {
            self.close();
        }
    }

    /// Leave what is open.
    pub fn close(&mut self) {
        self.streams.selected = None;
        self.search.enter(Scope::Channels);
        self.threads.close();
        self.chat.leave();
    }

    /// Go up to the channel if the topic that was opened after a restart is
    /// gone by now, unless something was written there since. The first list of
    /// the topics in its channel, `stream_id`, tells: later it can have moved.
    fn leave_missing_topic(&mut self, stream_id: i64) {
        let is_told = self
            .restored
            .as_ref()
            .is_some_and(|it| it.stream_id() == Some(stream_id));
        if !self.is_unsure || !is_told || self.chat.is_catching_up() {
            return;
        }
        self.is_unsure = false;
        let Some(spot) = self.channel_spot().filter(|_| self.is_restored()) else {
            return;
        };
        let place = spot.place;
        let (stream::Listing::Known(topics), Some(name)) =
            (self.streams.listing(stream_id), place.name())
        else {
            return;
        };
        let is_missing = !topics.iter().any(|topic| topic.name == name);
        if is_missing && !self.chat.is_writing(&place) {
            match &mut self.below {
                Some(below) => *below = chat::Place::channel(stream_id).into(),
                None => self.chat.close_topic(),
            }
        }
    }

    /// Go to a place, from wherever the person is.
    pub fn open(&mut self, spot: chat::Spot, client: Option<&Client>) -> Task<Message> {
        let chat::Spot { place, pane } = spot;
        self.threads.close();
        let base = place.base();
        self.below = base.people().and_then(|_| self.channel_spot());
        self.search.enter(match &base {
            chat::Base::Channel(_) => Scope::Channels,
            chat::Base::Direct(people) => Scope::Direct(people.clone()),
        });
        let is_open = self.streams.selected.as_ref() == Some(&base);
        let topics = self.streams.select(base.clone(), client);
        let topics = topics.map(Message::Stream);
        let whole = if is_open {
            topics
        } else {
            self.chat.leave();
            self.forum.enter();
            if let Some(stream_id) = base.channel() {
                self.arrange(stream_id);
            }
            let history = self.chat.request_history(&base, client);
            Task::batch([topics, history.map(Message::Chat)])
        };
        match place {
            chat::Place::Topic(Topic { stream_id, name }) => {
                let narrowed = self.chat.narrow(stream_id, name, pane, client);
                Task::batch([whole, narrowed.map(route(pane))])
            }
            chat::Place::Channel(_) | chat::Place::Direct(_) => {
                self.chat.close_topic();
                whole
            }
        }
    }

    /// Whether something lies over the window, or over a message.
    pub fn is_covered(&self) -> bool {
        self.context.is_open()
            || self.card.is_some()
            || self.reacted().is_some()
            || self.context.dialog().is_some()
            || self.gallery.is_open()
            || self.settings.is_open()
            || self.settings.is_asking()
            || self.threads.is_listed()
            || self.chat.reactions.is_open()
    }

    /// The message whose reactions are listed, while it has any.
    pub fn reacted(&self) -> Option<(&Reacted, &message::Message)> {
        let reacted = self.reacted.as_ref()?;
        let id = reacted.message_id;
        let message = self.chat.message(id);
        let message = message.or_else(|| self.forum.cards.message(id))?;
        (!message.reactions.is_empty()).then_some((reacted, message))
    }

    /// Follow what became of the reactions that are listed.
    fn keep_reacted(&mut self) {
        let open = self.reacted().and_then(|(it, message)| it.open(message));
        match (open, &mut self.reacted) {
            (Some(emoji), Some(reacted)) => reacted.emoji = emoji,
            (None, Some(_)) => {
                self.card = None;
                self.reacted = None;
            }
            (_, None) => {}
        }
    }

    /// Close what lies over the window.
    pub fn uncover(&mut self) {
        self.context.close();
        self.card = None;
        self.reacted = None;
        self.gallery.close();
        self.settings.close();
        let _ = self.threads.update(thread::Message::List(false));
    }

    /// Go to a message, wherever the person is.
    fn go_to(&mut self, place: chat::Place, id: i64, client: Option<&Client>) -> Task<Message> {
        let pane = self.pane_for(&place);
        // The conversation that is open stays as it is, but for its place.
        let opened = if self.conversation_in(pane).as_ref() == Some(&place) {
            Task::none()
        } else {
            let place = place.clone();
            self.open(chat::Spot { place, pane }, client)
        };
        let spot = chat::Spot { place, pane };
        let found = self.chat.go_to(spot, id, client).map(route(pane));
        Task::batch([opened, found])
    }

    /// Handle a real-time event from the Zulip event queue.
    ///
    /// Realm-scoped events (e.g. Presence, Subscription) are handled by the
    /// parent [`crate::org::Org`]; this method sees only the events that
    /// affect UI state owned by `App`. The person is in these `channels`.
    pub fn handle_event(
        &mut self,
        event: event_queue::Event,
        client: &Client,
        channels: &[i64],
    ) -> Task<Message> {
        let task = self.receive(event, client, channels);
        self.keep_reacted();
        task
    }

    fn receive(
        &mut self,
        event: event_queue::Event,
        client: &Client,
        channels: &[i64],
    ) -> Task<Message> {
        let relocation = Relocation::from_event(&event).map(|it| Relocation {
            is_lost: !channels.contains(&it.to.stream_id),
            ..it
        });
        match event {
            event_queue::Event::Message(msg) => {
                self.forum.record([&msg]);
                let lacks_topics = msg.stream_id.filter(|id| self.streams.lacks_topics(*id));
                let linked = content::has_link(&msg.content).then_some(msg.id);
                let links = self.gallery.read_links(linked, client);
                self.typing.receive(&msg);
                self.chat.insert_message(msg);
                let topics = match lacks_topics {
                    Some(id) => self.streams.reload(id, client).map(Message::Stream),
                    None => Task::none(),
                };
                Task::batch([topics, links.map(Message::Gallery)])
            }
            event_queue::Event::UpdateMessage {
                message_id,
                content,
                rendered_content,
                ..
            } => {
                if let Some(html) = &rendered_content {
                    // Also when the server finished looking at a link.
                    self.gallery
                        .links
                        .learn(message_id, html, client.base_url());
                }
                if let Some(content) = content {
                    self.search.follow(search::Change::Edited {
                        id: message_id,
                        content: content.clone(),
                        html: rendered_content,
                    });
                    self.forum.edit_message(message_id, &content);
                    self.chat.edit_message(message_id, content);
                }
                match relocation {
                    Some(relocation) => self.relocate(&relocation, client),
                    None => Task::none(),
                }
            }
            event_queue::Event::DeleteMessage { message_ids } => {
                self.search
                    .follow(search::Change::Deleted(message_ids.clone()));
                let (shown, cards) = self.forum.delete_messages(&message_ids, client);
                let topics = self.chat.delete_messages(&message_ids);
                // Some may have lost their last message.
                let channels = topics.iter().map(|it| it.stream_id).chain(shown);
                let topics = self.reload_topics(channels.collect::<HashSet<i64>>(), client);
                Task::batch([cards.map(Message::Forum), topics])
            }
            event_queue::Event::Starred {
                message_ids,
                is_starred,
            } => {
                self.chat.star_messages(&message_ids, is_starred);
                Task::none()
            }
            event_queue::Event::Reaction {
                message_id,
                reaction,
                op,
            } => {
                self.forum.handle_reaction(message_id, reaction.clone(), op);
                self.chat.handle_reaction(message_id, reaction, op);
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Follow topics that moved while the connection was gone, and then load
    /// what is open. The person is in these `channels`.
    fn follow(
        &mut self,
        mut moves: Vec<Relocation>,
        channels: &[i64],
        client: &Client,
    ) -> Task<Message> {
        for relocation in &mut moves {
            relocation.is_lost = !channels.contains(&relocation.to.stream_id);
        }
        if let Some(below) = &mut self.below {
            below.place.relocate(&moves);
        }
        let elsewhere = self.elsewhere(&moves);
        if elsewhere.is_some() {
            // Whoever reads it goes along, with what they write.
            self.close();
        }
        self.context.relocate(&moves);
        self.chat.find(&moves, self.streams.selected.as_ref());
        let mut tasks = Vec::new();
        for relocation in &mut moves {
            // The cards have older messages, but the lists are asked for anew.
            relocation.is_whole = false;
            let cards = self.forum.relocate(relocation, false, client);
            tasks.push(cards.map(Message::Forum));
        }
        let changed = moves.iter();
        let changed = changed.flat_map(|it| [it.from.stream_id, it.to.stream_id]);
        tasks.push(self.reload_topics(changed.collect::<HashSet<i64>>(), client));
        if let Some(spot) = elsewhere {
            tasks.push(self.open(spot, Some(client)));
        }
        let messages = self.chat.catch_up(client, self.streams.selected.as_ref());
        tasks.push(messages.map(Message::Chat));
        Task::batch(tasks)
    }

    /// Where the topic that is open is now, if that is in another channel of
    /// the person.
    fn elsewhere(&self, moves: &[Relocation]) -> Option<chat::Spot> {
        let chat::Spot { place, pane } = self.spot()?;
        let open = place.as_topic()?;
        let moved = relocation::of_topic(moves, open.stream_id, &open.name)?;
        let place = chat::Place::topic(moved.to.stream_id, &moved.to.name);
        (!moved.stays() && !moved.is_lost).then_some(chat::Spot { place, pane })
    }

    /// Follow messages to their new topic, in every pane.
    fn relocate(&mut self, relocation: &Relocation, client: &Client) -> Task<Message> {
        // While topics are looked for, one can have the name of another.
        let elsewhere = self
            .elsewhere(slice::from_ref(relocation))
            .filter(|_| !self.chat.is_catching_up());
        if elsewhere.is_some() {
            // Whoever reads it goes along, with what they write.
            self.close();
        }
        let (from, to) = (&relocation.from, &relocation.to);
        let mut there = self.streams.listing(to.stream_id).topics().iter();
        let joins = from != to && there.any(|topic| topic.name == to.name);
        self.streams.relocate(relocation);
        if let Some(below) = &mut self.below {
            below.place.relocate(slice::from_ref(relocation));
        }
        self.search
            .follow(search::Change::Moved(relocation.clone()));
        self.context.relocate(slice::from_ref(relocation));
        let base = self.streams.selected.as_ref();
        self.chat.relocate(relocation, base);
        let cards = self.forum.relocate(relocation, joins, client);
        let cards = cards.map(Message::Forum);
        let opened = match elsewhere {
            Some(spot) => self.open(spot, Some(client)),
            None => Task::none(),
        };
        // There can be more in the topic that they came to.
        let messages = self.chat.refresh(client, self.streams.selected.as_ref());
        let loads = Task::batch([cards, opened, messages.map(Message::Chat)]);
        if relocation.is_whole {
            return loads;
        }
        // Which topics are left, and how new they are, only the server knows.
        let channels = HashSet::from([relocation.from.stream_id, relocation.to.stream_id]);
        Task::batch([loads, self.reload_topics(channels, client)])
    }

    /// Load the topics of these channels again, where they are known.
    fn reload_topics(
        &mut self,
        channels: impl IntoIterator<Item = i64>,
        client: &Client,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        for id in channels {
            if self.streams.topics.contains_key(&id) {
                tasks.push(self.streams.reload(id, client).map(Message::Stream));
            }
        }
        Task::batch(tasks)
    }

    /// Ask for what the sidebar tells of these channels.
    pub fn prefetch(&mut self, user_id: i64, channels: Vec<i64>, client: &Client) -> Task<Message> {
        self.streams
            .prefetch(user_id, channels, client)
            .map(Message::Stream)
    }

    /// Catch up after the connection was gone. The person is in these
    /// `channels`.
    pub fn resume(&mut self, client: &Client, channels: Vec<i64>) -> Task<Message> {
        let topics = self.streams.resume(client).map(Message::Stream);
        let messages = self
            .chat
            .resume(client, self.streams.selected.as_ref(), channels)
            .map(Message::Chat);
        let found = self.search.resume(client).map(Message::Search);
        Task::batch([topics, messages, found])
    }
}

/// Where the messages of a pane go.
pub fn route(pane: chat::Pane) -> fn(chat::Message) -> Message {
    match pane {
        chat::Pane::Main => Message::Chat,
        chat::Pane::Beside => Message::Beside,
    }
}

/// The open organization, with its menu and its channels.
pub fn sidebar<'a>(app: &'a App, org: &'a org::Org, now: i64) -> Element<'a, Message> {
    let topic = app.chat.selected_topic.as_deref();
    let open = topic.map(|topic| (topic, app.chat.pane()));
    let rows = stream::rows(&app.streams, &app.chat, org, open, now)
        .into_iter()
        .map(|row| row.map(Message::Stream).boxed())
        .collect();
    let heading = menu::view(app, org).map(Message::Menu).boxed();
    let open = context::Message::Open(context::Target::Organization);
    let heading = component::context::target(heading, Message::Context(open));
    window::sidebar(heading.into(), rows)
}

/// The signed-in person and their settings, once the server has said who they
/// are.
pub fn user_bar<'a>(
    app: &'a App,
    org: &'a org::Org,
    appearance: &'a appearance::State,
    notification: &'a notification::State,
    update: &'a update::State,
) -> Option<Element<'a, Message>> {
    let user = org.self_user.as_ref()?;
    let bar = settings::view(&app.settings, org, user, appearance, notification, update);
    Some(bar.map(Message::Settings).boxed())
}

/// What is open: its messages, or the posts of a channel while none is open.
/// Beside it are the members of the organization or of a group, or else the
/// one person that a direct conversation is with.
pub fn conversation<'a>(
    app: &'a App,
    org: &'a org::Org,
    look: chat::Look<'a>,
) -> Element<'a, Message> {
    let open = app.opened(org);
    let channel = open.and_then(chat::Open::channel);
    let listed = channel.filter(|open| app.lists(org, open.stream));
    let list = listed.map(|open| forum::List {
        stream: open.stream,
        topics: app.streams.listing(open.stream.id),
        layout: app.streams.layouts.of(open.stream.id),
        allows_chat: stream::allows_chat(org, open.stream),
        gallery: &app.gallery,
        open: app.chat.topic(chat::Pane::Beside),
    });
    let threads = channel.map_or_else(Vec::new, |open| match open.shape {
        stream::Shape::Chat {
            home,
            has_threads: true,
        } if app.chat.is_home() => thread::started(app, open.stream.id, home),
        _ => Vec::new(),
    });
    let beside = channel.filter(|_| app.has_beside());
    let beside = beside.map(|open| window::Beside {
        view: Box::new(move |is_alone| {
            if app.threads.is_composing()
                && let Some(form) = thread::form(app, open.stream.id)
            {
                return form.map(Message::Threads).boxed();
            }
            let header = header::beside(app, open, org, is_alone, look.now);
            let pane = chat::Pane::Beside;
            let messages = chat::view(
                &app.chat,
                pane,
                Some(chat::Open::Channel(open)),
                org,
                look,
                &app.gallery,
                &app.typing,
                &[],
            );
            window::below(
                header.map(Message::Header).boxed(),
                messages.map(Message::Beside).boxed(),
            )
        }),
        width: app.beside,
        on_drag: Message::Drag,
        on_leave: Message::Escape,
    });
    let conversation = window::conversation(
        move |room, most| {
            header::view(app, open, org, look, room, most)
                .map(Message::Header)
                .boxed()
        },
        move || match list {
            Some(list) => forum::view(&app.forum, list, org, look)
                .map(Message::Forum)
                .boxed(),
            None => chat::view(
                &app.chat,
                chat::Pane::Main,
                open,
                org,
                look,
                &app.gallery,
                &app.typing,
                &threads,
            )
            .map(Message::Chat)
            .boxed(),
        },
        move |room| {
            if app.search.is_shown(room) {
                let found = search::view(&app.search, org, look, room);
                return Some(found.map(Message::Search).boxed());
            }
            let is_shown = app.shows_members(room);
            let on_menu = |id| {
                let target = context::Target::Person(id);
                Message::Context(context::Message::Open(target))
            };
            let on_press = |id, reach| Message::Profile(profile::Message::Open { id, reach });
            is_shown.then(|| match app.streams.people() {
                Some(people) => match org.partner(people) {
                    Some(id) => profile::view(org, id, look.now),
                    None => members::group(org, people, look.names, on_press, on_menu),
                },
                None => members::view(org, look.names, on_press, on_menu),
            })
        },
        Message::LeaveMembers,
        beside,
    );
    let is_searching = app.search.is_shown(window::Room::Beside);
    let on_close = is_searching.then_some(Message::Search(search::Message::Close));
    let conversation = component::search::closing(conversation, on_close);
    app.gallery.over(conversation, Message::Gallery)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::relocation::Topic;
    use crate::app::stream::joined::Author;
    use crate::fixture::{self, FORUM, OPEN};
    use canard_model::message;
    use ui::content::text_editor::{self, Edit};
    use ui::runtime::keyboard::key::Named;
    use ui::testing;

    /// A client of a server that does not answer.
    fn nowhere() -> Client {
        Client::new("http://127.0.0.1:1", "a@b.example", "none")
    }

    fn update(app: &mut App, message: Message) {
        let _ = app.update(message, Some(&nowhere()));
    }

    fn typed() -> text_editor::Action {
        text_editor::Action::Edit(Edit::Insert('a'))
    }

    /// The app with a post on its way to the server.
    fn publishing() -> App {
        let mut app = fixture::org().app.unwrap();
        update(&mut app, Message::Stream(stream::Message::Select(FORUM)));
        for message in [
            forum::Message::Title("Oars for sale".into()),
            forum::Message::Compose,
            forum::Message::Write(typed()),
            forum::Message::Publish,
        ] {
            update(&mut app, Message::Forum(message));
        }
        app
    }

    fn published() -> Message {
        Message::Forum(forum::Message::Published {
            id: 0,
            stream_id: FORUM,
            result: Ok(90),
        })
    }

    #[test]
    fn a_new_post_opens_for_someone_who_waits_for_it() {
        let mut app = publishing();
        update(&mut app, published());
        assert_eq!(app.chat.selected_topic.as_deref(), Some("Oars for sale"));
    }

    #[test]
    fn a_new_post_leaves_someone_alone_who_went_elsewhere() {
        let mut app = publishing();
        let open = stream::Message::SelectTopic {
            stream_id: FORUM,
            topic: "Spare propeller".into(),
        };
        update(&mut app, Message::Stream(open));
        update(&mut app, published());
        assert_eq!(app.chat.selected_topic.as_deref(), Some("Spare propeller"));

        let mut app = publishing();
        update(&mut app, Message::Stream(stream::Message::Select(OPEN)));
        update(&mut app, published());
        assert_eq!(app.streams.channel(), Some(OPEN));
        assert_eq!(app.chat.selected_topic, None);
    }

    #[test]
    fn a_thread_opens_beside_its_chat_and_the_sidebar_opens_it_in_full() {
        let mut app = fixture::org().app.unwrap();
        let topic = || "night shift".to_owned();
        let shown = || Message::Chat(chat::Message::SelectTopic(topic()));
        update(&mut app, shown());
        assert_eq!(app.chat.topic(chat::Pane::Beside), Some("night shift"));
        assert_eq!(app.main_place(), Some(chat::Place::topic(OPEN, "")));
        assert!(!app.shows_members(window::Room::Beside));

        let open = context::Message::Stream(stream::Message::SelectTopic {
            stream_id: OPEN,
            topic: topic(),
        });
        update(&mut app, Message::Header(header::Message::Menu(open)));
        assert_eq!(app.chat.topic(chat::Pane::Main), Some("night shift"));
        assert!(app.shows_members(window::Room::Beside));

        update(&mut app, Message::Stream(stream::Message::Select(OPEN)));
        update(&mut app, shown());
        assert_eq!(app.chat.pane(), chat::Pane::Beside);
        let open = stream::Message::SelectTopic {
            stream_id: OPEN,
            topic: topic(),
        };
        update(&mut app, Message::Stream(open));
        assert_eq!(app.chat.topic(chat::Pane::Main), Some("night shift"));
        assert_eq!(app.chat.topic(chat::Pane::Beside), None);
    }

    #[test]
    fn the_members_take_their_place_back_from_a_topic() {
        let mut app = fixture::org().app.unwrap();
        app.members.is_hidden = true;
        let beside = Message::Chat(chat::Message::SelectTopic("night shift".into()));
        update(&mut app, beside.clone());
        let leave = Message::Header(header::Message::LeaveBeside);
        update(&mut app, leave);
        assert!(!app.shows_members(window::Room::Beside), "as they were");
        update(&mut app, beside);
        let members = header::Message::ToggleMembers(window::Room::Beside);
        update(&mut app, Message::Header(members));
        assert!(app.shows_members(window::Room::Beside));
        assert_eq!(app.place(), Some(chat::Place::channel(OPEN)));
    }

    fn event(relocation: &Relocation) -> event_queue::Event {
        event_queue::Event::UpdateMessage {
            message_id: relocation.ids[0],
            content: None,
            rendered_content: None,
            topic: Some(relocation.to.name.clone()),
            message_ids: relocation.ids.clone(),
            new_stream_id: None,
            stream_id: Some(relocation.from.stream_id),
            old_topic: Some(relocation.from.name.clone()),
            is_whole_topic: relocation.is_whole,
        }
    }

    #[test]
    fn a_topic_that_is_resolved_has_its_new_name_everywhere() {
        let mut org = fixture::org();
        let mut app = org.app.take().unwrap();
        app.streams.record(
            &fixture::message(60, 1, "night shift", 100, ""),
            Author::Oneself,
        );
        let open = chat::Message::SelectTopic("night shift".into());
        update(&mut app, Message::Chat(open));
        let resolved = "\u{2714} night shift";
        let relocation = Relocation {
            ids: vec![10, 11],
            from: Topic::new(OPEN, "night shift"),
            to: Topic::new(OPEN, resolved),
            is_whole: true,
            is_lost: false,
        };
        let _ = app.handle_event(event(&relocation), &nowhere(), &[]);
        assert_eq!(app.chat.selected_topic.as_deref(), Some(resolved));
        let joined = app.streams.joined.recent(OPEN, 100);
        assert!(joined.contains(&resolved) && !joined.contains(&"night shift"));
        let topics = app.streams.listing(OPEN).topics();
        let names: Vec<&str> = topics.iter().map(|topic| topic.name.as_str()).collect();
        assert!(names.contains(&resolved) && !names.contains(&"night shift"));
    }

    #[test]
    fn only_the_first_list_after_a_restart_closes_a_topic_that_is_gone() {
        const GENERAL: i64 = 3;
        let listed = |app: &mut App, name: &str| {
            let topic = canard_model::topic::Topic {
                name: name.into(),
                max_id: 50,
            };
            let loaded = stream::Message::TopicsLoaded {
                stream_id: GENERAL,
                topics: Ok(vec![topic]),
            };
            update(app, Message::Stream(loaded));
        };
        for names in [["tide", "rope"], ["rope", "tide"]] {
            let mut app = App::new("https://harbor.example");
            let tide = chat::Place::topic(GENERAL, "tide");
            let _ = app.restore(tide.clone().into(), &nowhere());
            listed(&mut app, names[0]);
            let is_there = names[0] == "tide";
            assert_eq!(app.place() == Some(tide.clone()), is_there);
            // Much later it is resolved, say, which the list tells first.
            listed(&mut app, names[1]);
            assert_eq!(app.place() == Some(tide), is_there);
        }
    }

    #[test]
    fn a_topic_without_messages_is_still_where_the_person_writes() {
        const GENERAL: i64 = 3;
        let topics = |names: &[&str]| stream::Message::TopicsLoaded {
            stream_id: GENERAL,
            topics: Ok(names
                .iter()
                .map(|name| canard_model::topic::Topic {
                    name: (*name).into(),
                    max_id: 50,
                })
                .collect()),
        };
        let mut org = fixture::org();
        let mut app = org.app.take().unwrap();
        let open = stream::Message::SelectTopic {
            stream_id: GENERAL,
            topic: "boats".into(),
        };
        update(&mut app, Message::Stream(stream::Message::Select(GENERAL)));
        // With one at first it is no forum.
        update(&mut app, Message::Stream(topics(&["lunch"])));
        update(&mut app, Message::Stream(topics(&["boats", "lunch"])));
        update(&mut app, Message::Stream(open));
        for (id, topic) in [(60, "boats"), (61, "lunch")] {
            let message = message::Message {
                stream_id: Some(GENERAL),
                ..fixture::message(id, 2, topic, 100, topic)
            };
            let _ = app.handle_event(event_queue::Event::Message(message), &nowhere(), &[]);
        }
        let deleted = event_queue::Event::DeleteMessage {
            message_ids: vec![60],
        };
        let _ = app.handle_event(deleted, &nowhere(), &[]);
        update(&mut app, Message::Stream(topics(&["lunch"])));
        let composer = chat::Message::Composer(chat::composer::Message::Typed(typed()));
        update(&mut app, Message::Chat(composer));

        let look = chat::Look {
            theme: &testing::theme(),
            inks: &testing::inks(),
            names: name::Style::Plain,
            now: fixture::NOW,
            several: false,
            previews: true,
        };
        let mut ui = testing::view(conversation(&app, &org, look), (1000.0, 800.0));
        // The header names it, and its messages are gone.
        assert!(ui.find("boats").is_ok());
        assert!(ui.find("lunch").is_err());
        testing::click(&mut ui, 300.0, 764.0);
        let _ = ui.tap_key(Named::Enter);
        assert!(ui.into_messages().any(|message| matches!(
            message,
            Message::Chat(chat::Message::Composer(chat::composer::Message::Submit(place)))
                if place == chat::Place::topic(GENERAL, "boats")
        )));
    }

    #[test]
    fn typing_is_for_the_conversation_that_the_key_was_pressed_in() {
        let mut org = fixture::org();
        let mut app = org.app.take().unwrap();
        let shown = chat::Message::SelectTopic("night shift".into());
        update(&mut app, Message::Chat(shown));
        let key = || chat::Message::Composer(chat::composer::Message::Typed(typed()));
        let topic = |app: &App| {
            let to = app.writes_to(&org)?;
            Some(to.topic()?.name.clone())
        };
        assert_eq!(topic(&app), None);
        update(&mut app, Message::Beside(key()));
        assert_eq!(topic(&app).as_deref(), Some("night shift"));
        // The topic beside the channel still has its draft.
        update(&mut app, Message::Chat(key()));
        assert_eq!(topic(&app).as_deref(), Some(""));

        // What was pasted for another place says nothing of this one.
        let pasted = chat::composer::Message::TextPasted {
            place: chat::Place::topic(OPEN, "timetable"),
            text: "late".to_owned().into(),
        };
        update(&mut app, Message::Chat(chat::Message::Composer(pasted)));
        assert_eq!(topic(&app), None);
        // Neither does a key from before the person went elsewhere.
        update(&mut app, Message::Beside(key()));
        let other = chat::Message::SelectTopic("timetable".into());
        update(&mut app, Message::Chat(other));
        assert_eq!(topic(&app), None);
    }

    #[tokio::test]
    async fn a_picture_of_ones_own_is_shown_without_a_download() {
        use chat::composer;

        const GENERAL: i64 = 2;

        let (_server, client) = fixture::server().await;
        let mut app = App::new(client.base_url());
        let _ = app.streams.select(chat::Base::Channel(GENERAL), None);
        app.chat.selected_topic = Some("boats".into());
        let place = app.place().unwrap();
        let send = |message| Message::Chat(chat::Message::Composer(message));
        let submit = composer::Message::Submit(place.clone());
        let paste = composer::Message::ImagePasted {
            place,
            image: testing::bitmap(),
        };
        for message in [send(paste), send(submit)] {
            let mut messages = vec![message];
            while let Some(message) = messages.pop() {
                let task = app.update(message, Some(&client)).task;
                messages.extend(testing::finish(task).await);
            }
        }
        let page = canard_client::api::message::newest_of_topic(&client, GENERAL, "boats");
        let sent = page.await.unwrap().unwrap();
        let (_, pictures) = chat::content::split(&sent.content, client.base_url());
        let shown = app.gallery.uploaded(&pictures[0].path);
        assert_eq!(shown.unwrap().pixels, (1, 1));
        // What it takes is here at another place too.
        app.gallery.leave();
        assert!(app.gallery.uploaded(&pictures[0].path).is_some());
    }
}
