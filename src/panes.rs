//! The main screen of one organization: the sidebar, the open conversation or
//! list of posts, and the panels, menus and dialogs around them.

pub mod activity;
mod alerts;
pub mod avatar;
pub mod channel;
pub mod chat;
pub mod context;
pub mod delivery;
pub mod direct;
pub mod forum;
pub mod gallery;
pub mod header;
pub mod members;
pub mod menu;
pub mod name;
pub mod profile;
pub mod reacted;
pub(crate) mod relocation;
mod saved;
pub mod search;
pub mod settings;
pub mod sidebar;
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
use canard_model::topic::{Name, Visibility};
use ui::component::{self, window};
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use self::chat::content;
use self::relocation::{Relocation, Topic};
use crate::appearance;
use crate::notification;
use crate::org;
use crate::org::alerts::Change;
use crate::tray;
use crate::update;

pub use saved::Saved;

/// The messages of the main screen.
#[derive(Debug, Clone)]
pub enum Message {
    /// The sidebar with the channels and their topics.
    Sidebar(sidebar::Message),
    /// Recent conversations and the feed of the organization.
    Activity(activity::Message),
    /// The conversation in the main pane.
    Chat(chat::Message),
    /// A chat message from the pane beside the channel, where a topic is open.
    Beside(chat::Message),
    /// The list of posts of a channel.
    Forum(forum::Message),
    /// The thread list, and the form for a new thread.
    Threads(thread::Message),
    /// The bar with the signed-in user, and the settings dialog.
    Settings(settings::Message),
    /// The menu that opens from the name of the organization.
    Menu(menu::Message),
    /// The pictures in messages, and the previews of links.
    Gallery(gallery::Message),
    /// The header above the conversation.
    Header(header::Message),
    /// The search field and the search results.
    Search(search::Message),
    /// The context menus, and the dialogs that open from them.
    Context(context::Message),
    /// The profile card of a user.
    Profile(profile::Message),
    /// The dialog with everyone who reacted to a message.
    Reacted(reacted::Message),
    /// A timer of the typing notices ran out.
    Typing(typing::Message),
    /// Close the member list, the user profile or the search that covers the
    /// conversation in a narrow window.
    LeaveMembers,
    /// Open a place from outside the sidebar. [`Panes::pane_for`] picks the pane.
    Visit(chat::Place),
    /// Open a place and scroll to one of its messages.
    GoTo { place: chat::Place, id: i64 },
    /// The divider between the channel and the topic beside it is dragged.
    Drag(window::Drag),
    /// The Escape key: close a panel or cancel a reply or an edit. If there is
    /// nothing to close or cancel, mark the open conversation as read.
    Escape,
}

/// Instructions that `Panes` cannot handle alone and bubble up to the parent.
///
/// Realm-scoped state (users, presence, avatar cache, identity info) lives
/// on [`crate::org::Org`]; anything that needs it must reach the parent.
pub enum Instruction {
    /// Load the avatar for a user. The org owns the cache + user list.
    AvatarRequest(i64),
    /// Change how the whole app looks.
    Appearance(appearance::Message),
    /// A message about updates of the app.
    Update(update::Message),
    /// Change a notification setting of this computer.
    Notification(notification::setting::Change),
    /// A message about the icon in the menu bar.
    Tray(tray::Message),
    /// Drop the website previews that are in memory, in every organization.
    ForgetSites,
    /// Mute, unmute or follow a channel or topic. The org knows which are
    /// muted.
    Mute(chat::Place, Visibility),
    /// Change a notification setting of the organization or of a channel.
    Notify(Change),
    /// Switch to this organization.
    Switch,
    /// Collapse every group of channels. The org knows which there are.
    CollapseGroups,
    /// Open the target of a link. The org knows whether it is a place in the
    /// organization.
    Follow(String),
    /// Mark a place as read. The org knows which of its messages are unread.
    Read(chat::Place),
    /// Edit the newest message of the signed-in user in a pane. The org knows
    /// whether that is still allowed.
    EditLast(chat::Pane),
    /// Copy the address of the server to the clipboard.
    CopyAddress,
    /// Show the server in the browser.
    OpenInBrowser,
    /// Sign out: remove the account of this org.
    SignOut,
    /// A stream's topic list was just (re)loaded. The parent updates
    /// `org.topic_counts` and persists the cache.
    TopicsUpdated { stream_id: i64, count: usize },
    /// Something changed that the cache saves, so write the cache.
    Persist,
}

/// The state of the panes of one organization. Data about the organization
/// itself, such as users and channels, is in [`crate::org::Org`].
pub struct Panes {
    /// The sidebar, and which place is open.
    pub sidebar: sidebar::State,
    /// Messages shared by Recent and Feed.
    pub activity: activity::State,
    /// The conversations, in the main pane and in the pane beside it.
    pub chat: chat::State,
    /// The cards, drafts and search text of the lists of posts.
    pub forum: forum::State,
    /// Whether the thread list and the form for a new thread are open.
    pub threads: thread::State,
    /// The settings dialog.
    pub settings: settings::State,
    /// The pictures and link previews, and the enlarged picture.
    pub gallery: gallery::State,
    /// Whether the member list beside a channel is shown.
    pub members: members::State,
    /// The text in the search field, and the open search.
    pub search: search::State,
    /// The open context menu and the open dialog.
    pub context: context::State,
    /// Who is typing where.
    pub typing: typing::State,
    /// Whether the user profile beside a direct conversation is shown. It is
    /// shown or hidden for all organizations at once.
    pub profile: members::State,
    /// The open profile card, if any.
    pub card: Option<profile::State>,
    /// The open dialog with the reactions to a message, if any.
    reacted: Option<reacted::State>,
    /// The channel covered by a direct conversation, Recent or Feed.
    previous: Option<chat::Spot>,
    /// The organization view to return to when leaving Direct Messages.
    previous_activity: Option<activity::View>,
    /// The width of the pane beside a channel, if the user dragged its divider.
    beside: Option<f32>,
    /// The place that was opened again after a restart.
    restored: Option<chat::Place>,
    /// Whether it is still unknown if the topic of `restored` exists. The first
    /// topic list of its channel tells.
    is_unsure: bool,
}

impl Panes {
    /// Build fresh `Panes` holding only UI state. Realm-scoped data
    /// (users, streams, presence, avatars) lives on the parent `Org`.
    pub fn new(server: &str) -> Self {
        Self {
            sidebar: sidebar::State::new(),
            activity: activity::State::default(),
            chat: chat::State::new(server),
            forum: forum::State::new(),
            threads: thread::State::default(),
            settings: settings::State::default(),
            gallery: gallery::State::default(),
            members: members::State::default(),
            search: search::State::default(),
            context: context::State::default(),
            typing: typing::State::default(),
            profile: members::State::default(),
            card: None,
            reacted: None,
            previous: None,
            previous_activity: None,
            beside: None,
            restored: None,
            is_unsure: false,
        }
    }

    /// Build `Panes` with the state that the cache saved.
    pub fn restored(server: &str, saved: Saved) -> Self {
        let mut panes = Self::new(server);
        panes.sidebar.joined = saved.joined;
        panes.sidebar.collapsed = saved.collapsed;
        panes.sidebar.hides_muted = saved.hides_muted;
        panes.sidebar.hides_recent = saved.hides_recent;
        panes.sidebar.hides_feed = saved.hides_feed;
        panes.members = members::State::new(saved.hides_members);
        panes.beside = saved.beside;
        panes.chat.reactions.favorites = saved.favorites;
        panes.sidebar.layouts = saved.layouts.into();
        panes
    }

    /// The state that the cache saves.
    pub fn saved(&self) -> Saved {
        Saved {
            joined: self.sidebar.joined.clone(),
            collapsed: self.sidebar.collapsed.clone(),
            hides_muted: self.sidebar.hides_muted,
            hides_recent: self.sidebar.hides_recent,
            hides_feed: self.sidebar.hides_feed,
            hides_members: self.members.is_hidden,
            beside: self.beside,
            favorites: self.chat.reactions.favorites.clone(),
            layouts: Vec::new(),
        }
    }

    /// React to a message.
    pub fn update(&mut self, message: Message, client: &Client) -> Action<Instruction, Message> {
        let action = self.navigate(|panes| panes.handle(message, client));
        if self.chat.pane() == chat::Pane::Beside {
            // The topic opens where the search results are.
            self.search.close();
            self.threads.leave();
        }
        let channel = self.sidebar.channel();
        if channel.and_then(|id| self.forum.draft(id)).is_none() {
            self.threads.leave();
        }
        self.keep_reacted();
        action
    }

    /// Run a change that can open another place. If it did, cancel what loads
    /// for the old place and close what was open on top of it. Every public
    /// method that can open or close a place goes through this.
    fn navigate<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> T {
        let (place, main) = (self.place(), self.main_place());
        let activity = self.sidebar.activity;
        let result = change(self);
        // Pictures that load for one place are not needed at another. Opening a
        // topic beside the channel does not change the main place, so its
        // pictures keep loading.
        if self.main_place() != main {
            self.gallery.leave();
        }
        if self.place() != place || self.sidebar.activity != activity {
            self.close_panels();
            self.card = None;
            self.reacted = None;
        }
        result
    }

    fn handle(&mut self, message: Message, client: &Client) -> Action<Instruction, Message> {
        match message {
            Message::Gallery(msg) => Action::task(self.gallery(msg, client)),
            Message::Typing(msg) => {
                Action::task(self.typing.update(msg, client).map(Message::Typing))
            }
            Message::LeaveMembers => {
                self.close_panels();
                Action::none()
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
                header::Message::Threads(msg) => self.threads(msg, client),
                header::Message::Context(target) => self.open_menu(target),
                header::Message::Search(msg) => self.search(msg, client),
                header::Message::Filter(msg) => self.activity(msg, client),
                header::Message::Menu(msg) => self.context(msg, client),
                header::Message::ToggleMembers(room) => {
                    let is_taken = self.has_beside() || self.search.is_shown(room);
                    if is_taken {
                        // Close what covers the member list, and show the list
                        // again.
                        self.close_beside();
                        self.search.close();
                    }
                    let shown = match self.sidebar.people() {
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
            Message::Context(msg) => self.context(msg, client),
            Message::Profile(msg) => self.profile(msg, client),
            Message::Reacted(msg) => match msg {
                reacted::Message::Select(emoji) => {
                    if let Some(reacted) = &mut self.reacted {
                        reacted.emoji = emoji;
                    }
                    Action::none()
                }
                reacted::Message::Seen(id) => Action::instruction(Instruction::AvatarRequest(id)),
                reacted::Message::Profile { id, edges } => {
                    self.profile(profile::Message::Open { id, edges }, client)
                }
                reacted::Message::Close => {
                    self.card = None;
                    self.reacted = None;
                    Action::none()
                }
            },
            Message::Escape => {
                if self.panel_is_over() {
                    self.close_panels();
                    return Action::none();
                }
                if self.is_covered() {
                    return Action::none();
                }
                if self.threads.is_composing() {
                    self.threads.leave();
                    return Action::none();
                }
                let pane = self.chat.pane();
                let open = self.sidebar.selected.as_ref();
                let place = open.map(|open| self.chat.destination(pane, open));
                if let Some(cancel) = place.and_then(|it| self.chat.composer.cancel(&it)) {
                    return self.chat(chat::Message::Composer(cancel), pane, client);
                }
                if pane == chat::Pane::Beside {
                    self.chat.close_beside();
                    return Action::none();
                }
                if self.search.is_shown(window::Room::Beside) {
                    return Action::none();
                }
                self.chat(chat::Message::MarkAsRead, pane, client)
            }
            Message::Drag(window::Drag::To(width)) => {
                self.beside = Some(width);
                Action::none()
            }
            Message::Drag(window::Drag::Done) => Action::instruction(Instruction::Persist),
            Message::Visit(place) => {
                let pane = self.pane_for(&place);
                Action::task(self.enter(chat::Spot { place, pane }, client))
            }
            Message::GoTo { place, id } => Action::task(self.go_to(place, id, client)),
            Message::Search(msg) => self.search(msg, client),
            Message::Menu(msg) => self.menu(msg, client),
            Message::Settings(msg) => {
                let action = self.settings.update(msg, Instant::now());
                action
                    .map(Message::Settings)
                    .map_instruction(|instruction| match instruction {
                        settings::Instruction::Notification(change) => {
                            Instruction::Notification(change)
                        }
                        settings::Instruction::Update(msg) => Instruction::Update(msg),
                        settings::Instruction::Tray(msg) => Instruction::Tray(msg),
                        settings::Instruction::Appearance(msg) => Instruction::Appearance(msg),
                        settings::Instruction::ForgetSites => Instruction::ForgetSites,
                        settings::Instruction::OpenInBrowser => Instruction::OpenInBrowser,
                        settings::Instruction::SignOut => Instruction::SignOut,
                    })
            }
            Message::Sidebar(msg) => self.sidebar(msg, client),
            Message::Activity(msg) => self.activity(msg, client),
            Message::Forum(msg) => self.forum(msg, client),
            Message::Threads(msg) => self.threads(msg, client),
            Message::Chat(msg) => self.chat(msg, chat::Pane::Main, client),
            Message::Beside(msg) => self.chat(msg, chat::Pane::Beside, client),
        }
    }

    /// Handle a message of the sidebar.
    fn sidebar(
        &mut self,
        message: sidebar::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        if let sidebar::Message::JoinedLoaded(joined) = &message {
            let newest = joined.own.iter().chain(&joined.recent);
            if let Some(id) = newest.map(|message| message.id).max() {
                self.chat.learn_newest(id);
            }
        }
        let Some(instruction) = self.sidebar.update(message) else {
            return Action::none();
        };
        match instruction {
            sidebar::Instruction::Open(place) => Action::task(self.enter(place, client)),
            sidebar::Instruction::Activity(view) => {
                if self.sidebar.activity.is_none() {
                    self.previous = self.channel_spot();
                    self.leave();
                    self.search.close();
                    self.forum.enter();
                }
                self.sidebar.activity = Some(view);
                Action::task(self.activity.enter(view, client).map(Message::Activity))
            }
            sidebar::Instruction::Hide(view, hidden) => {
                let save = Action::instruction(Instruction::Persist);
                if hidden && self.previous_activity == Some(view) {
                    self.previous_activity = None;
                }
                if hidden && self.sidebar.activity == Some(view) {
                    self.sidebar.activity = None;
                    if let Some(spot) = self.previous.take() {
                        return save.batch(self.enter(spot, client));
                    }
                }
                save
            }
            sidebar::Instruction::Learn(messages) => {
                self.forum.record(&messages);
                Action::instruction(Instruction::Persist)
            }
            sidebar::Instruction::TopicsUpdated { stream_id, count } => {
                self.leave_missing_topic(stream_id);
                Action::instruction(Instruction::TopicsUpdated { stream_id, count })
            }
            sidebar::Instruction::Persist => Action::instruction(Instruction::Persist),
            sidebar::Instruction::Context(target) => self.open_menu(target),
        }
    }

    /// Keep loading pages in the background, but only navigate from an open
    /// activity view.
    fn activity(
        &mut self,
        message: activity::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        let action = self.activity.update(message, client);
        let task = action.task.map(Message::Activity);
        let (Some(_), Some(instruction)) = (self.sidebar.activity, action.instruction) else {
            return Action::task(task);
        };
        let followed = match instruction {
            activity::Instruction::Open { place, id } => match id {
                Some(id) => Action::task(self.go_to(place, id, client)),
                None => Action::task(self.enter(place.into(), client)),
            },
            activity::Instruction::Follow(link) => Action::instruction(Instruction::Follow(link)),
        };
        followed.batch(task)
    }

    /// Handle a message of the list of posts, or of the cards of threads.
    fn forum(&mut self, message: forum::Message, client: &Client) -> Action<Instruction, Message> {
        let open = self.sidebar.channel();
        let action = self.forum.update(message, client, open);
        let task = action.task.map(Message::Forum);
        let beside = |stream_id, topic: Name| chat::Spot {
            place: chat::Place::topic(stream_id, topic),
            pane: chat::Pane::Beside,
        };
        let Some(instruction) = action.instruction else {
            return Action::task(task);
        };
        let followed = match instruction {
            forum::Instruction::Open(topic) => match open {
                Some(stream_id) => Action::task(self.enter(beside(stream_id, topic), client)),
                None => Action::none(),
            },
            forum::Instruction::Published { stream_id, title } => {
                // Open the new post only if the user is still in the channel
                // and has not opened something else.
                let is_awaited = open == Some(stream_id)
                    && self.chat.selected_topic.is_none()
                    && (self.threads.is_composing() || !self.chat.is_home());
                if is_awaited {
                    Action::task(self.enter(beside(stream_id, title), client))
                } else {
                    Action::none()
                }
            }
            forum::Instruction::Reload => match open {
                Some(stream_id) => {
                    let topics = self.sidebar.reload(stream_id, client);
                    Action::task(topics.map(Message::Sidebar))
                }
                None => Action::none(),
            },
            forum::Instruction::Pictures(msg) => Action::task(self.gallery(msg, client)),
            forum::Instruction::Loaded { stream_id, linked } => {
                let links = self.gallery.read_links(linked, client);
                let links = Action::task(links.map(Message::Gallery));
                // Pick a list or a gallery once enough posts are loaded, and
                // keep it while the channel is open.
                if self.sidebar.layouts.is_undecided(stream_id) && self.arrange(stream_id) {
                    links.with_instruction(Instruction::Persist)
                } else {
                    links
                }
            }
            forum::Instruction::Arrange { stream_id, view } => {
                self.sidebar.layouts.choose(stream_id, view);
                self.arrange(stream_id);
                Action::instruction(Instruction::Persist)
            }
            forum::Instruction::Reactions { message_id, emoji } => {
                self.reacted = Some(reacted::State { message_id, emoji });
                Action::none()
            }
            forum::Instruction::Context(target) => self.open_menu(target),
        };
        followed.batch(task)
    }

    /// Handle a message of the thread list or of the form for a new thread.
    fn threads(
        &mut self,
        message: thread::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        let is_opened = matches!(message, thread::Message::List(true));
        let Some(instruction) = self.threads.update(message) else {
            return if is_opened {
                Action::task(component::thread::list::focus())
            } else {
                Action::none()
            };
        };
        match instruction {
            thread::Instruction::Open(topic) => {
                let Some(stream_id) = self.sidebar.channel() else {
                    return Action::none();
                };
                let place = chat::Place::topic(stream_id, topic);
                Action::task(self.enter(place.into(), client))
            }
            thread::Instruction::Compose => {
                let Some(stream_id) = self.sidebar.channel() else {
                    return Action::none();
                };
                // The form for a new thread is beside the chat, so go
                // back to the chat if a topic fills the main pane.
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
            thread::Instruction::RequestAvatar(id) => {
                Action::instruction(Instruction::AvatarRequest(id))
            }
            thread::Instruction::Forum(msg) => self.forum(msg, client),
        }
    }

    /// Handle a message of the search.
    fn search(
        &mut self,
        message: search::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        if matches!(message, search::Message::Open(_)) {
            if self.sidebar.activity.is_some() {
                return Action::task(component::search::focus());
            }
            // The search panel takes the place of a topic beside the
            // channel and of the member list.
            self.close_beside();
            self.members.leave();
            self.profile.leave();
        }
        let action = self.search.update(message, client);
        let task = action.task.map(Message::Search);
        let followed = match action.instruction {
            Some(search::Instruction::GoTo { place, id }) => {
                Action::task(self.go_to(place, id, client))
            }
            None => Action::none(),
        };
        followed.batch(task)
    }

    /// Handle a message of the menu of the organization.
    fn menu(&mut self, message: menu::Message, client: &Client) -> Action<Instruction, Message> {
        match message {
            menu::Message::HideMuted(hides_muted) => {
                self.sidebar.hides_muted = hides_muted;
                Action::instruction(Instruction::Persist)
            }
            menu::Message::ShowAs(common) => {
                self.sidebar.layouts.fallback = common;
                Action::instruction(Instruction::Persist)
            }
            menu::Message::Notify(change) => Action::instruction(Instruction::Notify(change)),
            menu::Message::CollapseGroups => Action::instruction(Instruction::CollapseGroups),
            menu::Message::CopyAddress => Action::instruction(Instruction::CopyAddress),
            menu::Message::OpenInBrowser => Action::instruction(Instruction::OpenInBrowser),
            menu::Message::ReadChannels => {
                let read = context::Request::ReadChannels;
                let action = self.context(context::Message::Ask(read), client);
                action.with_instruction(Instruction::Switch)
            }
            menu::Message::Settings => {
                self.settings.open();
                Action::instruction(Instruction::Switch)
            }
            menu::Message::SignOut => {
                self.settings.ask_sign_out();
                Action::instruction(Instruction::Switch)
            }
        }
    }

    /// Handle a message of one of the two conversation panes.
    fn chat(
        &mut self,
        message: chat::Message,
        pane: chat::Pane,
        client: &Client,
    ) -> Action<Instruction, Message> {
        let open = self.sidebar.selected.as_ref();
        if let chat::Message::Composer(message) = &message
            && message.is_edit()
            && let Some(open) = open
        {
            let place = match message {
                chat::composer::Message::TextPasted { place, .. }
                    if *place != self.chat.destination(pane, open) =>
                {
                    place.clone()
                }
                _ => self.chat.place_in(pane, open),
            };
            self.typing.press(chat::Spot { place, pane });
        }
        let action = self.chat.update(message, client, open, pane);
        let task = action.task.map(route(pane));
        let Some(instruction) = action.instruction else {
            return Action::task(task);
        };
        let followed = match instruction {
            chat::Instruction::RequestAvatar(id) => {
                Action::instruction(Instruction::AvatarRequest(id))
            }
            chat::Instruction::Loaded(base) => {
                let messages = self.chat.messages(&base);
                self.forum.record(messages);
                let messages = messages.iter().chain(self.chat.passage_messages());
                let linked = messages.filter(|it| content::has_previews(it));
                let links = self.gallery.read_links(linked.map(|it| it.id), client);
                Action::task(links.map(Message::Gallery))
            }
            chat::Instruction::Located {
                relocations,
                channels,
            } => Action::task(self.follow(relocations, &channels, client)),
            chat::Instruction::Persist => Action::instruction(Instruction::Persist),
            chat::Instruction::Pictures(msg) => Action::task(self.gallery(msg, client)),
            chat::Instruction::Uploaded(chat::composer::Uploaded { url, thumbnail }) => {
                if let Some(path) = upload::Path::parse(client.base_url(), &url) {
                    self.gallery.keep(&path, thumbnail);
                }
                Action::none()
            }
            chat::Instruction::Context(target) => self.open_menu(target),
            chat::Instruction::Strip { id, is_sure } => {
                let request = context::Request::Strip(id);
                let message = if is_sure {
                    context::Message::Send(request)
                } else {
                    context::Message::Ask(request)
                };
                self.context(message, client)
            }
            chat::Instruction::ShowThreads => self.threads(thread::Message::List(true), client),
            chat::Instruction::Profile { id, edges } => {
                self.profile(profile::Message::Open { id, edges }, client)
            }
            chat::Instruction::Reactions { message_id, emoji } => {
                self.reacted = Some(reacted::State { message_id, emoji });
                Action::none()
            }
            chat::Instruction::Follow(link) => Action::instruction(Instruction::Follow(link)),
            chat::Instruction::Read(place) => Action::instruction(Instruction::Read(place)),
            chat::Instruction::EditLast(pane) => Action::instruction(Instruction::EditLast(pane)),
        };
        followed.batch(task)
    }

    /// Handle a message of the profile card.
    fn profile(
        &mut self,
        message: profile::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        match message {
            profile::Message::Open { id, edges } => {
                self.card = Some(profile::State::new(id, edges));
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
                let message = self.card.as_ref().and_then(profile::State::message);
                let message = message.map(|(id, words)| (id, words.to_owned()));
                let Some((id, words)) = message else {
                    return Action::none();
                };
                self.card = None;
                self.reacted = None;
                let people = People::new(self.chat.me.into_iter().chain([id]));
                let place = chat::Place::Direct(people.clone());
                let opened = self.enter(place.into(), client);
                let sent = self.chat.say(delivery::To::Direct(people), &words, client);
                Action::task(Task::batch([opened, sent.map(Message::Chat)]))
            }
            profile::Message::Context(msg) => {
                self.card = None;
                self.reacted = None;
                self.context(msg, client)
            }
        }
    }

    /// Choose a list or a gallery for the posts of a channel, by whether the
    /// posts have pictures. Returns whether the layout changed.
    fn arrange(&mut self, stream_id: i64) -> bool {
        let topics = self.sidebar.listing(stream_id).topics();
        let server = self.chat.server();
        let fitting = self.forum.cards.fitting(stream_id, topics, server);
        fitting.is_some_and(|layout| self.sidebar.layouts.fit(stream_id, layout))
    }

    fn open_menu(&mut self, target: context::Target) -> Action<Instruction, Message> {
        self.context.open(target);
        Action::none()
    }

    /// Handle a message of a context menu or of the dialog that it opened.
    fn context(
        &mut self,
        message: context::Message,
        client: &Client,
    ) -> Action<Instruction, Message> {
        let action = self.context.update(message, client);
        let task = action.task.map(Message::Context);
        let Some(instruction) = action.instruction else {
            return Action::task(task);
        };
        let followed = match instruction {
            context::Instruction::Chat(pane, msg) => self.chat(msg, pane, client),
            context::Instruction::Sidebar(msg) => self.sidebar(msg, client),
            context::Instruction::Gallery(msg) => Action::task(self.gallery(msg, client)),
            context::Instruction::Forum(msg) => self.forum(msg, client),
            context::Instruction::Organization(msg) => self.menu(msg, client),
            context::Instruction::Mute(place, value) => {
                Action::instruction(Instruction::Mute(place, value))
            }
            context::Instruction::Notify(change) => {
                Action::instruction(Instruction::Notify(change))
            }
            context::Instruction::Edit { id, pane } => match &self.sidebar.selected {
                Some(open) => Action::task(self.chat.edit(id, pane, open).map(route(pane))),
                None => Action::none(),
            },
            context::Instruction::Write(words) => match &self.sidebar.selected {
                Some(open) => {
                    let pane = self.chat.pane();
                    Action::task(self.chat.insert(&words, open).map(route(pane)))
                }
                None => Action::none(),
            },
        };
        followed.batch(task)
    }

    /// Whether the main pane shows the list of posts of the channel and not a
    /// conversation.
    pub fn lists(&self, org: &org::Org, stream: &Stream) -> bool {
        self.chat.topic(chat::Pane::Main).is_none()
            && sidebar::Shape::of(&self.sidebar, org, stream) == sidebar::Shape::Posts
    }

    /// Apply the [`Front`] of the open channel, and load its messages if it
    /// opens to a conversation. For a channel with its own chat, also load the
    /// first messages of the threads that may have started near the visible
    /// messages.
    pub fn set_front(&mut self, front: &Front, client: &Client) -> Task<Message> {
        self.navigate(|panes| panes.show(front, client))
    }

    fn show(&mut self, front: &Front, client: &Client) -> Task<Message> {
        // A new thread or post that is being written stays open if the channel
        // changes between a chat and posts.
        if let Some(stream_id) = self.sidebar.channel() {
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
        let Some(base) = &self.sidebar.selected else {
            return Task::none();
        };
        let (home, unnamed) = match front {
            Front::Chat(home) => (Some(home), None),
            Front::Unrolled { unnamed } => (None, Some(unnamed.as_ref())),
            Front::Posts | Front::Unknown => (None, None),
        };
        self.chat.unroll(unnamed);
        let messages = self.chat.set_home(base, home, client);
        let messages = messages.map(Message::Chat);
        let has_chat = home.is_some() && self.chat.is_home();
        let Some(stream_id) = base.channel().filter(|_| has_chat) else {
            return messages;
        };
        let place = self.chat.place_in(chat::Pane::Main, base);
        let topics = self.sidebar.listing(stream_id).topics();
        let near = thread::near(&self.chat, &self.forum.cards, &place, topics);
        let threads = self.forum.request(stream_id, near, client);
        Task::batch([messages, threads.map(Message::Forum)])
    }

    /// Whether a topic or the form for a new thread is open beside the channel.
    pub fn has_beside(&self) -> bool {
        self.chat.pane() == chat::Pane::Beside || self.threads.is_composing()
    }

    /// Close the topic or the form beside the channel. The drafts are kept.
    fn close_beside(&mut self) {
        self.chat.close_beside();
        self.threads.leave();
    }

    /// Close the member list, the user profile or the search that covers the
    /// conversation in a narrow window.
    fn close_panels(&mut self) {
        self.members.leave();
        self.profile.leave();
        self.search.put_away();
    }

    /// Whether a side panel is covering the conversation in a narrow window.
    pub fn panel_is_over(&self) -> bool {
        let over = window::Room::Over;
        self.search.is_shown(over) || self.members.is_shown(over) || self.profile.is_shown(over)
    }

    /// The pane for a place that is opened from outside the sidebar. A thread
    /// of the open chat opens beside it, everything else in the main pane.
    fn pane_for(&self, place: &chat::Place) -> chat::Pane {
        let is_here = self.chat.is_home() && self.sidebar.channel() == place.stream_id();
        let is_home = || self.main_place().as_ref() == Some(place);
        if is_here && place.as_topic().is_some() && !is_home() {
            chat::Pane::Beside
        } else {
            chat::Pane::Main
        }
    }

    fn gallery(&mut self, message: gallery::Message, client: &Client) -> Task<Message> {
        self.gallery.update(message, client).map(Message::Gallery)
    }

    /// Whether the member list, or the user profile in a direct conversation,
    /// is shown in this `room`. A topic beside the channel or an open search
    /// hides it.
    pub fn shows_members(&self, room: window::Room) -> bool {
        !self.has_beside()
            && !self.search.is_shown(room)
            && match self.sidebar.people() {
                Some(_) => self.profile.is_shown(room),
                None => self.members.is_shown(room),
            }
    }

    /// The place that is open in the main pane.
    fn main_place(&self) -> Option<chat::Place> {
        let selected = self.sidebar.selected.as_ref();
        selected.map(|it| self.chat.place_in(chat::Pane::Main, it))
    }

    /// The conversation in a pane. `None` if the pane lists posts, is closed or
    /// has nothing open.
    pub fn conversation_in(&self, pane: chat::Pane) -> Option<chat::Place> {
        let open = self.sidebar.selected.as_ref()?;
        let is_there = pane == chat::Pane::Main || self.chat.pane() == pane;
        let place = is_there.then(|| self.chat.place_in(pane, open))?;
        let is_whole = matches!(place, chat::Place::Channel(_));
        (!is_whole || self.chat.is_unrolled()).then_some(place)
    }

    /// The open place and its pane. With a topic beside the channel, that is
    /// the topic.
    pub fn spot(&self) -> Option<chat::Spot> {
        let pane = self.chat.pane();
        self.place().map(|place| chat::Spot { place, pane })
    }

    /// The open channel or topic and its pane, even while looking at Recent,
    /// Feed or Direct Messages.
    pub fn channel_spot(&self) -> Option<chat::Spot> {
        if self.covers_channel() {
            self.previous.clone()
        } else {
            self.spot()
        }
    }

    fn covers_channel(&self) -> bool {
        self.sidebar.people().is_some() || self.sidebar.activity.is_some()
    }

    /// The open place. With a topic beside the channel, that is the topic.
    pub fn place(&self) -> Option<chat::Place> {
        let selected = self.sidebar.selected.as_ref();
        selected.map(|it| self.chat.place(it))
    }

    /// The open channel or direct conversation with its data. `None` if the
    /// channel is not in the sidebar.
    pub fn opened<'a>(&'a self, org: &'a org::Org) -> Option<chat::Open<'a>> {
        Some(match self.sidebar.selected.as_ref()? {
            chat::Base::Channel(id) => {
                let stream = org.streams.iter().find(|stream| stream.id == *id)?;
                chat::Open::Channel(chat::open::Channel {
                    stream,
                    kind: sidebar::kind(&self.sidebar, org, stream),
                    shape: sidebar::Shape::of(&self.sidebar, org, stream),
                    topics: self.sidebar.listing(stream.id).topics(),
                })
            }
            chat::Base::Direct(people) => chat::Open::Direct(chat::open::Direct { people, org }),
        })
    }

    /// Who receives the text that the last key was typed into, for typing
    /// notices. `None` if the text is empty, the recipient is not known or the
    /// conversation is no longer open.
    pub fn recipient(&self, org: &org::Org) -> Option<delivery::To> {
        let chat::Spot { place, pane } = self.typing.at()?;
        let open = self.opened(org)?;
        let is_there = self.conversation_in(*pane).as_ref() == Some(place);
        is_there.then(|| self.chat.recipient(open, *pane))?
    }

    /// Whether the open channel or topic is still the one that was opened after
    /// a restart.
    pub fn is_restored(&self) -> bool {
        let place = self.channel_spot().map(|spot| spot.place);
        self.restored.is_some() && self.restored == place
    }

    /// Open the place that was open before the restart, keeping any covering
    /// view or direct conversation on top.
    pub fn restore(&mut self, spot: chat::Spot, client: &Client) -> Task<Message> {
        self.restored = Some(spot.place.clone());
        self.is_unsure = true;
        if self.covers_channel() {
            self.previous = Some(spot);
            return Task::none();
        }
        self.open(spot, client)
    }

    /// Close the open channel, because the sidebar has none.
    pub fn close_channel(&mut self) {
        self.previous = None;
        if !self.covers_channel() {
            self.navigate(Self::leave);
        }
    }

    /// Close the direct conversation, returning to Recent or Feed if open.
    pub fn close_direct(&mut self) {
        self.navigate(|panes| {
            panes.leave();
            panes.sidebar.activity = panes.previous_activity.take();
        });
    }

    fn leave(&mut self) {
        self.sidebar.selected = None;
        self.search.enter(Scope::Channels);
        self.threads.close();
        self.chat.leave();
    }

    /// Go up to the channel if the topic that was opened after a restart no
    /// longer exists, unless something is written in it. Only the first topic
    /// list of the channel, `stream_id`, is used for that: a topic that is
    /// missing in a later one can have been renamed.
    fn leave_missing_topic(&mut self, stream_id: i64) {
        let is_here = self
            .restored
            .as_ref()
            .is_some_and(|it| it.stream_id() == Some(stream_id));
        if !self.is_unsure || !is_here || self.chat.is_catching_up() {
            return;
        }
        self.is_unsure = false;
        let Some(spot) = self.channel_spot().filter(|_| self.is_restored()) else {
            return;
        };
        let place = spot.place;
        let (sidebar::Listing::Known(topics), Some(name)) =
            (self.sidebar.listing(stream_id), place.name())
        else {
            return;
        };
        let is_missing = !topics.iter().any(|topic| topic.name == *name);
        if is_missing && !self.chat.is_writing(&place) {
            match &mut self.previous {
                Some(previous) => *previous = chat::Place::channel(stream_id).into(),
                None => self.chat.close_topic(),
            }
        }
    }

    /// Open a place in a pane.
    pub fn open(&mut self, spot: chat::Spot, client: &Client) -> Task<Message> {
        self.navigate(|panes| panes.enter(spot, client))
    }

    fn enter(&mut self, spot: chat::Spot, client: &Client) -> Task<Message> {
        let chat::Spot { place, pane } = spot;
        self.threads.close();
        let base = place.base();
        self.previous = base.people().and_then(|_| self.channel_spot());
        self.previous_activity = base
            .people()
            .and_then(|_| self.sidebar.activity.or(self.previous_activity));
        self.search.enter(match &base {
            chat::Base::Channel(_) => Scope::Channels,
            chat::Base::Direct(people) => Scope::Direct(people.clone()),
        });
        let is_open = self.sidebar.selected.as_ref() == Some(&base);
        let topics = self.sidebar.select(base.clone(), client);
        let topics = topics.map(Message::Sidebar);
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

    /// Whether a menu, a dialog, a card or a picture is open on top of the
    /// window or of a message.
    pub fn is_covered(&self) -> bool {
        self.settings.is_open() || self.has_overlay()
    }

    /// Like [`Self::is_covered`], but the settings don't count. All of these
    /// are on top of the settings.
    pub fn has_overlay(&self) -> bool {
        self.context.is_open()
            || self.card.is_some()
            || self.reacted().is_some()
            || self.context.dialog().is_some()
            || self.gallery.is_open()
            || self.settings.is_asking()
            || self.threads.is_listed()
            || self.chat.reactions.is_open()
    }

    /// The message in the reactions dialog, as long as it has reactions.
    pub fn reacted(&self) -> Option<(&reacted::State, &message::Message)> {
        let reacted = self.reacted.as_ref()?;
        let id = reacted.message_id;
        let message = self.chat.message(id);
        let message = message.or_else(|| self.forum.cards.message(id))?;
        (!message.reactions.is_empty()).then_some((reacted, message))
    }

    /// Update the reactions dialog after a change: select another emoji if the
    /// open one is gone, and close it if no reactions are left.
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

    /// Close the menus, cards, pictures and settings that are on top of the
    /// window.
    pub fn uncover(&mut self) {
        self.context.close();
        self.card = None;
        self.reacted = None;
        self.gallery.close();
        self.settings.close();
        let _ = self.threads.update(thread::Message::List(false));
    }

    /// Open the place of a message, and scroll to the message.
    fn go_to(&mut self, place: chat::Place, id: i64, client: &Client) -> Task<Message> {
        let pane = self.pane_for(&place);
        // If the conversation is open already, only its scroll position
        // changes.
        let opened = if self.conversation_in(pane).as_ref() == Some(&place) {
            Task::none()
        } else {
            let place = place.clone();
            self.enter(chat::Spot { place, pane }, client)
        };
        let spot = chat::Spot { place, pane };
        let found = self.chat.go_to(spot, id, client).map(route(pane));
        Task::batch([opened, found])
    }

    /// Handle a real-time event from the Zulip event queue.
    ///
    /// Realm-scoped events (e.g. Presence, Subscription) are handled by the
    /// parent [`crate::org::Org`]; this method sees only the events that affect
    /// UI state owned by `Panes`. `channels` are the ones that the signed-in user
    /// is subscribed to.
    pub fn handle_event(
        &mut self,
        event: event_queue::Event,
        client: &Client,
        channels: &[i64],
    ) -> Task<Message> {
        // A new name for the open topic doesn't open another place, so what is
        // on top of it stays.
        let is_renamed = Relocation::from_event(&event).is_some_and(|it| it.stays());
        let task = if is_renamed {
            self.receive(event, client, channels)
        } else {
            self.navigate(|panes| panes.receive(event, client, channels))
        };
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
            is_unsubscribed: !channels.contains(&it.to.stream_id),
            ..it
        });
        match event {
            event_queue::Event::Message(msg) => {
                self.forum.record([&msg]);
                let lacks_topics = msg.stream_id.filter(|id| self.sidebar.lacks_topics(*id));
                let linked = content::has_previews(&msg).then_some(msg.id);
                let links = self.gallery.read_links(linked, client);
                self.typing.receive(&msg);
                self.chat.insert_message(msg);
                let topics = match lacks_topics {
                    Some(id) => self.sidebar.reload(id, client).map(Message::Sidebar),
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
                    // The server also sends this event when it has fetched the
                    // previews of links.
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
                // Topics that lost their last message are gone, so load the
                // lists again.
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
            // The organization handles these itself.
            event_queue::Event::Subscription { .. }
            | event_queue::Event::Channel { .. }
            | event_queue::Event::Topic(_)
            | event_queue::Event::Rights(_)
            | event_queue::Event::Direct(_)
            | event_queue::Event::Unread(_)
            | event_queue::Event::CustomEmoji(_)
            | event_queue::Event::Linkifiers(_)
            | event_queue::Event::Folder(_)
            | event_queue::Event::User(_)
            | event_queue::Event::Presence(_)
            | event_queue::Event::Status { .. }
            | event_queue::Event::Typing(_)
            | event_queue::Event::TypingPolicy(_)
            | event_queue::Event::Setting { .. } => Task::none(),
            // The server only sends it to keep the connection open.
            event_queue::Event::Heartbeat => Task::none(),
        }
    }

    /// Apply the topics that were found to have moved while the connection was
    /// lost, then load the open conversation. `channels` are the ones that the
    /// signed-in user is subscribed to.
    fn follow(
        &mut self,
        mut moves: Vec<Relocation>,
        channels: &[i64],
        client: &Client,
    ) -> Task<Message> {
        for relocation in &mut moves {
            relocation.is_unsubscribed = !channels.contains(&relocation.to.stream_id);
        }
        if let Some(previous) = &mut self.previous {
            previous.place.relocate(&moves);
        }
        let destination = self.destination(&moves);
        if destination.is_some() {
            // The open topic moved to another channel. Close it here and open
            // it there below, with its draft.
            self.leave();
        }
        self.context.relocate(&moves);
        self.chat.find(&moves, self.sidebar.selected.as_ref());
        let mut tasks = Vec::new();
        for relocation in &mut moves {
            // The cards can hold older messages than the lists, which load
            // again below.
            relocation.is_whole = false;
            let cards = self.forum.relocate(relocation, false, client);
            tasks.push(cards.map(Message::Forum));
        }
        let changed = moves.iter();
        let changed = changed.flat_map(|it| [it.from.stream_id, it.to.stream_id]);
        tasks.push(self.reload_topics(changed.collect::<HashSet<i64>>(), client));
        if let Some(spot) = destination {
            tasks.push(self.enter(spot, client));
        }
        let messages = self.chat.catch_up(client, self.sidebar.selected.as_ref());
        tasks.push(messages.map(Message::Chat));
        Task::batch(tasks)
    }

    /// The new place of the open topic, if it moved to another channel that the
    /// signed-in user is subscribed to.
    fn destination(&self, moves: &[Relocation]) -> Option<chat::Spot> {
        let chat::Spot { place, pane } = self.spot()?;
        let open = place.as_topic()?;
        let moved = relocation::of_topic(moves, open.stream_id, &open.name)?;
        let place = chat::Place::topic(moved.to.stream_id, &moved.to.name);
        (!moved.stays() && !moved.is_unsubscribed).then_some(chat::Spot { place, pane })
    }

    /// Apply a move of messages to another topic in every pane.
    fn relocate(&mut self, relocation: &Relocation, client: &Client) -> Task<Message> {
        // During the search for moved topics, another topic can already have
        // the old name.
        let destination = self
            .destination(slice::from_ref(relocation))
            .filter(|_| !self.chat.is_catching_up());
        if destination.is_some() {
            // The open topic moved to another channel. Close it here and open
            // it there below, with its draft.
            self.leave();
        }
        let to = &relocation.to;
        let mut there = self.sidebar.listing(to.stream_id).topics().iter();
        let joins = !relocation.is_respelled() && there.any(|topic| topic.name == to.name);
        self.sidebar.relocate(relocation);
        if let Some(previous) = &mut self.previous {
            previous.place.relocate(slice::from_ref(relocation));
        }
        self.search
            .follow(search::Change::Moved(relocation.clone()));
        self.context.relocate(slice::from_ref(relocation));
        let base = self.sidebar.selected.as_ref();
        self.chat.relocate(relocation, base);
        let cards = self.forum.relocate(relocation, joins, client);
        let cards = cards.map(Message::Forum);
        let opened = match destination {
            Some(spot) => self.enter(spot, client),
            None => Task::none(),
        };
        // The new topic can have more messages than the ones that moved.
        let messages = self.chat.refresh(client, self.sidebar.selected.as_ref());
        let loads = Task::batch([cards, opened, messages.map(Message::Chat)]);
        if relocation.is_whole {
            return loads;
        }
        // Only the server knows which topics are left and what their newest
        // messages are.
        let channels = HashSet::from([relocation.from.stream_id, relocation.to.stream_id]);
        Task::batch([loads, self.reload_topics(channels, client)])
    }

    /// Load the topic lists of these channels again, if they were loaded
    /// before.
    fn reload_topics(
        &mut self,
        channels: impl IntoIterator<Item = i64>,
        client: &Client,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        for id in channels {
            if self.sidebar.topics.contains_key(&id) {
                tasks.push(self.sidebar.reload(id, client).map(Message::Sidebar));
            }
        }
        Task::batch(tasks)
    }

    /// Load the topic lists of these channels, and the topics that the
    /// signed-in user takes part in, for the sidebar.
    pub fn prefetch(&mut self, user_id: i64, channels: Vec<i64>, client: &Client) -> Task<Message> {
        self.sidebar
            .prefetch(user_id, channels, client)
            .map(Message::Sidebar)
    }

    /// Load what was missed while the connection was lost. `channels` are the
    /// ones that the signed-in user is subscribed to.
    pub fn resume(&mut self, client: &Client, channels: Vec<i64>) -> Task<Message> {
        let topics = self.sidebar.resume(client).map(Message::Sidebar);
        let messages = self
            .chat
            .resume(client, self.sidebar.selected.as_ref(), channels)
            .map(Message::Chat);
        let found = self.search.resume(client).map(Message::Search);
        let activity = self.activity.resume(client).map(Message::Activity);
        Task::batch([topics, messages, found, activity])
    }
}

/// The message variant that wraps the chat messages of a pane.
pub fn route(pane: chat::Pane) -> fn(chat::Message) -> Message {
    match pane {
        chat::Pane::Main => Message::Chat,
        chat::Pane::Beside => Message::Beside,
    }
}

/// The sidebar of the open organization: its name with the menu, and its
/// channels.
pub fn sidebar<'a>(
    panes: &'a Panes,
    org: &'a org::Org,
    channels: channel::Style,
    now: i64,
) -> Element<'a, Message> {
    let topic = panes.chat.selected_topic.as_ref();
    let open = topic.map(|topic| (topic, panes.chat.pane()));
    let rows = sidebar::rows(&panes.sidebar, &panes.chat, org, open, channels, now)
        .into_iter()
        .map(|row| row.map(Message::Sidebar).boxed())
        .collect();
    let heading = menu::view(panes, org).map(Message::Menu).boxed();
    let open = context::Message::Open(context::Target::Organization);
    let heading = component::context::target(heading, Message::Context(open));
    let menu = context::Message::Open(context::Target::Sidebar);
    window::sidebar(heading.into(), rows, Message::Context(menu))
}

/// The bar with the signed-in user and the settings button. `None` if the
/// server has not said yet who the user is.
pub fn user_bar<'a>(
    panes: &'a Panes,
    org: &'a org::Org,
    shared: settings::Shared<'a>,
) -> Option<Element<'a, Message>> {
    let user = org.self_user.as_ref()?;
    let bar = settings::view(&panes.settings, org, user, shared);
    Some(bar.map(Message::Settings).boxed())
}

/// The current organization view, conversation or list of posts, with any
/// panels beside it.
pub fn conversation<'a>(
    panes: &'a Panes,
    org: &'a org::Org,
    settings: chat::Settings<'a>,
) -> Element<'a, Message> {
    if let Some(view) = panes.sidebar.activity {
        let content = window::conversation(
            move |room, _| {
                header::activity(panes, view, room)
                    .map(Message::Header)
                    .boxed()
            },
            move || {
                activity::view(&panes.activity, view, org, settings)
                    .map(Message::Activity)
                    .boxed()
            },
            move |room| panel(panes, org, settings, room),
            Message::LeaveMembers,
            None,
        );
        let clear = activity::clear(&panes.activity, view).map(Message::Activity);
        return component::search::closing(content, clear);
    }
    let open = panes.opened(org);
    let channel = open.and_then(chat::Open::channel);
    let listed = channel.filter(|open| panes.lists(org, open.stream));
    let list = listed.map(|open| forum::List {
        stream: open.stream,
        topics: panes.sidebar.listing(open.stream.id),
        layout: panes.sidebar.layouts.of(open.stream.id),
        allows_chat: sidebar::allows_chat(org, open.stream),
        gallery: &panes.gallery,
        open: panes.chat.topic(chat::Pane::Beside),
    });
    let threads = channel.map_or_else(Vec::new, |open| match open.shape {
        sidebar::Shape::Chat {
            home,
            has_threads: true,
        } if panes.chat.is_home() => thread::started(panes, open.stream.id, home),
        _ => Vec::new(),
    });
    let beside = channel.filter(|_| panes.has_beside());
    let beside = beside.map(|open| window::Beside {
        view: Box::new(move |is_alone| {
            if panes.threads.is_composing()
                && let Some(form) = thread::form(panes, open.stream.id)
            {
                return form.map(Message::Threads).boxed();
            }
            let header = header::beside(panes, open, org, is_alone, settings);
            let pane = chat::Pane::Beside;
            let messages = chat::view(
                &panes.chat,
                pane,
                Some(chat::Open::Channel(open)),
                org,
                settings,
                &panes.gallery,
                &panes.typing,
                &[],
            );
            window::with_header(
                header.map(Message::Header).boxed(),
                messages.map(Message::Beside).boxed(),
            )
        }),
        width: panes.beside,
        on_drag: Message::Drag,
        on_leave: Message::Escape,
    });
    let conversation = window::conversation(
        move |room, most| {
            header::view(panes, open, org, settings, room, most)
                .map(Message::Header)
                .boxed()
        },
        move || match list {
            Some(list) => forum::view(&panes.forum, list, org, settings)
                .map(Message::Forum)
                .boxed(),
            None => chat::view(
                &panes.chat,
                chat::Pane::Main,
                open,
                org,
                settings,
                &panes.gallery,
                &panes.typing,
                &threads,
            )
            .map(Message::Chat)
            .boxed(),
        },
        move |room| panel(panes, org, settings, room),
        Message::LeaveMembers,
        beside,
    );
    let is_searching = panes.search.is_shown(window::Room::Beside);
    let on_close = is_searching.then_some(Message::Search(search::Message::Close));
    let conversation = component::search::closing(conversation, on_close);
    panes.gallery.over(conversation, Message::Gallery)
}

/// The panel at the right of a conversation, Recent or Feed: the search, the
/// member list or the user profile. `None` if it is hidden.
fn panel<'a>(
    panes: &'a Panes,
    org: &'a org::Org,
    settings: chat::Settings<'a>,
    room: window::Room,
) -> Option<Element<'a, Message>> {
    if panes.search.is_shown(room) {
        let found = search::view(&panes.search, org, settings, room);
        return Some(found.map(Message::Search).boxed());
    }
    if !panes.shows_members(room) {
        return None;
    }
    let on_menu = |id| {
        let target = context::Target::Person(id);
        Message::Context(context::Message::Open(target))
    };
    let on_press = |id, edges| Message::Profile(profile::Message::Open { id, edges });
    let (names, is_compact) = (settings.names, settings.is_compact);
    Some(match panes.sidebar.people() {
        Some(people) => match org.partner(people) {
            Some(id) => profile::view(org, id, settings.now),
            None => members::group(org, people, names, is_compact, on_press, on_menu),
        },
        None => members::view(org, names, is_compact, on_press, on_menu),
    })
}

/// What the main pane shows when a channel opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Front {
    /// The topic that is the channel's own chat.
    Chat(Name),
    /// The messages of all its topics in one list. `unnamed` is the topic for
    /// messages without a topic, if the channel allows them.
    Unrolled { unnamed: Option<Name> },
    /// The list of posts, with a card for each topic.
    Posts,
    /// Not known, because the topics are still loading.
    Unknown,
}

impl From<sidebar::Shape<'_>> for Front {
    fn from(shape: sidebar::Shape<'_>) -> Self {
        match shape {
            sidebar::Shape::Chat { home, .. } => Self::Chat(home.clone()),
            sidebar::Shape::Unrolled { unnamed } => Self::Unrolled {
                unnamed: unnamed.cloned(),
            },
            sidebar::Shape::Posts => Self::Posts,
            sidebar::Shape::Unknown => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, FORUM, OPEN};
    use crate::panes::relocation::Topic;
    use crate::panes::sidebar::joined::Author;
    use canard_model::message;
    use ui::content::text_editor::{self, Edit};
    use ui::runtime::keyboard::key::Named;
    use ui::testing;

    fn update(panes: &mut Panes, message: Message) {
        let _ = panes.update(message, &fixture::nowhere());
    }

    fn typed() -> text_editor::Action {
        text_editor::Action::Edit(Edit::Insert('a'))
    }

    /// The panes while a new post is being sent.
    fn publishing() -> Panes {
        let mut panes = fixture::org().panes.unwrap();
        update(
            &mut panes,
            Message::Sidebar(sidebar::Message::Select(FORUM)),
        );
        for message in [
            forum::Message::Title("Oars for sale".into()),
            forum::Message::Compose,
            forum::Message::Write(typed()),
            forum::Message::Publish,
        ] {
            update(&mut panes, Message::Forum(message));
        }
        panes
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
        let mut panes = publishing();
        update(&mut panes, published());
        assert_eq!(
            panes.chat.selected_topic.as_ref().map(Name::as_str),
            Some("Oars for sale")
        );
    }

    #[test]
    fn a_new_post_does_not_open_after_a_switch_to_another_place() {
        let mut panes = publishing();
        let open = sidebar::Message::SelectTopic {
            stream_id: FORUM,
            topic: "Spare propeller".into(),
        };
        update(&mut panes, Message::Sidebar(open));
        update(&mut panes, published());
        assert_eq!(
            panes.chat.selected_topic.as_ref().map(Name::as_str),
            Some("Spare propeller")
        );

        let mut panes = publishing();
        update(&mut panes, Message::Sidebar(sidebar::Message::Select(OPEN)));
        update(&mut panes, published());
        assert_eq!(panes.sidebar.channel(), Some(OPEN));
        assert_eq!(panes.chat.selected_topic, None);
    }

    #[test]
    fn a_thread_opens_beside_its_chat_and_the_sidebar_opens_it_in_full() {
        let mut panes = fixture::org().panes.unwrap();
        let topic = || Name::from("night shift");
        let shown = || Message::Chat(chat::Message::SelectTopic(topic()));
        update(&mut panes, shown());
        assert_eq!(
            panes.chat.topic(chat::Pane::Beside),
            Some(&"night shift".into())
        );
        assert_eq!(panes.main_place(), Some(chat::Place::topic(OPEN, "")));
        assert!(!panes.shows_members(window::Room::Beside));

        let open = context::Message::Sidebar(sidebar::Message::SelectTopic {
            stream_id: OPEN,
            topic: topic(),
        });
        update(&mut panes, Message::Header(header::Message::Menu(open)));
        assert_eq!(
            panes.chat.topic(chat::Pane::Main),
            Some(&"night shift".into())
        );
        assert!(panes.shows_members(window::Room::Beside));

        update(&mut panes, Message::Sidebar(sidebar::Message::Select(OPEN)));
        update(&mut panes, shown());
        assert_eq!(panes.chat.pane(), chat::Pane::Beside);
        let open = sidebar::Message::SelectTopic {
            stream_id: OPEN,
            topic: topic(),
        };
        update(&mut panes, Message::Sidebar(open));
        assert_eq!(
            panes.chat.topic(chat::Pane::Main),
            Some(&"night shift".into())
        );
        assert_eq!(panes.chat.topic(chat::Pane::Beside), None);
    }

    #[test]
    fn compact_member_lists_keep_profile_and_menu_clicks_beside_or_over_the_chat() {
        let mut org = fixture::org();
        let mut panes = org.panes.take().unwrap();
        let mut settings = chat::Settings {
            theme: &testing::theme(),
            palette: &testing::palette(),
            names: name::Style::Colorful,
            channels: channel::Style::Plain,
            is_compact: false,
            hides_timestamps: false,
            now: fixture::NOW,
            several: false,
            previews: true,
        };
        for group in [false, true] {
            if group {
                let place = chat::Place::Direct(People::new([1, 2, 5]));
                let _ = panes.open(place.into(), &fixture::nowhere());
            }
            panes.members.show(window::Room::Over);
            panes.profile.show(window::Room::Over);
            for width in [1000.0, 700.0] {
                for compact in [false, true] {
                    settings.is_compact = compact;
                    let mut ui =
                        testing::view(conversation(&panes, &org, settings), (width, 800.0));
                    assert_eq!(ui.find("N").is_err(), compact);
                    ui.click("Noor Haddad").unwrap();
                    assert!(ui.drain().any(|event| matches!(
                        event,
                        Message::Profile(profile::Message::Open { id: 5, .. })
                    )));
                    testing::click_right(&mut ui, "Noor Haddad");
                    assert!(ui.into_messages().any(|event| matches!(
                        event,
                        Message::Context(context::Message::Open(context::Target::Person(5)))
                    )));
                }
            }
        }

        // A one-to-one conversation still shows the other person's full profile.
        let place = chat::Place::Direct(People::new([1, 5]));
        let _ = panes.open(place.into(), &fixture::nowhere());
        settings.is_compact = true;
        let mut ui = testing::view(conversation(&panes, &org, settings), (1000.0, 800.0));
        assert!(ui.find("NH").is_ok() && ui.find("Role").is_ok());
    }

    #[test]
    fn opening_the_members_closes_the_topic_beside_the_chat() {
        let mut panes = fixture::org().panes.unwrap();
        panes.members.is_hidden = true;
        let beside = Message::Chat(chat::Message::SelectTopic("night shift".into()));
        update(&mut panes, beside.clone());
        let leave = Message::Header(header::Message::LeaveBeside);
        update(&mut panes, leave);
        assert!(!panes.shows_members(window::Room::Beside), "as they were");
        update(&mut panes, beside);
        let members = header::Message::ToggleMembers(window::Room::Beside);
        update(&mut panes, Message::Header(members));
        assert!(panes.shows_members(window::Room::Beside));
        assert_eq!(panes.place(), Some(chat::Place::channel(OPEN)));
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
        let mut panes = org.panes.take().unwrap();
        panes.sidebar.record(
            &fixture::message(60, 1, "night shift", 100, ""),
            Author::Oneself,
        );
        let open = chat::Message::SelectTopic("night shift".into());
        update(&mut panes, Message::Chat(open));
        let resolved = "\u{2714} night shift";
        let relocation = Relocation {
            ids: vec![10, 11],
            from: Topic::new(OPEN, "night shift"),
            to: Topic::new(OPEN, resolved),
            is_whole: true,
            is_unsubscribed: false,
        };
        let _ = panes.handle_event(event(&relocation), &fixture::nowhere(), &[]);
        assert_eq!(
            panes.chat.selected_topic.as_ref().map(Name::as_str),
            Some(resolved)
        );
        let joined = panes.sidebar.joined.recent(OPEN, 100);
        assert!(joined.contains(&&resolved.into()) && !joined.contains(&&"night shift".into()));
        let topics = panes.sidebar.listing(OPEN).topics();
        let names: Vec<&str> = topics.iter().map(|topic| topic.name.as_str()).collect();
        assert!(names.contains(&resolved) && !names.contains(&"night shift"));
    }

    #[test]
    fn a_profile_card_stays_when_the_open_topic_gets_a_new_name() {
        const GENERAL: i64 = 3;
        for (stream_id, stays) in [(OPEN, true), (GENERAL, false)] {
            let mut panes = fixture::org().panes.unwrap();
            let open = chat::Message::SelectTopic("night shift".into());
            update(&mut panes, Message::Chat(open));
            let edges = Default::default();
            let card = profile::Message::Open { id: 2, edges };
            update(&mut panes, Message::Profile(card));
            let moved = event_queue::Event::UpdateMessage {
                message_id: 10,
                content: None,
                rendered_content: None,
                topic: Some("late shift".into()),
                message_ids: vec![10, 11],
                new_stream_id: Some(stream_id),
                stream_id: Some(OPEN),
                old_topic: Some("night shift".into()),
                is_whole_topic: true,
            };
            let _ = panes.handle_event(moved, &fixture::nowhere(), &[OPEN, GENERAL]);
            assert_eq!(
                panes.place(),
                Some(chat::Place::topic(stream_id, "late shift"))
            );
            assert_eq!(panes.card.is_some(), stays);
        }
    }

    #[test]
    fn only_the_first_list_after_a_restart_closes_a_topic_that_is_gone() {
        const GENERAL: i64 = 3;
        let listed = |panes: &mut Panes, name: &str| {
            let topic = canard_model::topic::Topic {
                name: name.into(),
                max_id: 50,
            };
            let loaded = sidebar::Message::TopicsLoaded {
                stream_id: GENERAL,
                topics: Ok(vec![topic]),
            };
            update(panes, Message::Sidebar(loaded));
        };
        for names in [["tide", "rope"], ["rope", "tide"]] {
            let mut panes = Panes::new("https://harbor.example");
            let tide = chat::Place::topic(GENERAL, "tide");
            let _ = panes.restore(tide.clone().into(), &fixture::nowhere());
            listed(&mut panes, names[0]);
            let is_there = names[0] == "tide";
            assert_eq!(panes.place() == Some(tide.clone()), is_there);
            // Later the topic is renamed, for example because it is resolved,
            // and the list shows that before the event arrives.
            listed(&mut panes, names[1]);
            assert_eq!(panes.place() == Some(tide), is_there);
        }
    }

    #[test]
    fn a_topic_without_messages_is_still_where_the_person_writes() {
        const GENERAL: i64 = 3;
        let topics = |names: &[&str]| sidebar::Message::TopicsLoaded {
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
        let mut panes = org.panes.take().unwrap();
        let open = sidebar::Message::SelectTopic {
            stream_id: GENERAL,
            topic: "boats".into(),
        };
        update(
            &mut panes,
            Message::Sidebar(sidebar::Message::Select(GENERAL)),
        );
        // The first list has one topic, so the channel does not count as a
        // forum.
        update(&mut panes, Message::Sidebar(topics(&["lunch"])));
        update(&mut panes, Message::Sidebar(topics(&["boats", "lunch"])));
        update(&mut panes, Message::Sidebar(open));
        for (id, topic) in [(60, "boats"), (61, "lunch")] {
            let message = message::Message {
                stream_id: Some(GENERAL),
                ..fixture::message(id, 2, topic, 100, topic)
            };
            let _ = panes.handle_event(
                event_queue::Event::Message(message),
                &fixture::nowhere(),
                &[],
            );
        }
        let deleted = event_queue::Event::DeleteMessage {
            message_ids: vec![60],
        };
        let _ = panes.handle_event(deleted, &fixture::nowhere(), &[]);
        update(&mut panes, Message::Sidebar(topics(&["lunch"])));
        let composer = chat::Message::Composer(chat::composer::Message::Typed(typed()));
        update(&mut panes, Message::Chat(composer));

        let settings = chat::Settings {
            theme: &testing::theme(),
            palette: &testing::palette(),
            names: name::Style::Plain,
            channels: channel::Style::Plain,
            is_compact: false,
            hides_timestamps: false,
            now: fixture::NOW,
            several: false,
            previews: true,
        };
        let mut ui = testing::view(conversation(&panes, &org, settings), (1000.0, 800.0));
        // The header still shows the topic, and its deleted message is gone.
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
        let mut panes = org.panes.take().unwrap();
        let shown = chat::Message::SelectTopic("night shift".into());
        update(&mut panes, Message::Chat(shown));
        let key = || chat::Message::Composer(chat::composer::Message::Typed(typed()));
        let topic = |panes: &Panes| {
            let to = panes.recipient(&org)?;
            Some(to.topic()?.name.clone())
        };
        assert_eq!(topic(&panes), None);
        update(&mut panes, Message::Beside(key()));
        assert_eq!(
            topic(&panes).as_ref().map(Name::as_str),
            Some("night shift")
        );
        // The topic beside the channel still has its draft, but the last key
        // was in the main pane.
        update(&mut panes, Message::Chat(key()));
        assert_eq!(topic(&panes).as_ref().map(Name::as_str), Some(""));

        // Text that was pasted for another place does not count for this one.
        let pasted = chat::composer::Message::TextPasted {
            place: chat::Place::topic(OPEN, "timetable"),
            text: "late".to_owned().into(),
        };
        update(&mut panes, Message::Chat(chat::Message::Composer(pasted)));
        assert_eq!(topic(&panes), None);
        // Neither does a key that was pressed before the user opened another
        // topic.
        update(&mut panes, Message::Beside(key()));
        let other = chat::Message::SelectTopic("timetable".into());
        update(&mut panes, Message::Chat(other));
        assert_eq!(topic(&panes), None);
    }

    #[tokio::test]
    async fn a_picture_of_ones_own_is_shown_without_a_download() {
        use chat::composer;

        const GENERAL: i64 = 2;

        let (_server, client) = fixture::server().await;
        let mut panes = Panes::new(client.base_url());
        let _ = panes
            .sidebar
            .select(chat::Base::Channel(GENERAL), &fixture::nowhere());
        panes.chat.selected_topic = Some("boats".into());
        let place = panes.place().unwrap();
        let send = |message| Message::Chat(chat::Message::Composer(message));
        let submit = composer::Message::Submit(place.clone());
        let paste = composer::Message::ImagePasted {
            place,
            image: testing::bitmap(),
        };
        for message in [send(paste), send(submit)] {
            let mut messages = vec![message];
            while let Some(message) = messages.pop() {
                let task = panes.update(message, &client).task;
                messages.extend(testing::finish(task).await);
            }
        }
        let page = canard_client::api::message::newest_of_topic(&client, GENERAL, "boats");
        let sent = page.await.unwrap().unwrap();
        let (_, pictures) = chat::content::split(&sent.content, client.base_url());
        let shown = panes.gallery.uploaded(&pictures[0].path);
        assert_eq!(shown.unwrap().pixels, (1, 1));
        // The uploaded picture stays in memory after leaving the place.
        panes.gallery.leave();
        assert!(panes.gallery.uploaded(&pictures[0].path).is_some());
    }
}
