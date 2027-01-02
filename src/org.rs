//! UI-side representation of a connected Zulip organization.
//!
//! Composes [`canard_model::org::Org`] as identity info (url/name/icon_url)
//! with UI-only fields (decoded icon handle, event-queue client, running `Panes`)
//! plus realm-scoped state (users, self, presence, avatar cache).

pub mod alerts;
pub mod direct;
pub mod disk;
pub mod emoji;
pub mod linkifier;
pub mod muting;
pub mod seen;
pub mod unread;

use std::collections::HashMap;
use std::sync::Arc;

use canard_client::Client;
use canard_client::event_queue;
use canard_client::event_queue::rights::Rights;
use canard_client::link::{self, Target};
use canard_client::presence;
use canard_model::folder;
use canard_model::group;
use canard_model::linkifier::Linkifier;
use canard_model::message;
use canard_model::people::People;
use canard_model::profile;
use canard_model::status;
use canard_model::stream;
use canard_model::topic::{Name, Visibility};
use canard_model::user;
use ui::component::anchor::Edges;
use ui::component::{context, organization};
use ui::content::image;
use ui::runtime::{self, Task, task};
use ui::{Action, Element};

use crate::appearance;
use crate::avatar;
use crate::cache;
use crate::logo;
use crate::notification;
use crate::panes::chat::{Base, Place};
use crate::panes::relocation::{Relocation, Topic};
use crate::panes::sidebar::joined::Author;
use crate::panes::sidebar::layouts::Layouts;
use crate::panes::{self, Panes};
use crate::session;
use crate::tray;
use crate::update;

/// Messages emitted by an [`Org`]'s own async work.
///
/// The parent (`canard::Canard`) wraps this via `canard::Message::Org`. The
/// `Org` itself is oblivious to the parent's message shape.
#[derive(Debug, Clone)]
pub enum Message {
    /// The server has a new icon for the organization. `None` if the saved one
    /// is still right or the download failed.
    IconLoaded(Option<image::Handle>),
    /// Avatar fetch task completed (handle on success, `None` on failure).
    AvatarLoaded {
        user_id: i64,
        handle: Option<image::Handle>,
    },
    /// The server responded to a change of what is muted.
    Muted(muting::Answer),
    /// The server responded to a change of the notification settings.
    Chosen(alerts::Answer),
    /// A message about marking messages as read.
    Unread(unread::Message),
    /// A message about marking single messages as read, which were seen among
    /// those of other topics.
    Seen(seen::Message),
    /// The names or images of emoji were loaded.
    Emoji(emoji::Message),
    /// The server responded with the times of the newest direct messages.
    Dated(direct::Times),
    /// A message from the running `Panes`.
    Panes(panes::Message),
}

/// What an [`Org`] can't do alone, because it concerns the whole app or the
/// other organizations.
pub enum Instruction {
    /// Show this organization.
    Switch,
    /// A message about updates of the app.
    Update(update::Message),
    /// Change how the whole app looks.
    Appearance(appearance::Message),
    /// Drop the website previews that are in memory, in every organization.
    ForgetSites,
    /// Change a notification setting of this computer.
    Notification(notification::setting::Change),
    /// A message about the icon in the menu bar.
    Tray(tray::Message),
    /// Remove this organization and its account.
    SignOut,
}

/// A connected Zulip organization (UI-side).
pub struct Org {
    pub id: Id,
    /// Identity info (url/name/icon_url). `url` is set from the account at
    /// construction; `name` + `icon_url` are populated from the register
    /// response on connect.
    pub info: canard_model::org::Org,
    /// Decoded realm icon handle (separate because decoding is async).
    pub icon: Option<image::Handle>,
    /// The running download of a newer icon. Dropping this cancels it.
    icon_load: Option<task::Handle>,
    pub account: session::Account,
    pub client: Client,
    /// The running event queue. Dropping this stops it.
    pub queue: Option<task::Handle>,
    /// `None` while the event queue is still connecting.
    pub panes: Option<Panes>,
    /// The authenticated user. `None` until the register response arrives.
    pub self_user: Option<user::User>,
    /// All users in the realm. Empty until the register response arrives.
    pub users: Vec<user::User>,
    /// Deactivated users and system bots. They can appear in conversations, but
    /// not in the list of members.
    pub others: Vec<user::User>,
    /// The custom profile fields of the organization.
    pub fields: Vec<profile::Field>,
    /// The direct conversations, and who the user can write to.
    pub direct: direct::State,
    /// Streams this user is subscribed to. Empty until the register response
    /// arrives. Kept sorted by lowercased name.
    pub streams: Vec<stream::Stream>,
    /// Realm-level default topics policy. `None` on older Zulip servers
    /// (pre-FL 392) or until the register response lands. Used as the
    /// fallback for streams whose own `topics_policy` is `Inherit` or
    /// missing.
    pub realm_topics_policy: Option<stream::topics::Policy>,
    /// The folders that group channels in the sidebar.
    pub folders: Vec<folder::Folder>,
    /// The status of each user who has one, by user id.
    pub statuses: HashMap<i64, status::Status>,
    /// The user groups that can be mentioned. They come with the register
    /// response.
    pub groups: Vec<group::Group>,
    /// The emoji for reactions and messages.
    pub emoji: emoji::State,
    /// What turns text such as `#391` in messages into links.
    linkifiers: Arc<linkifier::List>,
    /// The channels and topics that are muted.
    pub muting: muting::State,
    /// The notification settings.
    pub alerts: alerts::State,
    /// The unread messages.
    pub unread: unread::State,
    /// The messages that are marked as read one at a time, and not confirmed by
    /// the server yet.
    seen: seen::State,
    /// What the signed-in user is allowed to do with messages and topics.
    pub rights: Rights,
    /// Presence records keyed by user id.
    pub presence: HashMap<i64, presence::Status>,
    /// Whether the event queue is connected. While it is, the signed-in user is
    /// shown as online, although the app doesn't report that to the server.
    pub is_connected: bool,
    /// Cached avatar image states keyed by user id.
    pub avatar_cache: HashMap<i64, panes::avatar::State>,
    /// Cached topic counts per stream id. Loaded from disk at startup so
    /// the sidebar can pre-categorize streams into Channels (<=1 topic)
    /// vs Forums (2+ topics) before the prefetch completes. Updated as
    /// each `TopicsUpdated` instruction bubbles up from `Panes`.
    pub topic_counts: HashMap<i64, usize>,
    /// What was open before the restart.
    pub visited: Option<panes::chat::Spot>,
    /// Whether the server has sent the list of channels.
    knows_channels: bool,
    /// The layouts of channels, as they are saved on disk.
    layouts: Layouts,
    /// The id of the newest message that the app knows of. `None` before the
    /// first connection.
    pub newest: Option<i64>,
}

impl Org {
    /// Create the organization from what is saved for the account.
    pub fn new(id: Id, account: session::Account) -> Self {
        let client = Client::new(&account.server_url, &account.email, account.api_key.clone());

        let alerts = alerts::State::load(&account);
        let mut org = Self {
            id,
            info: canard_model::org::Org {
                url: account.server_url.clone(),
                name: String::new(),
                icon_url: None,
            },
            icon: logo::load(&account.server_url),
            icon_load: None,
            account,
            client,
            queue: None,
            panes: None,
            self_user: None,
            users: Vec::new(),
            others: Vec::new(),
            fields: Vec::new(),
            direct: direct::State::default(),
            streams: Vec::new(),
            realm_topics_policy: None,
            folders: Vec::new(),
            statuses: HashMap::new(),
            groups: Vec::new(),
            emoji: emoji::State::new(Vec::new()),
            linkifiers: Arc::default(),
            muting: muting::State::default(),
            alerts,
            unread: unread::State::default(),
            seen: seen::State::default(),
            rights: Rights::default(),
            presence: HashMap::new(),
            is_connected: false,
            avatar_cache: HashMap::new(),
            topic_counts: HashMap::new(),
            visited: None,
            knows_channels: false,
            layouts: Layouts::default(),
            newest: None,
        };
        let start = disk::load(disk::Folder::Unread, &org.account);
        let start = start.unwrap_or_else(|| unread::hidden::Start::due(panes::chat::time::now()));
        org.unread.hidden.restore(start);
        // Save this before the connection is made, because the app can be
        // closed before that.
        org.keep_unread();
        if let Some(cached) = cache::load(&org.account) {
            org.restore(cached);
        }
        if let Some(kept) = disk::load::<Layouts>(disk::Folder::Channels, &org.account) {
            if let Some(panes) = &mut org.panes {
                panes.sidebar.layouts.clone_from(&kept);
            }
            org.layouts = kept;
        }
        // Earlier versions saved the layouts in the cache.
        org.keep_layouts();
        org
    }

    /// Handle a message. `now` is the current Unix time.
    pub fn update(&mut self, message: Message, now: i64) -> Action<Instruction, Message> {
        match message {
            Message::IconLoaded(handle) => {
                self.set_icon(handle);
                Action::none()
            }
            Message::AvatarLoaded { user_id, handle } => {
                self.record_avatar(user_id, handle);
                Action::none()
            }
            Message::Emoji(message) => {
                self.update_emoji(message);
                Action::none()
            }
            Message::Unread(message) => {
                Action::task(self.update_unread(message).map(Message::Unread))
            }
            Message::Seen(message) => Action::task(self.update_seen(message).map(Message::Seen)),
            Message::Dated(times) => {
                self.take_times(times);
                Action::none()
            }
            Message::Muted(answer) => Action::task(self.finish_mute(answer).map(Message::Muted)),
            Message::Chosen(answer) => {
                Action::task(self.finish_choice(answer).map(Message::Chosen))
            }
            Message::Panes(message) => {
                let Some(panes) = &mut self.panes else {
                    return Action::none();
                };
                let action = panes.update(message, &self.client);
                let task = action.task.map(Message::Panes);
                let Some(instruction) = action.instruction else {
                    return Action::task(task);
                };
                let followed = match instruction {
                    panes::Instruction::AvatarRequest(user_id) => {
                        Action::task(self.handle_avatar_request(user_id))
                    }
                    panes::Instruction::Mute(place, value) => {
                        Action::task(self.choose(place, value).map(Message::Muted))
                    }
                    panes::Instruction::Notify(change) => {
                        Action::task(self.apply(change).map(Message::Chosen))
                    }
                    panes::Instruction::Read(place) => {
                        Action::task(self.read(&place, i64::MAX).map(Message::Unread))
                    }
                    panes::Instruction::EditLast(pane) => Action::task(self.edit_last(pane, now)),
                    panes::Instruction::Follow(link) => match self.destination(&link) {
                        Some(message) => self.update(Message::Panes(message), now),
                        None => {
                            panes::gallery::browse(&self.client, &link);
                            Action::none()
                        }
                    },
                    panes::Instruction::CollapseGroups => {
                        self.collapse_groups();
                        Action::none()
                    }
                    panes::Instruction::CopyAddress => {
                        let address = self.account.server_url.clone();
                        Action::task(runtime::clipboard::write(address).discard())
                    }
                    panes::Instruction::OpenInBrowser => {
                        if let Err(err) = open::that_detached(&self.account.server_url) {
                            tracing::warn!("Failed to open the server in the browser: {err}");
                        }
                        Action::none()
                    }
                    panes::Instruction::TopicsUpdated { stream_id, count } => {
                        tracing::debug!(
                            "Topics updated for stream {stream_id}: {count} topics; persisting cache"
                        );
                        self.topic_counts.insert(stream_id, count);
                        self.persist();
                        Action::none()
                    }
                    panes::Instruction::Persist => {
                        self.persist();
                        Action::none()
                    }
                    panes::Instruction::Switch => Action::instruction(Instruction::Switch),
                    panes::Instruction::Update(message) => {
                        Action::instruction(Instruction::Update(message))
                    }
                    panes::Instruction::Tray(message) => {
                        Action::instruction(Instruction::Tray(message))
                    }
                    panes::Instruction::Appearance(message) => {
                        Action::instruction(Instruction::Appearance(message))
                    }
                    panes::Instruction::ForgetSites => {
                        Action::instruction(Instruction::ForgetSites)
                    }
                    panes::Instruction::Notification(change) => {
                        Action::instruction(Instruction::Notification(change))
                    }
                    panes::Instruction::SignOut => Action::instruction(Instruction::SignOut),
                };
                followed.batch(task)
            }
        }
    }

    /// Use a new API key, after the user signed in again.
    pub fn renew(&mut self, account: session::Account) {
        self.client = Client::new(&account.server_url, &account.email, account.api_key.clone());
        self.account = account;
        self.is_connected = false;
    }

    /// Show the cached state until the server has responded. The names of
    /// topics are not cached, only their number.
    fn restore(&mut self, cached: cache::Org) {
        let mut panes = Panes::restored(&self.account.server_url, cached.app);
        restore_unsent(&mut panes, &self.account);
        self.panes = Some(panes);
        self.info = cached.info;
        if let Some(panes) = &mut self.panes {
            panes.chat.me = Some(cached.self_user.id);
        }
        self.self_user = Some(cached.self_user);
        self.users = cached.users;
        self.others = cached.others;
        self.fields = cached.fields;
        self.direct.restore(cached.conversations);
        self.streams = cached.streams;
        self.topic_counts = cached.topic_counts;
        self.realm_topics_policy = cached.realm_topics_policy;
        self.folders = cached.folders;
        self.emoji = emoji::State::new(cached.custom_emoji);
        self.set_linkifiers(cached.linkifiers);
        self.reread();
    }

    /// The name of the organization, or its address if the name is not known
    /// yet.
    pub fn name(&self) -> &str {
        if self.info.name.is_empty() {
            let url = &self.account.server_url;
            url.split_once("://").map_or(url.as_str(), |(_, rest)| rest)
        } else {
            &self.info.name
        }
    }

    /// The open channel or direct conversation.
    pub fn base(&self) -> Option<&Base> {
        self.panes.as_ref()?.sidebar.selected.as_ref()
    }

    /// The name of a user, if they are known.
    pub fn name_of(&self, id: i64) -> Option<&str> {
        self.person(id).map(|user| user.full_name.as_str())
    }

    /// The name of a topic with the upper and lower case of the topic list. The
    /// messages in the topic can have others.
    pub fn spelled<'a>(&'a self, stream_id: i64, name: &'a Name) -> &'a Name {
        match &self.panes {
            Some(panes) => panes.sidebar.listing(stream_id).spelled(name),
            None => name,
        }
    }

    /// The link to a message. `None` if its channel is not known.
    pub fn address_of(&self, message: &message::Message) -> Option<String> {
        let server = self.client.base_url();
        let Some(stream_id) = message.stream_id else {
            return Some(link::direct(server, &message.conversation()?, message.id));
        };
        let stream = self.streams.iter().find(|stream| stream.id == stream_id)?;
        let (channel, topic) = (&stream.name, message.topic.as_str());
        Some(link::message(server, stream_id, channel, topic, message.id))
    }

    /// Store names or images of emoji that were loaded.
    fn update_emoji(&mut self, message: emoji::Message) {
        self.emoji.update(message);
        self.reread();
    }

    /// Use the linkifiers that the server sent. After most reconnects they are
    /// still the same.
    fn set_linkifiers(&mut self, linkifiers: Vec<Linkifier>) {
        if self.linkifiers.source() != linkifiers {
            self.linkifiers = Arc::new(linkifier::List::new(linkifiers));
        }
    }

    /// Pass the emoji names and the linkifiers of the server to what shows
    /// messages with them.
    fn reread(&mut self) {
        if let Some(panes) = &mut self.panes {
            let emoji = &self.emoji.catalog.standard;
            panes.chat.reread(emoji, &self.linkifiers);
            panes.activity.reread(emoji, &self.linkifiers);
        }
    }

    /// Restore the last channel or the first one in the sidebar. A place the
    /// user already opened stays open, including Direct Messages, Recent or
    /// Feed above the channel.
    pub fn revisit(&mut self) -> Task<Message> {
        let Some(panes) = &mut self.panes else {
            return Task::none();
        };
        let find = |id: i64| self.streams.iter().find(|stream| stream.id == id);
        let wanted = self
            .visited
            .clone()
            .filter(|spot| {
                let stream = spot.place.stream_id().and_then(find);
                stream.is_some_and(|stream| !stream.is_archived)
            })
            .or_else(|| {
                let first = panes.sidebar.first(&self.streams, &self.folders);
                first.map(|id| panes::chat::Place::channel(id).into())
            });
        if let Some(open) = panes.channel_spot().map(|spot| spot.place) {
            let is_moot = if panes.is_restored() && !self.knows_channels {
                wanted.as_ref().is_some_and(|spot| spot.place == open)
            } else {
                open.stream_id().is_none_or(|id| find(id).is_some())
            };
            if is_moot {
                return Task::none();
            }
        }
        match wanted {
            Some(spot) => panes.restore(spot, &self.client).map(Message::Panes),
            None => {
                panes.close_channel();
                Task::none()
            }
        }
    }

    /// The channel to open at the next start. `None` while the cached state is
    /// shown and the server hasn't sent the list of channels, because the open
    /// channel may only be a fallback.
    pub fn spot(&self) -> Option<panes::chat::Spot> {
        let panes = self.panes.as_ref()?;
        panes
            .channel_spot()
            .filter(|_| self.knows_channels || !panes.is_restored())
    }

    /// Transition from "registered but not connected" to "panes built, icons fetching".
    ///
    /// Populates realm-scoped state from the register response, constructs
    /// the inner `Panes` for UI state, and returns a batched Task covering
    /// realm-icon download + avatar prefetch.
    pub fn connect(&mut self, initial: event_queue::Initial) -> Task<Message> {
        self.info.name = initial.realm_name;

        // Resolve self_user — fall back to a fabricated placeholder if the
        // register response didn't include the authenticated user in
        // realm_users (rare, but possible).
        let email = self.client.email().to_string();
        let self_user_id = initial.self_user_id;
        let known = self.self_user.take().filter(|user| user.id == self_user_id);
        self.self_user = Some(
            initial
                .realm_users
                .iter()
                .find(|u| u.id == self_user_id)
                .cloned()
                .or(known)
                .unwrap_or_else(|| user::User {
                    id: self_user_id,
                    email: email.clone(),
                    full_name: email,
                    avatar_url: None,
                    is_bot: false,
                    is_active: true,
                    ..user::User::default()
                }),
        );

        self.users = initial.realm_users;
        self.others = initial.others;
        self.fields = initial.fields;
        self.direct.rights = initial.direct;
        self.direct.reset(initial.recent);
        let dated = self.date_conversations();
        self.streams = initial.subscriptions;
        self.streams.sort_by_key(|s| s.name.to_lowercase());
        self.realm_topics_policy = initial.realm_topics_policy;
        self.folders = initial.folders;
        self.groups = initial.groups;
        self.statuses = initial.statuses;
        let left = self.leave_foreign();
        self.muting.reset(initial.topics);
        self.reset_alerts(initial.settings);
        let newest = initial.unread.iter().map(|message| message.id).max();
        self.newest = self.newest.max(Some(newest.unwrap_or_default()));
        let sorted = self
            .sort_unread(initial.unread, initial.is_unread_cut)
            .map(Message::Unread);
        let seen = self.mark_seen_again().map(Message::Seen);
        let sent = Task::batch([self.send_read_now().map(Message::Unread), seen]);
        self.rights = initial.rights;
        let emoji = self
            .emoji
            .connect(initial.emoji_names_url, initial.custom_emoji, &self.client)
            .map(Message::Emoji);
        self.presence = initial
            .presences
            .into_iter()
            .map(|info| (info.user_id, info.status))
            .collect();

        let icon_url = initial
            .realm_icon_url
            .and_then(|url| self.client.resolve(&url).zip(Some(url)));
        let icon_task = if let Some((address, url)) = icon_url {
            self.info.icon_url = Some(url);
            let server = self.account.server_url.clone();
            let refresh = Task::perform(logo::refresh(server, address.into()), |result| {
                let picture = result.inspect_err(|error| {
                    tracing::warn!("The picture of an organization stays as it is: {error}");
                });
                Message::IconLoaded(picture.ok().flatten())
            });
            let (refresh, load) = refresh.abortable();
            self.icon_load = Some(load.abort_on_drop());
            refresh
        } else {
            Task::none()
        };

        // Avatars that failed to load may work with the new connection.
        for state in self.avatar_cache.values_mut() {
            if matches!(state, panes::avatar::State::Failed) {
                *state = panes::avatar::State::Wanted;
            }
        }
        let wanted = self.request_wanted_avatars();

        // Proactively load avatars for active users.
        let active: Vec<i64> = self
            .users
            .iter()
            .filter(|user| user.is_active && !user.is_bot && user.avatar_url.is_some())
            .take(100)
            .map(|user| user.id)
            .collect();
        let avatars: Vec<_> = active
            .into_iter()
            .map(|id| self.handle_avatar_request(id))
            .collect();

        // Ensure the Panes exist even if we had no cache. If cached Panes are
        // already here, keep them — their UI state (scroll, input draft) carries
        // through a reconnect.
        let channels = self.streams.iter().map(|stream| stream.id).collect();
        let panes = self.panes.get_or_insert_with(|| {
            let mut panes = Panes::new(&self.account.server_url);
            panes.sidebar.layouts.clone_from(&self.layouts);
            restore_unsent(&mut panes, &self.account);
            panes
        });
        panes.chat.me = Some(self_user_id);
        panes.chat.reading.refresh();
        panes.typing.reset(initial.typing);
        let resumed = panes.resume(&self.client, channels).map(Message::Panes);
        let revisited = self.revisit();
        self.knows_channels = true;
        self.set_linkifiers(initial.linkifiers);
        self.reread();

        // Prefetch topic lists for every subscribed stream so the sidebar
        // can categorize Channels (<=1 topic) vs Forums (2+ topics)
        // without waiting for a user click. Skip streams whose count is
        // already cached — they don't need a fresh fetch just to paint.
        let stream_ids: Vec<i64> = self
            .streams
            .iter()
            .map(|s| s.id)
            .filter(|id| !self.topic_counts.contains_key(id))
            .collect();
        if !stream_ids.is_empty() {
            tracing::info!(
                "Prefetching topic lists for {} subscribed streams",
                stream_ids.len()
            );
        }
        let panes = self
            .panes
            .get_or_insert_with(|| Panes::new(&self.account.server_url));
        let prefetched = panes
            .prefetch(self_user_id, stream_ids, &self.client)
            .map(Message::Panes);

        // Persist the refreshed realm snapshot so the next launch can
        // paint the sidebar instantly. Topic counts aren't known yet; the
        // cache will be re-saved as each prefetch task lands (see
        // `TopicsUpdated` in `update`).
        self.persist();

        Task::batch(
            [
                left, resumed, revisited, icon_task, wanted, prefetched, emoji, sent, dated, sorted,
            ]
            .into_iter()
            .chain(avatars),
        )
    }

    /// Whether a message is being sent.
    pub fn is_sending(&self) -> bool {
        self.panes.as_ref().is_some_and(Panes::is_sending)
    }

    /// Save drafts and unsent messages for the next start.
    pub fn keep_unsent(&self) -> std::io::Result<()> {
        match self.panes.as_ref().map(Panes::unsent) {
            Some(unsent) if !unsent.is_empty() => {
                disk::persist(disk::Folder::Unsent, &self.account, &unsent)
            }
            _ => Ok(()),
        }
    }

    /// Delete the saved drafts, because the app keeps running. If they were not
    /// restored yet, they stay saved.
    pub fn drop_unsent(&self) {
        if self.panes.is_some() {
            disk::remove(disk::Folder::Unsent, &self.account);
        }
    }

    /// Open the settings, whatever else is open.
    pub fn open_settings(&mut self) {
        if let Some(panes) = &mut self.panes {
            panes.settings.open();
        }
    }

    /// Open the page about the app in the settings.
    pub fn open_about(&mut self) {
        if let Some(panes) = &mut self.panes {
            panes.settings.open_at(panes::settings::Section::About);
        }
    }

    /// Hide muted channels in the sidebar, or show them.
    pub fn hide_muted(&mut self, hides_muted: bool) {
        if let Some(panes) = &mut self.panes {
            panes.sidebar.hides_muted = hides_muted;
        }
        self.persist();
    }

    /// Collapse all channel groups that have a title, as only those can be
    /// expanded again.
    pub fn collapse_groups(&mut self) {
        let groups = panes::sidebar::group::groups(&self.streams, &self.folders, |_| true);
        let keys = groups.iter().filter(|group| group.title.is_some());
        let keys = keys.map(|group| group.key);
        if let Some(panes) = &mut self.panes {
            panes.sidebar.collapsed.extend(keys);
        }
        self.persist();
    }

    /// Save the layouts of channels, if they changed.
    fn keep_layouts(&mut self) {
        let shown = self.panes.as_ref().map(|panes| &panes.sidebar.layouts);
        if let Some(layouts) = shown.filter(|it| **it != self.layouts) {
            disk::save(disk::Folder::Channels, &self.account, layouts);
            self.layouts.clone_from(layouts);
        }
    }

    /// Write the current realm snapshot (identity, self_user, users,
    /// streams, topic counts) to disk. No-op if self_user isn't set yet.
    pub fn persist(&mut self) {
        self.keep_layouts();
        let Some(ref self_user) = self.self_user else {
            return;
        };
        cache::save(
            &self.account,
            &cache::Org {
                info: self.info.clone(),
                self_user: self_user.clone(),
                users: self.users.clone(),
                others: self.others.clone(),
                conversations: self.direct.recent(),
                fields: self.fields.clone(),
                streams: self.streams.clone(),
                topic_counts: self.topic_counts.clone(),
                realm_topics_policy: self.realm_topics_policy,
                folders: self.folders.clone(),
                custom_emoji: self.emoji.custom().to_vec(),
                linkifiers: self.linkifiers.source().to_vec(),
                app: self.panes.as_ref().map(Panes::saved).unwrap_or_default(),
            },
        );
    }

    /// Handle one Signal from this org's event queue.
    pub fn handle_signal(&mut self, signal: event_queue::Signal) -> Task<Message> {
        match signal {
            event_queue::Signal::Connected(initial) => {
                tracing::info!(
                    "Org {:?} connected: {} streams, {} users",
                    self.id,
                    initial.subscriptions.len(),
                    initial.realm_users.len()
                );
                self.is_connected = true;
                self.connect(initial)
            }
            event_queue::Signal::Disconnected => {
                tracing::warn!("Org {:?} event queue disconnected, reconnecting", self.id);
                self.is_connected = false;
                Task::none()
            }
            event_queue::Signal::Dispatch(event) => self.handle_event(event),
        }
    }

    fn change_people(&mut self, change: event_queue::user::Change) {
        use event_queue::user::Change;
        match change {
            Change::Added(added) => {
                self.users.retain(|user| user.id != added.id);
                self.users.push(added);
            }
            Change::Role { user_id, role } => {
                let people = self.users.iter_mut().chain(&mut self.self_user);
                for user in people.filter(|user| user.id == user_id) {
                    user.role = role;
                }
            }
            Change::Active { user_id, is_active } => {
                let people = self.users.iter_mut().chain(&mut self.others);
                for user in people.filter(|user| user.id == user_id) {
                    user.is_active = is_active;
                }
                // Deactivated users are listed separately from the members.
                let is_moved = |user: &mut user::User| user.id == user_id;
                let (from, to) = if is_active {
                    (&mut self.others, &mut self.users)
                } else {
                    (&mut self.users, &mut self.others)
                };
                to.extend(from.extract_if(.., is_moved));
            }
        }
    }

    fn change_folders(&mut self, change: event_queue::folder::Change) {
        use event_queue::folder::Change;
        match change {
            Change::Added(added) => {
                self.folders.retain(|folder| folder.id != added.id);
                self.folders.push(added);
            }
            Change::Updated {
                id,
                name,
                is_archived,
            } => {
                if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) {
                    folder.name = name.unwrap_or_else(|| folder.name.clone());
                    folder.is_archived = is_archived.unwrap_or(folder.is_archived);
                }
            }
            Change::Reordered(order) => {
                for (position, id) in (0..).zip(order) {
                    if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) {
                        folder.order = position;
                    }
                }
            }
        }
    }

    /// Handle a real-time event. Realm-scoped mutations (presence, streams)
    /// land here; everything else is forwarded to the inner `Panes`.
    pub fn handle_event(&mut self, event: event_queue::Event) -> Task<Message> {
        if let Some(panes) = &mut self.panes {
            panes.activity.follow(&event);
        }
        match event {
            event_queue::Event::Presence(info) => {
                self.presence.insert(info.user_id, info.status);
            }
            event_queue::Event::Status { user_id, change } => {
                self.statuses.entry(user_id).or_default().update(change);
                self.statuses.retain(|_, status| !status.is_empty());
            }
            event_queue::Event::Topic(preference) => {
                let place = panes::chat::Place::topic(preference.stream_id, &preference.topic);
                self.receive_mute(&place, preference.visibility);
            }
            event_queue::Event::Channel {
                stream_id,
                change: event_queue::channel::Change::Muted(is_muted),
            } => {
                let value = Visibility::muting(is_muted, false);
                self.receive_mute(&panes::chat::Place::channel(stream_id), value);
            }
            event_queue::Event::Channel {
                stream_id,
                change: event_queue::channel::Change::Name(name),
            } => {
                if let Some(panes) = &mut self.panes {
                    panes.context.rename_channel(stream_id, &name);
                }
                for stream in self.streams.iter_mut().filter(|it| it.id == stream_id) {
                    stream.name.clone_from(&name);
                }
                self.streams.sort_by_key(|s| s.name.to_lowercase());
                self.persist();
            }
            event_queue::Event::Channel {
                stream_id,
                change: event_queue::channel::Change::AllMessages(value),
            } => self.receive_level(stream_id, value),
            event_queue::Event::Setting { name, value } => self.receive_setting(name, value),
            event_queue::Event::Channel { stream_id, change } => {
                if let Some(stream) = self.streams.iter_mut().find(|s| s.id == stream_id) {
                    match change {
                        event_queue::channel::Change::Folder(id) => stream.folder_id = id,
                        event_queue::channel::Change::Archived(is) => stream.is_archived = is,
                        event_queue::channel::Change::Pinned(is) => stream.is_pinned = is,
                        event_queue::channel::Change::Closed(is) => stream.is_closed = is,
                        event_queue::channel::Change::Color(color) => stream.color = Some(color),
                        event_queue::channel::Change::MentionsOfAll(value) => {
                            stream.notifies_mentions_of_all = value;
                        }
                        // The arms above handle these.
                        event_queue::channel::Change::Name(_)
                        | event_queue::channel::Change::Muted(_)
                        | event_queue::channel::Change::AllMessages(_) => {}
                    }
                }
            }
            event_queue::Event::Unread(change) => {
                self.seen.receive(&change);
                self.unread.apply(change.clone());
                self.keep_unread();
                if let Some(panes) = &mut self.panes {
                    panes.chat.reading.retain(&change, &self.unread);
                }
            }
            event_queue::Event::Rights(rights) => self.rights = rights,
            event_queue::Event::Direct(rights) => self.direct.rights = rights,
            event_queue::Event::Typing(notice) => {
                let me = self.me();
                if let Some(panes) = &mut self.panes {
                    let changed = panes.typing.handle(notice, me);
                    return changed.map(panes::Message::Typing).map(Message::Panes);
                }
            }
            event_queue::Event::TypingPolicy(policy) => {
                if let Some(panes) = &mut self.panes {
                    panes.typing.policy = policy;
                }
            }
            event_queue::Event::Folder(change) => self.change_folders(change),
            event_queue::Event::CustomEmoji(custom) => {
                let changed = self.emoji.change(custom, &self.client);
                self.persist();
                return changed.map(Message::Emoji);
            }
            event_queue::Event::Linkifiers(linkifiers) => {
                self.set_linkifiers(linkifiers);
                self.reread();
                self.persist();
            }
            event_queue::Event::User(change) => {
                self.change_people(change);
                self.persist();
                return self.request_wanted_avatars();
            }
            event_queue::Event::Subscription { op, subscriptions } => match op {
                event_queue::subscription::Op::Add => {
                    for sub in subscriptions {
                        if !self.streams.iter().any(|s| s.id == sub.id) {
                            self.streams.push(sub);
                        }
                    }
                    self.streams.sort_by_key(|s| s.name.to_lowercase());
                }
                event_queue::subscription::Op::Remove => {
                    let ids: Vec<i64> = subscriptions.iter().map(|s| s.id).collect();
                    self.streams.retain(|s| !ids.contains(&s.id));
                    for id in ids {
                        self.unread.leave(id);
                    }
                    self.persist();
                    return self.revisit();
                }
                // Other changes to a channel come as separate events.
                event_queue::subscription::Op::Update => {}
            },
            other => {
                self.follow_messages(&other);
                if let (Some(panes), event_queue::Event::Message(message)) =
                    (&mut self.panes, &other)
                {
                    let own = self.self_user.as_ref().map(|user| user.id);
                    let author = if own == Some(message.sender_id) {
                        Author::Oneself
                    } else {
                        Author::Other
                    };
                    let is_changed = panes.sidebar.record(message, author);
                    if is_changed && author == Author::Oneself {
                        self.persist();
                    }
                }
                if let Some(panes) = &mut self.panes {
                    let changes_topics = Relocation::from_event(&other).is_some();
                    let channels: Vec<i64> = self.streams.iter().map(|it| it.id).collect();
                    let task = panes.handle_event(other, &self.client, &channels);
                    let task = task.map(Message::Panes);
                    if changes_topics {
                        self.persist();
                    }
                    return task;
                }
            }
        }
        Task::none()
    }

    /// Update the unread messages when messages are sent, moved or deleted.
    fn follow_messages(&mut self, event: &event_queue::Event) {
        match event {
            event_queue::Event::Message(message) => {
                self.newest = self.newest.max(Some(message.id));
                let place = message
                    .stream_id
                    .map(|id| panes::chat::Place::topic(id, &message.topic));
                let is_muted =
                    place.is_some_and(|place| self.alerts.local.is_muted || self.is_muted(&place));
                self.unread.receive(message, self.me(), is_muted);
                if let Some(people) = message.conversation()
                    && self.direct.receive(people, message.id, message.timestamp)
                {
                    self.persist();
                }
            }
            event_queue::Event::DeleteMessage { message_ids } => self.unread.forget(message_ids),
            event => {
                if let Some(relocation) = Relocation::from_event(event) {
                    self.unread.relocate(&relocation);
                }
            }
        }
    }

    /// Whether this conversation is open, and not covered by the settings.
    pub fn is_open(&self, place: &event_queue::unread::Place) -> bool {
        let Some(panes) = &self.panes else {
            return false;
        };
        let sides = [panes::chat::Pane::Main, panes::chat::Pane::Beside];
        let place = panes::chat::Place::from(place.clone());
        !panes.settings.is_open()
            && sides
                .into_iter()
                .filter_map(|pane| panes.conversation_in(pane))
                .any(|open| open.holds(&place))
    }

    /// Choose what the open channel shows: its own chat, all messages or its
    /// posts. That can change when its topics change.
    pub fn arrange_channel(&mut self) -> Task<Message> {
        let Some(panes) = &self.panes else {
            return Task::none();
        };
        let open = panes.sidebar.channel();
        let open = open.and_then(|id| self.streams.iter().find(|stream| stream.id == id));
        let shape = open.map(|stream| panes::sidebar::Shape::of(&panes.sidebar, self, stream));
        let front = shape.map_or(panes::Front::Unknown, panes::Front::from);
        let Some(panes) = &mut self.panes else {
            return Task::none();
        };
        let changed = panes.set_front(&front, &self.client);
        changed.map(Message::Panes)
    }

    /// Mark the messages that the user sees as read. `watching` says whether
    /// this organization is shown in the focused window.
    pub fn read_visible(&mut self, watching: bool) -> Task<Message> {
        let Some(panes) = &self.panes else {
            return Task::none();
        };
        let watching = watching && !panes.settings.is_open();
        let open = [panes::chat::Pane::Main, panes::chat::Pane::Beside]
            .map(|pane| (pane, panes.conversation_in(pane)));
        let Some(panes) = &mut self.panes else {
            return Task::none();
        };
        let mut read = Vec::new();
        let mut seen = Vec::new();
        for (pane, place) in open {
            let shown = place
                .as_ref()
                .map(|it| panes.chat.extent(it))
                .unwrap_or_default();
            let last =
                panes
                    .chat
                    .reading
                    .follow(pane, place.clone(), shown, watching, &self.unread);
            if matches!(place, Some(panes::chat::Place::Channel(_))) {
                // Here messages of several topics are mixed, so each message is
                // marked on its own when it was visible.
                seen.extend(panes.chat.reading.seen(pane, shown.last, watching));
            } else {
                read.extend(place.zip(last));
            }
        }
        let mut sent = vec![self.mark_seen(&seen).map(Message::Seen)];
        for (place, last) in read {
            sent.push(self.read(&place, last).map(Message::Unread));
        }
        Task::batch(sent)
    }

    /// The message that opens what a `link` leads to. `None` if that is not in
    /// this organization, or the user can't see it.
    pub fn destination(&self, link: &str) -> Option<panes::Message> {
        let has = |id: i64| self.streams.iter().any(|stream| stream.id == id);
        let go = |place, message| match message {
            Some(id) => panes::Message::GoTo { place, id },
            None => panes::Message::Visit(place),
        };
        match Target::parse(self.client.base_url(), link)? {
            Target::Channel(id) => has(id).then(|| go(Place::channel(id), None)),
            Target::Topic {
                stream_id,
                name,
                message,
            } => {
                // The topic may have been renamed since the link was made.
                let known = message.zip(self.panes.as_ref());
                let known = known.and_then(|(id, panes)| Topic::of(panes.chat.message(id)?));
                let topic = known.unwrap_or_else(|| Topic::new(stream_id, name));
                has(topic.stream_id)
                    .then(|| go(Place::topic(topic.stream_id, &topic.name), message))
            }
            Target::Direct { people, message } => {
                let people = People::new(people.into_iter().chain([self.me()]));
                let is_known = people.ids().iter().all(|id| self.person(*id).is_some());
                is_known.then(|| go(Place::Direct(people), message))
            }
            Target::Person(id) => {
                self.person(id)?;
                let edges = Edges::WORD;
                let open = panes::profile::Message::Open { id, edges };
                Some(panes::Message::Profile(open))
            }
        }
    }

    /// Edit the last message that the signed-in user sent in the open
    /// conversation. Does nothing if there is none, or if it is too old to be
    /// edited at the time `now`.
    fn edit_last(&mut self, pane: panes::chat::Pane, now: i64) -> Task<Message> {
        let me = self.me();
        let Some(panes) = &mut self.panes else {
            return Task::none();
        };
        let Some(base) = panes.sidebar.selected.clone() else {
            return Task::none();
        };
        let is_archived = |id| self.streams.iter().any(|it| it.id == id && it.is_archived);
        if base.channel().is_some_and(is_archived) {
            return Task::none();
        }
        let place = panes.chat.place_in(pane, &base);
        let own = panes.chat.messages(&base).iter().rev();
        let last = own
            .filter(|message| place.shows(message))
            .find(|message| message.sender_id == me);
        let Some((id, sent)) = last.map(|it| (it.id, it.timestamp)) else {
            return Task::none();
        };
        if !self.rights.edit.covers(now.saturating_sub(sent)) {
            return Task::none();
        }
        let edited = panes.chat.edit(id, pane, &base);
        edited.map(panes::route(pane)).map(Message::Panes)
    }

    /// Tell the server whether the signed-in user is typing.
    pub fn follow_typing(&mut self) -> Task<Message> {
        let to = match &self.panes {
            Some(panes) if panes.typing.is_due() => panes.recipient(self),
            _ => return Task::none(),
        };
        let Some(panes) = &mut self.panes else {
            return Task::none();
        };
        let sent = panes.typing.follow(to, &self.client);
        sent.map(panes::Message::Typing).map(Message::Panes)
    }

    /// Handle a `chat::Instruction::RequestAvatar` bubbled up from the chat
    /// child: look up the user's URL, insert a cache entry, spawn a fetch.
    pub fn handle_avatar_request(&mut self, user_id: i64) -> Task<Message> {
        // Do nothing if already cached.
        if !matches!(
            self.avatar_cache.get(&user_id),
            None | Some(panes::avatar::State::Wanted)
        ) {
            return Task::none();
        }
        let Some(user) = self.person(user_id) else {
            self.avatar_cache
                .insert(user_id, panes::avatar::State::Wanted);
            return Task::none();
        };
        let url = user.avatar_url.as_deref();
        let Some(url) = url.and_then(|url| self.client.resolve(url)) else {
            self.avatar_cache
                .insert(user_id, panes::avatar::State::Failed);
            return Task::none();
        };
        self.avatar_cache
            .insert(user_id, panes::avatar::State::Loading);
        Task::perform(
            avatar::load(self.client.clone(), url.into()),
            move |handle| Message::AvatarLoaded { user_id, handle },
        )
    }

    /// Load the avatars that were requested before their users were known.
    fn request_wanted_avatars(&mut self) -> Task<Message> {
        let wanted: Vec<i64> = self
            .avatar_cache
            .iter()
            .filter(|(_, state)| matches!(state, panes::avatar::State::Wanted))
            .map(|(user_id, _)| *user_id)
            .collect();
        let requests = wanted.into_iter().map(|id| self.handle_avatar_request(id));
        Task::batch(requests.collect::<Vec<_>>())
    }

    /// Record the result of an avatar fetch in the cache.
    fn record_avatar(&mut self, user_id: i64, handle: Option<image::Handle>) {
        let state = match handle {
            Some(h) => panes::avatar::State::Loaded(h),
            None => panes::avatar::State::Failed,
        };
        self.avatar_cache.insert(user_id, state);
    }

    /// Replace the icon, if there is a new one.
    fn set_icon(&mut self, handle: Option<image::Handle>) {
        if handle.is_some() {
            self.icon = handle;
        }
    }
}

/// The tiles of the organizations in the rail. `active` is the position of the
/// selected one.
pub fn tiles<'a, Message: Clone + 'static>(
    orgs: &'a [Org],
    active: Option<usize>,
    on_select: impl Fn(usize) -> Message,
    on_menu: impl Fn(usize) -> Message,
) -> impl Iterator<Item = Element<'a, Message>> {
    orgs.iter().enumerate().map(move |(index, org)| {
        let total = org.total();
        let tile = organization::tile(org.name())
            .picture(org.icon.as_ref())
            .active(Some(index) == active)
            .unread(total.is_unread)
            .mentions(total.mentions)
            .on_press(on_select(index));
        context::target(tile, on_menu(index)).into()
    })
}

/// Restore drafts and unsent messages from before the restart, and delete their
/// file. From then on, they are only kept in memory, like other drafts.
fn restore_unsent(panes: &mut Panes, account: &session::Account) {
    if let Some(unsent) = disk::load(disk::Folder::Unsent, account) {
        panes.take_up(unsent);
        disk::remove(disk::Folder::Unsent, account);
    }
}

/// The id of an organization in the app. It stays the same when others are
/// added or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(pub u64);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use event_queue::user::Change;

    #[test]
    fn a_new_role_shows_at_once_and_after_a_restart() {
        let mut org = fixture::org();
        let role = user::Role::Administrator;
        let _ = org.handle_event(event_queue::Event::User(Change::Role { user_id: 1, role }));
        assert_eq!(org.self_user.as_ref().unwrap().role, role);
        assert_eq!(org.users[0].role, role);
        assert_eq!(org.users[1].role, user::Role::Member);
        let restarted = Org::new(Id(0), fixture::account());
        assert_eq!(restarted.users[0].role, role);
    }

    #[test]
    fn an_avatar_is_asked_for_again_once_its_person_is_known() {
        let mut org = fixture::org();
        let ada = org.users[0].clone();
        let newcomer = |id| user::User {
            id,
            avatar_url: Some("http://127.0.0.1:1/avatar.png".into()),
            ..ada.clone()
        };
        let is_loading = |org: &Org, id| {
            matches!(
                org.avatar_cache.get(&id),
                Some(panes::avatar::State::Loading)
            )
        };
        for id in [90, 91] {
            let _ = org.handle_avatar_request(id);
            assert!(!is_loading(&org, id));
        }
        // One user joins, and the other one is known after a reconnect.
        let joined = event_queue::user::Change::Added(newcomer(90));
        let _ = org.handle_event(event_queue::Event::User(joined));
        assert!(is_loading(&org, 90) && !is_loading(&org, 91));
        let _ = org.connect(event_queue::Initial {
            realm_users: vec![ada.clone(), newcomer(91)],
            self_user_id: ada.id,
            ..event_queue::Initial::default()
        });
        assert!(is_loading(&org, 91));
    }

    #[test]
    fn an_avatar_that_failed_is_asked_for_again_when_the_connection_is_back() {
        let mut org = fixture::org();
        let ada = user::User {
            avatar_url: Some("http://127.0.0.1:1/avatar.png".into()),
            is_active: false,
            ..org.users[0].clone()
        };
        org.users = vec![ada.clone()];
        org.record_avatar(ada.id, None);
        let state = |org: &Org| format!("{:?}", org.avatar_cache.get(&ada.id));
        let _ = org.handle_avatar_request(ada.id);
        assert_eq!(state(&org), "Some(Failed)", "not over and over");
        let _ = org.connect(event_queue::Initial {
            realm_users: vec![ada.clone()],
            self_user_id: ada.id,
            ..event_queue::Initial::default()
        });
        assert_eq!(state(&org), "Some(Loading)");
    }

    #[test]
    fn a_reconnect_with_the_same_linkifiers_keeps_the_compiled_ones() {
        let mut org = fixture::org();
        let ada = org.users[0].clone();
        let mut connect = |id: &str| {
            let _ = org.connect(event_queue::Initial {
                realm_users: vec![ada.clone()],
                self_user_id: ada.id,
                linkifiers: vec![Linkifier {
                    pattern: id.into(),
                    template: "https://a.example".into(),
                }],
                ..event_queue::Initial::default()
            });
            Arc::clone(&org.linkifiers)
        };
        let first = connect("#1");
        assert!(Arc::ptr_eq(&first, &connect("#1")));
        assert!(!Arc::ptr_eq(&first, &connect("#2")));
    }

    #[test]
    fn someone_who_joins_brings_their_role() {
        let mut org = fixture::org();
        let count = org.users.len();
        let added = user::User {
            id: 77,
            full_name: "Pia Lund".into(),
            role: user::Role::Guest,
            ..org.users[0].clone()
        };
        for _ in 0..2 {
            let change = Change::Added(added.clone());
            let _ = org.handle_event(event_queue::Event::User(change));
        }
        assert_eq!(org.users.len(), count + 1);
        assert_eq!(org.users[count].role, user::Role::Guest);
    }
}
