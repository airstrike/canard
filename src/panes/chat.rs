//! The open conversation, in a channel or a direct conversation: its messages
//! and the composer.

mod absence;
pub mod composer;
pub mod content;
mod direct;
pub mod emoji;
pub mod favorites;
mod feed;
mod history;
pub mod open;
mod outbox;
mod passage;
mod place;
mod post;
pub mod reactions;
pub(crate) mod reading;
pub(crate) mod time;

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::slice;
use std::sync::Arc;
use std::time::Duration;

use canard_client::api::message::Page;
use canard_client::error::Error;
use canard_client::{Client, api, event_queue};
use canard_model::emoji::Emoji;
use canard_model::message;
use canard_model::people::People;
use canard_model::reaction::Reaction;
use canard_model::topic::Name;
use ui::component::anchor::Edges;
use ui::component::conversation::{self, Item, Viewport};
use ui::component::{self, context, notice};
use ui::content::{markdown, text_editor};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use self::composer::{Draft, Reply};
use self::feed::Targets;
use self::history::{History, Load};
use self::outbox::{Outbox, Outgoing};
use self::passage::Passage;
use self::post::Post;
use crate::org;
use crate::org::emoji::catalog::Standard;
use crate::org::linkifier;
use crate::panes::context::Target;
use crate::panes::delivery::{self, Failure, To};
use crate::panes::gallery;
use crate::panes::relocation::{self, Relocation, Topic};
use crate::panes::sidebar;
use crate::panes::thread::{self, Thread};
use crate::panes::typing;

pub use favorites::Favorites;
pub use open::Open;
pub use passage::Part;
pub use place::{Base, Pane, Place, Spot};
pub use post::Settings;
pub(super) use post::quote;

/// The messages of an open conversation.
#[derive(Debug, Clone)]
pub enum Message {
    /// The newest messages of a place were loaded, or that failed.
    HistoryLoaded {
        place: Place,
        page: Result<Page, Error>,
    },
    /// The messages before the message `from` in a place were loaded, or that
    /// failed.
    OlderLoaded {
        place: Place,
        from: i64,
        page: Result<Page, Error>,
    },
    /// Messages around the message to jump to were loaded, or that failed.
    PassageLoaded {
        id: u64,
        part: Part,
        page: Result<Page, Error>,
    },
    /// The first or the last message of the passage became visible, so more are
    /// loaded.
    Near(Part),
    /// Remove the highlight from the message that was jumped to.
    Unmark(u64),
    /// Try again to jump to the message that could not be loaded.
    Seek,
    /// Hide the notice that this passage could not be loaded.
    Dismiss(u64),
    /// Load the open conversation again after that failed.
    Reload,
    Composer(composer::Message),
    Reactions(reactions::Message),
    /// A message was sent, or that failed.
    Sent {
        id: u64,
        result: Result<i64, Box<Failure>>,
    },
    /// Send a failed message again.
    Retry(u64),
    /// Put a failed message back into the composer.
    Edit(u64),
    /// The server answered whether a message arrived. If it did not, it goes
    /// back into the composer of this place.
    Verified {
        id: u64,
        place: Place,
        found: Result<Option<i64>, Error>,
    },
    /// Discard a failed message.
    Discard(u64),
    /// Open a thread beside the channel.
    SelectTopic(Name),
    /// Choose the topic that new messages go to, in an unrolled channel.
    WriteTo(Name),
    /// Show all threads of the channel.
    ShowThreads,
    /// The server said which topics some messages are in that were known before
    /// the connection was lost. The signed-in user is subscribed to these
    /// `channels`.
    Located {
        /// The [`absence::Search::number`] that this answer belongs to.
        number: u64,
        channels: Vec<i64>,
        answer: Result<absence::Answer, Error>,
    },
    /// The message list was scrolled, or its content changed.
    Scrolled {
        viewport: Viewport,
        /// The newest message in the list.
        last: Option<i64>,
    },
    /// The list was scrolled far up from the latest message, or back near it.
    Detached(bool),
    /// Jump to the first new message.
    JumpToNew,
    /// Mark the open conversation as read.
    MarkAsRead,
    /// Scroll to the latest message.
    ScrollToEnd,
    /// Start a reply to a message.
    StartReply(Reply),
    Pictures(gallery::Message),
    /// A link in a markdown message was clicked.
    LinkClicked(markdown::Uri),
    /// The avatar or name of a user was clicked. The profile opens next to it,
    /// at this distance from the pointer.
    Profile {
        id: i64,
        edges: Edges,
    },
    /// Request loading an avatar (triggered by sensor visibility).
    RequestAvatar(i64),
    /// Open a context menu.
    Context(Target),
    /// Remove the link previews from a message. Asks first, unless `is_sure`.
    Strip {
        id: i64,
        is_sure: bool,
    },
}

impl From<post::Message> for Message {
    fn from(message: post::Message) -> Self {
        match message {
            post::Message::Link(url) => Self::LinkClicked(url),
            post::Message::Reply(reply) => Self::StartReply(reply),
            post::Message::Seen(user_id) => Self::RequestAvatar(user_id),
            post::Message::Reactions(message) => Self::Reactions(message),
            post::Message::Pictures(message) => Self::Pictures(message),
            post::Message::Context(target) => Self::Context(target),
            post::Message::Profile { id, edges } => Self::Profile { id, edges },
            post::Message::Strip { id, is_sure } => Self::Strip { id, is_sure },
            post::Message::Retry(id) => Self::Retry(id),
            post::Message::Edit(id) => Self::Edit(id),
            post::Message::Discard(id) => Self::Discard(id),
        }
    }
}

/// Instructions that Chat cannot handle alone and bubbles to parent.
///
/// Chat owns its own I/O; this only carries signals that require state
/// owned higher up (the avatar cache + user list live on `Org`, not on
/// `chat::State`).
pub enum Instruction {
    /// Request avatar fetch for a user. The org owns the cache + user list.
    RequestAvatar(i64),
    /// Messages of this conversation were loaded. Other panes can use them too.
    Loaded(Base),
    /// These topics moved while the connection was lost. The app applies the
    /// moves and then calls [`State::catch_up`].
    Located {
        relocations: Vec<Relocation>,
        channels: Vec<i64>,
    },
    /// Something changed that the cache saves.
    Persist,
    /// A message of a picture. Other panes show the same pictures.
    Pictures(gallery::Message),
    /// This picture was uploaded from here, so it need not be downloaded.
    Uploaded(composer::Uploaded),
    /// Open a context menu.
    Context(Target),
    /// Remove the link previews from a message. Asks first, unless `is_sure`.
    Strip { id: i64, is_sure: bool },
    /// Show all threads of the channel.
    ShowThreads,
    /// Open the profile of a user next to the avatar or name that was clicked.
    Profile { id: i64, edges: Edges },
    /// Show everyone who reacted to a message, with this emoji selected.
    Reactions { message_id: i64, emoji: Emoji },
    /// Open a link.
    Follow(markdown::Uri),
    /// Mark this place as read.
    Read(Place),
    /// Edit the signed-in user's last message in a pane. The org knows whether
    /// that is allowed.
    EditLast(Pane),
}

/// The conversations of an organization, and what the chat panes show of them.
pub struct State {
    /// The id of the signed-in user, once it is known.
    pub me: Option<i64>,
    history: History,
    pub composer: composer::State,
    pub reactions: reactions::State,
    outbox: Outbox,
    /// The topic that is the open channel's own chat. `None` if the channel has
    /// none, or it is not known yet.
    home: Option<Name>,
    /// Set while the open channel is unrolled: it shows the messages of all
    /// topics.
    feed: Option<feed::State>,
    /// The topic that new messages go to, for each unrolled channel.
    targets: Targets,
    /// The open thread or post. `None` if only the channel is open.
    pub selected_topic: Option<Name>,
    /// Whether that thread is open beside the channel, and not in the main
    /// pane.
    is_beside: bool,
    /// The unread messages and the scroll position of the open conversations.
    pub reading: reading::State,
    /// The highlighted message that was jumped to, as the number of the
    /// highlight and the message id.
    marked: Option<(u64, i64)>,
    /// The number of the last highlight.
    marks: u64,
    /// The id of the last passage.
    passages: u64,
    /// The search for topics that moved while the connection was lost, while it
    /// runs.
    absence: Option<absence::Search>,
    /// The number of the last absence.
    absences: u64,
    /// The newest message id in any channel, as far as the server told since
    /// the last reconnect. `None` if it did not yet.
    newest: Option<i64>,
}

impl State {
    /// An empty chat state for the server at this address.
    pub fn new(server: &str) -> Self {
        Self {
            me: None,
            history: History::new(server),
            composer: composer::State::default(),
            reactions: reactions::State::default(),
            outbox: Outbox::default(),
            home: None,
            feed: None,
            targets: Targets::default(),
            selected_topic: None,
            is_beside: false,
            reading: reading::State::default(),
            marked: None,
            marks: 0,
            passages: 0,
            absence: None,
            absences: 0,
            newest: None,
        }
    }

    /// The pane that the open thread is in. The main pane if none is open.
    pub fn pane(&self) -> Pane {
        if self.is_beside {
            Pane::Beside
        } else {
            Pane::Main
        }
    }

    /// The thread or the post that is open in a pane.
    pub fn topic(&self, pane: Pane) -> Option<&Name> {
        let is_there = self.is_beside == (pane == Pane::Beside);
        self.selected_topic.as_ref().filter(|_| is_there)
    }

    /// The conversation that is open in a pane while `base` is open. This is
    /// the channel as a whole if the channel is unrolled, has no chat of its
    /// own, or if that is not known yet.
    pub fn place_in(&self, pane: Pane, base: &Base) -> Place {
        let home = self.home.as_ref().filter(|_| pane == Pane::Main);
        base.narrowed(self.topic(pane).or(home))
    }

    /// What is open while `base` is open: a thread or post, or the channel
    /// itself.
    pub fn place(&self, base: &Base) -> Place {
        base.narrowed(self.selected_topic.as_ref())
    }

    /// Whether the main pane shows the open channel's own chat or all of its
    /// topics, and not a thread or a list.
    pub fn is_home(&self) -> bool {
        (self.home.is_some() || self.feed.is_some()) && self.topic(Pane::Main).is_none()
    }

    /// Whether the open channel shows the messages of all its topics.
    pub fn is_unrolled(&self) -> bool {
        self.feed.is_some() && self.topic(Pane::Main).is_none()
    }

    /// Whether this pane shows the messages of all topics.
    fn unrolls(&self, pane: Pane) -> bool {
        pane == Pane::Main && self.is_unrolled()
    }

    /// Unroll the open channel, or stop that with `None`. `unnamed` is the
    /// topic for messages without a chosen topic, if the channel has one.
    pub fn unroll(&mut self, unnamed: Option<Option<&Name>>) {
        let Some(unnamed) = unnamed else {
            self.feed = None;
            self.composer.stop_choosing();
            return;
        };
        let feed = self.feed.get_or_insert_default();
        feed.unnamed = unnamed.cloned();
    }

    /// Where the composer of a pane writes to while `base` is open. In an
    /// unrolled channel that is one of its topics, or the channel as a whole if
    /// a topic has to be chosen first.
    pub fn destination(&self, pane: Pane, base: &Base) -> Place {
        let place = self.place_in(pane, base);
        let (Place::Channel(stream_id), Some(feed)) = (&place, &self.feed) else {
            return place;
        };
        let edited = feed.edited.as_ref();
        let edited = edited.map(|name| Place::topic(*stream_id, name));
        edited
            .filter(|it| self.composer.is_editing(it))
            .unwrap_or_else(|| self.target(*stream_id, feed))
    }

    /// The topic for a new message in an unrolled channel: the one that was
    /// chosen, or else that of the newest message in the list.
    fn target(&self, stream_id: i64, feed: &feed::State) -> Place {
        let whole = Place::Channel(stream_id);
        if let Some(name) = self.targets.get(stream_id) {
            return Place::topic(stream_id, name);
        }
        let newest = self.shown(&whole).last().map(|it| &it.topic);
        let named = newest.filter(|name| !api::message::is_unnamed(name.as_str()));
        let topic = named.or(feed.unnamed.as_ref());
        topic.map_or(whole, |name| Place::topic(stream_id, name))
    }

    /// Choose the topic that new messages go to in an unrolled channel. The
    /// draft for the previous topic moves along. Returns false if the topic
    /// can't change because an edit with changed text is open.
    fn choose(&mut self, stream_id: i64, topic: Name) -> bool {
        let Some(feed) = &self.feed else {
            return false;
        };
        let target = self.target(stream_id, feed);
        let written = self.destination(Pane::Main, &Base::Channel(stream_id));
        if !self.composer.release(&written) {
            return false;
        }
        self.composer.stop_choosing();
        self.composer
            .carry(&target, Place::topic(stream_id, &topic));
        self.targets.set(stream_id, topic);
        true
    }

    /// Keep the topic of a draft in an unrolled channel, even when newer
    /// messages arrive in other topics.
    fn keep_target(&mut self, base: &Base) {
        let (Some(stream_id), Some(feed)) = (base.channel(), &self.feed) else {
            return;
        };
        let target = self.target(stream_id, feed);
        if self.targets.get(stream_id).is_none()
            && self.is_writing(&target)
            && let Some(name) = target.name()
        {
            self.targets.set(stream_id, name.clone());
        }
    }

    /// Set which topic is the open channel's own chat, and load it if it is
    /// visible.
    pub fn set_home(&mut self, base: &Base, home: Option<&Name>, client: &Client) -> Task<Message> {
        self.home = home.cloned();
        self.keep_target(base);
        // While moved topics are looked for, one of them can have the old name
        // of another.
        if self.is_catching_up() && home.is_some_and(|home| !home.is_empty()) {
            return Task::none();
        }
        if self.home.is_some() && self.selected_topic == self.home {
            // The channel's own chat shows in the main pane, not as a thread
            // beside it.
            self.close_beside();
            self.selected_topic = None;
        }
        let place = self.place_in(Pane::Main, base);
        // After a failure the user has to retry.
        if self.history.load(&place).is_some() {
            return Task::none();
        }
        self.load(place, client)
    }

    /// The range of message ids in which a conversation is loaded without gaps.
    /// `None` while it loads.
    pub fn span(&self, place: &Place) -> Option<RangeInclusive<i64>> {
        if let Some(passage) = self.detached(place) {
            let is_whole = passage.load(Part::Older) == passage::Load::Done;
            let first = passage.messages.first()?.id;
            let last = passage.messages.last()?.id;
            return Some(if is_whole { 0 } else { first }..=last);
        }
        let from = match self.history.load(place)? {
            Load::Ready { has_oldest: true } => 0,
            Load::Ready { .. } => self.history.reach(place)?.from,
            Load::Loading | Load::Failed => return None,
        };
        Some(from..=i64::MAX)
    }

    /// The range of message ids in the chat of `place` that is near the visible
    /// part, and how many loaded messages are in that range or below it.
    pub fn near(&self, place: &Place) -> Option<(RangeInclusive<i64>, usize)> {
        /// How many messages before the first visible one count as near.
        const AHEAD: usize = 20;

        let span = self.span(place)?;
        let ids: Vec<i64> = self.shown(place).map(|message| message.id).collect();
        let top = self.reading.top(Pane::Main, ids.last().copied());
        let top = top.map_or(ids.len(), |top| ids.partition_point(|id| *id < top));
        let from = top.checked_sub(AHEAD).and_then(|index| ids.get(index));
        let from = from.map_or(*span.start(), |id| *span.start().max(id));
        let below = ids.len() - ids.partition_point(|id| *id < from);
        Some((from..=*span.end(), below))
    }

    /// Whether the composer of a place has a draft or an edit.
    pub fn is_writing(&self, place: &Place) -> bool {
        !self.composer.draft(place).is_empty() || self.composer.is_editing(place)
    }

    /// Where the draft in a pane will be sent, for the typing notice. `None` if
    /// there is no text or the address is not known. An edit does not count, as
    /// nobody waits for it.
    pub fn recipient(&self, open: Open<'_>, pane: Pane) -> Option<To> {
        let place = self.destination(pane, &open.base());
        let is_written = !self.composer.draft(&place).text.is_empty();
        let is_written = is_written && !self.composer.is_editing(&place);
        place.address().filter(|_| is_written)
    }

    /// The topics of a channel that have a draft or a failed message but are
    /// missing from its list of topics: the user lost access to them, or they
    /// were never created.
    pub fn unlisted<'a>(
        &'a self,
        stream_id: i64,
        topics: &[canard_model::topic::Topic],
    ) -> Vec<&'a Name> {
        let written = self.composer.topics().chain(self.outbox.failed());
        let here = written.filter(|topic| topic.stream_id == stream_id);
        let names = here.map(|topic| &topic.name);
        let is_stray = |name: &&Name| !topics.iter().any(|it| it.name == **name);
        let names: BTreeSet<&Name> = names.filter(is_stray).collect();
        names.into_iter().collect()
    }

    /// A loaded message, by id.
    pub fn message(&self, id: i64) -> Option<&message::Message> {
        self.history.message(id)
    }

    /// Whether a sent message is still waiting for the server's answer.
    pub fn is_sending(&self) -> bool {
        self.outbox.is_busy()
    }

    /// The failed messages, as drafts for the places they were written to.
    pub fn failed(&self) -> impl Iterator<Item = composer::unsent::Written> {
        self.outbox.written()
    }

    /// A message in the outbox.
    pub fn outgoing(&self, id: u64) -> Option<&Outgoing> {
        self.outbox.get(id)
    }

    /// Start editing a message, if a pane shows it while `base` is open.
    pub fn edit(&mut self, id: i64, pane: Pane, base: &Base) -> Task<Message> {
        let place = self.place_in(pane, base);
        let message = self.history.message(id).filter(|it| place.shows(it));
        let Some((content, topic)) = message.map(|it| (it.content.clone(), it.topic.clone()))
        else {
            return Task::none();
        };
        let place = match place {
            Place::Channel(stream_id) => {
                let written = self.destination(pane, base);
                let place = Place::topic(stream_id, &topic);
                // An edit with changed text keeps the composer.
                if written != place && !self.composer.release(&written) {
                    return component::composer::focus(pane.text());
                }
                if let Some(feed) = &mut self.feed {
                    feed.edited = Some(topic);
                }
                place
            }
            place => place,
        };
        let edited = self.composer.edit(place, id, content, pane);
        edited.map(Message::Composer)
    }

    /// Insert text into the composer of the pane that is in use.
    pub fn insert(&mut self, words: &str, base: &Base) -> Task<Message> {
        let pane = self.pane();
        let place = self.destination(pane, base);
        self.composer
            .insert(place, words, pane)
            .map(Message::Composer)
    }

    /// The direct conversations that have a draft or a failed message.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        self.composer.people().chain(self.outbox.people())
    }

    /// Handle a message from one of the panes. Server answers carry the place
    /// they belong to.
    pub fn update(
        &mut self,
        message: Message,
        client: &Client,
        open: Option<&Base>,
        pane: Pane,
    ) -> Action<Instruction, Message> {
        // Server answers can arrive for any conversation, not only the open
        // one.
        let message = match message {
            Message::HistoryLoaded { place, page } => {
                if let Ok(page) = &page {
                    self.outbox.receive(&page.messages, false);
                }
                let base = place.base();
                self.history.finish(place, page);
                return Action::instruction(Instruction::Loaded(base));
            }
            Message::OlderLoaded { place, from, page } => {
                if let Ok(page) = &page {
                    self.outbox.receive(&page.messages, false);
                }
                let base = place.base();
                let is_outdated = self.history.finish_older(&place, from, page);
                return if is_outdated {
                    Action::task(self.load_older(place, client))
                } else {
                    Action::instruction(Instruction::Loaded(base))
                };
            }
            Message::PassageLoaded { id, part, page } => {
                if let Ok(page) = &page {
                    self.outbox.receive(&page.messages, false);
                }
                let is_open = self.history.finish_passage(id, part, page);
                if self.missing(None).is_some_and(|it| it.id == id) {
                    return Action::task(dismiss(id));
                }
                let passage = self.history.passage.as_ref().filter(|_| is_open);
                let Some(passage) = passage else {
                    return Action::none();
                };
                let base = passage.place.base();
                let is_here = passage.load(Part::Around) == passage::Load::Done;
                let marked = if part == Part::Around && is_here {
                    let target = passage.target();
                    Task::batch([
                        self.scroll_to(pane, key(Row::Message, target)),
                        self.mark(target),
                    ])
                } else {
                    Task::none()
                };
                return Action::task(marked).with_instruction(Instruction::Loaded(base));
            }
            Message::Dismiss(id) => {
                let is_over = |it: &mut Passage| {
                    it.id == id && it.load(Part::Around) == passage::Load::Failed
                };
                self.history.pending.take_if(is_over);
                return Action::none();
            }
            Message::Unmark(id) => {
                self.marked.take_if(|(marked, _)| *marked == id);
                return Action::none();
            }
            Message::Sent { id, result } => {
                let history = &self.history;
                self.outbox
                    .finish(id, result, |id| history.message(id).is_some());
                return Action::none();
            }
            Message::Verified { id, place, found } => {
                let is_open = open.is_some_and(|it| self.place_in(pane, it).holds(&place));
                let is_writing = |it: &Base| self.is_writing(&self.destination(pane, it));
                let is_writing = open.is_some_and(is_writing) || self.is_writing(&place);
                match found {
                    Ok(Some(found)) => {
                        let history = &self.history;
                        let is_known = |id| history.message(id).is_some();
                        self.outbox.finish(id, Ok(found), is_known);
                    }
                    Ok(None) if is_open && !is_writing => {
                        return Action::task(self.recover(id, place, pane));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        tracing::warn!("Failed to look for a message: {err}");
                        self.outbox.suspect(id);
                    }
                }
                return Action::none();
            }
            Message::Located {
                number,
                channels,
                answer,
            } => {
                // Ignore an answer from before another loss of the connection.
                let is_awaited = |absence: &absence::Search| absence.number == number;
                if !self.absence.as_ref().is_some_and(is_awaited) {
                    return Action::none();
                }
                let relocations = match answer {
                    Ok(answer) => {
                        let absence = self.absence.take();
                        absence.map_or_else(Vec::new, |absence| absence.moved(&answer))
                    }
                    // The absence stays, so the next reconnect tries again.
                    Err(err) => {
                        tracing::error!("Failed to look for topics that moved: {err}");
                        Vec::new()
                    }
                };
                return if relocations.is_empty() {
                    Action::task(self.catch_up(client, open))
                } else {
                    Action::instruction(Instruction::Located {
                        relocations,
                        channels,
                    })
                };
            }
            Message::Reactions(msg) => {
                let action = self.reactions.update(msg, client, pane);
                let instruction = action.instruction.map(|instruction| match instruction {
                    reactions::Instruction::Persist => Instruction::Persist,
                    reactions::Instruction::Show { message_id, emoji } => {
                        Instruction::Reactions { message_id, emoji }
                    }
                });
                return Action {
                    instruction,
                    task: action.task.map(Message::Reactions),
                };
            }
            Message::Composer(msg) => {
                // Without a pane beside the channel, a message for it is
                // outdated. It must not apply to the channel.
                let is_open = pane == Pane::Main || self.is_beside;
                let open = open.filter(|_| is_open);
                let open = open.map(|base| self.destination(pane, base));
                let stream_id = open.as_ref().and_then(Place::stream_id);
                let action = self.composer.update(msg, client, open, pane);
                let written = action.task.map(Message::Composer);
                return match action.instruction {
                    Some(composer::Instruction::Send { draft, to }) => {
                        let sent = self.send(draft, to, pane, client);
                        Action::task(Task::batch([written, sent]))
                    }
                    Some(composer::Instruction::Uploaded(uploaded)) => {
                        Action::task(written).with_instruction(Instruction::Uploaded(uploaded))
                    }
                    Some(composer::Instruction::Pictures(message)) => {
                        Action::instruction(Instruction::Pictures(message))
                    }
                    Some(composer::Instruction::Context(target)) => {
                        Action::instruction(Instruction::Context(target))
                    }
                    Some(composer::Instruction::Choose(topic)) => {
                        if let Some(stream_id) = stream_id.filter(|_| self.unrolls(pane)) {
                            self.choose(stream_id, topic);
                        }
                        Action::task(written)
                    }
                    Some(composer::Instruction::EditLast) => {
                        Action::task(written).with_instruction(Instruction::EditLast(pane))
                    }
                    Some(composer::Instruction::Follow(link)) => {
                        Action::task(written).with_instruction(Instruction::Follow(link))
                    }
                    Some(composer::Instruction::Leave) => {
                        self.close_beside();
                        Action::task(written)
                    }
                    None => Action::task(written),
                };
            }
            Message::Pictures(msg) => return Action::instruction(Instruction::Pictures(msg)),
            Message::Context(target) => return Action::instruction(Instruction::Context(target)),
            Message::Profile { id, edges } => {
                return Action::instruction(Instruction::Profile { id, edges });
            }
            Message::Strip { id, is_sure } => {
                return Action::instruction(Instruction::Strip { id, is_sure });
            }
            message => message,
        };

        let Some(base) = open else {
            return Action::none();
        };
        let place = self.place_in(pane, base);
        match message {
            Message::Reload if self.passage(&place).is_some() => {
                Action::task(self.load_passage(Part::Around, client))
            }
            Message::Reload => Action::task(self.load(place, client)),
            Message::Seek => Action::task(self.load_passage(Part::Around, client)),
            Message::Near(Part::Older) if self.detached(&place).is_none() => {
                Action::task(self.load_older(place, client))
            }
            Message::Near(part) => Action::task(self.load_passage(part, client)),
            Message::Retry(id) => {
                let Some(request) = self.outbox.retry(id, time::now()) else {
                    return Action::none();
                };
                Action::task(self.deliver(id, request, client))
            }
            // Don't replace a draft.
            Message::Edit(_) if self.is_writing(&self.destination(pane, base)) => Action::none(),
            Message::Edit(id) => {
                let to = self.outbox.get(id).map(|it| &it.request.to);
                let place = to.filter(|to| place.has(to)).map(Place::from);
                let Some(place) = place.filter(|it| !self.is_writing(it)) else {
                    return Action::none();
                };
                let uncertain = self.outbox.uncertain().find(|(it, _)| *it == id);
                let Some((_, request)) = uncertain else {
                    return Action::task(self.recover(id, place, pane));
                };
                // If the message did arrive, it must not go back into the
                // composer. So ask the server first.
                let others = self.outbox.arrived().clone();
                let answer = request.confirm(client.clone(), others);
                Action::task(Task::perform(answer, move |found| Message::Verified {
                    id,
                    place: place.clone(),
                    found,
                }))
            }
            Message::Discard(id) => {
                self.outbox.take(id);
                Action::none()
            }
            Message::SelectTopic(topic) => Action::task(match base.channel() {
                Some(stream_id) => self.narrow(stream_id, topic, Pane::Beside, client),
                None => Task::none(),
            }),
            Message::WriteTo(topic) => {
                if let Some(stream_id) = base.channel().filter(|_| self.unrolls(pane)) {
                    self.choose(stream_id, topic);
                }
                Action::task(component::composer::focus(pane.text()))
            }
            Message::ShowThreads => Action::instruction(Instruction::ShowThreads),
            Message::Scrolled { viewport, last } => {
                if viewport.is_at_end {
                    // The newest message is visible, so the list shows and
                    // follows the regular history.
                    let is_over = |it: &mut Passage| it.place == place && it.is_complete();
                    self.history.passage.take_if(is_over);
                }
                self.reading.record(pane, viewport, last);
                Action::none()
            }
            Message::Detached(is_far) => {
                self.reading.detach(pane, is_far);
                Action::none()
            }
            Message::JumpToNew => {
                let Some(line) = self.reading.line(pane) else {
                    return Action::none();
                };
                let is_here = self.starts_at(&place, line.id).is_some();
                Action::task(if is_here {
                    self.history.pending = None;
                    self.scroll_to(pane, key(Row::New, line.id))
                } else {
                    self.go_to(Spot { place, pane }, line.id, client)
                })
            }
            Message::MarkAsRead => {
                self.reading.dismiss(pane);
                Action::instruction(Instruction::Read(place))
            }
            Message::ScrollToEnd => {
                self.history.leave(|it| it.place == place);
                self.reading.detach(pane, false);
                Action::task(conversation::scroll_to_end(pane.list()))
            }
            // A message is answered in its own conversation, so ignore a reply
            // from another one.
            Message::StartReply(reply)
                if self
                    .message(reply.message_id)
                    .is_some_and(|it| !place.shows(it)) =>
            {
                Action::none()
            }
            Message::StartReply(reply) if self.unrolls(pane) => {
                let message = self.message(reply.message_id);
                let Some(topic) = message.and_then(Topic::of) else {
                    return Action::none();
                };
                if !self.choose(topic.stream_id, topic.name.clone()) {
                    return Action::task(component::composer::focus(pane.text()));
                }
                let written = self.composer.answer(Place::Topic(topic), reply, pane);
                Action::task(written.map(Message::Composer))
            }
            Message::StartReply(reply) => {
                let written = self.composer.answer(place, reply, pane);
                Action::task(written.map(Message::Composer))
            }
            Message::LinkClicked(url) => Action::instruction(Instruction::Follow(url)),
            Message::RequestAvatar(user_id) => {
                Action::instruction(Instruction::RequestAvatar(user_id))
            }
            Message::HistoryLoaded { .. }
            | Message::OlderLoaded { .. }
            | Message::PassageLoaded { .. }
            | Message::Unmark(_)
            | Message::Dismiss(_)
            | Message::Sent { .. }
            | Message::Verified { .. }
            | Message::Located { .. }
            | Message::Composer(_)
            | Message::Pictures(_)
            | Message::Context(_)
            | Message::Profile { .. }
            | Message::Strip { .. }
            | Message::Reactions(_) => Action::none(),
        }
    }

    /// Put a failed message back into the composer of a place.
    fn recover(&mut self, id: u64, place: Place, pane: Pane) -> Task<Message> {
        let Some(outgoing) = self.outbox.take(id) else {
            return Task::none();
        };
        if let Some(topic) = place.as_topic().filter(|_| self.unrolls(pane)) {
            self.targets.set(topic.stream_id, topic.name.clone());
        }
        let restored = self.composer.recover(place, outgoing.draft, pane);
        restored.map(Message::Composer)
    }

    /// Send text that was not written in a composer.
    pub fn say(&mut self, to: To, words: &str, client: &Client) -> Task<Message> {
        let draft = Draft {
            text: text_editor::Content::with_text(words),
            ..Draft::default()
        };
        self.send(draft, to, Pane::Main, client)
    }

    /// Send a draft from the composer of a pane.
    fn send(&mut self, draft: Draft, to: To, pane: Pane, client: &Client) -> Task<Message> {
        self.history.leave(|it| it.place.has(&to));
        self.reading.dismiss(pane);
        let mut request = delivery::Message::new(to, draft.content());
        // Without `after`, the server is asked for the newest message before
        // sending.
        let known = self.history.newest();
        request.after = self
            .newest
            .map(|id| known.map_or(id, |known| known.max(id)));
        let now = time::now();
        let message = self
            .history
            .draft(&request, self.me.unwrap_or_default(), now);
        let content = self.history.read(&request.content);
        let id = self
            .outbox
            .push(draft, request.clone(), message, content, now);
        Task::batch([
            conversation::scroll_to_end(pane.list()),
            self.deliver(id, request, client),
        ])
    }

    /// Send a message that has this `id` in the outbox.
    fn deliver(&self, id: u64, request: delivery::Message, client: &Client) -> Task<Message> {
        let others = self.outbox.arrived().clone();
        let sent = request.deliver(client.clone(), others);
        Task::perform(sent, move |result| Message::Sent { id, result })
    }

    /// Load the messages of a place, unless they are loaded or loading.
    fn load(&mut self, place: Place, client: &Client) -> Task<Message> {
        // A channel as a whole has no messages of its own, unless it is
        // unrolled.
        let is_conversation = self.feed.is_some() || !matches!(place, Place::Channel(_));
        if !is_conversation || !self.history.begin(&place) {
            return Task::none();
        }
        let page = history::load(client.clone(), place.clone());
        Task::perform(page, move |page| Message::HistoryLoaded { place, page })
    }

    /// Load older messages of a place, unless there are none or they are
    /// loading.
    fn load_older(&mut self, place: Place, client: &Client) -> Task<Message> {
        let Some(from) = self.history.begin_older(&place) else {
            return Task::none();
        };
        let page = passage::load(client.clone(), place.clone(), Part::Older, from);
        Task::perform(page, move |page| Message::OlderLoaded { place, from, page })
    }

    /// Jump to a message of the place that is open in a pane, and highlight it
    /// for a moment. If the message is in the list already, only scroll to it.
    /// Otherwise load the messages around it. The current messages stay visible
    /// until then.
    pub fn go_to(&mut self, spot: Spot, id: i64, client: &Client) -> Task<Message> {
        let Spot { place, pane } = spot;
        // This replaces an earlier jump that still loads.
        self.history.pending = None;
        if self.shown(&place).any(|it| it.id == id) {
            let row = key(Row::Message, id);
            return Task::batch([self.scroll_to(pane, row), self.mark(id)]);
        }
        let is_empty = self.shown(&place).next().is_none();
        self.passages += 1;
        let passage = Passage::new(self.passages, place, id);
        if is_empty {
            self.history.passage = Some(passage);
        } else {
            self.history.pending = Some(passage);
        }
        self.load_passage(Part::Around, client)
    }

    /// Scroll to a row in a pane's list, unless it is visible.
    fn scroll_to(&self, pane: Pane, row: u64) -> Task<Message> {
        let has_bar = self.reading.unseen(pane).is_some();
        conversation::scroll_to_row(pane.list(), row, has_bar)
    }

    /// Load a part of the open passage, or the messages around the one to jump
    /// to. Does nothing if that part is loaded or loading.
    fn load_passage(&mut self, part: Part, client: &Client) -> Task<Message> {
        let pending = self
            .history
            .pending
            .as_mut()
            .filter(|_| part == Part::Around);
        let Some(passage) = pending.or(self.history.passage.as_mut()) else {
            return Task::none();
        };
        let id = passage.id;
        let Some(from) = passage.begin(part) else {
            return Task::none();
        };
        let page = passage::load(client.clone(), passage.place.clone(), part, from);
        Task::perform(page, move |page| Message::PassageLoaded { id, part, page })
    }

    /// Highlight a message that was jumped to, for a moment.
    fn mark(&mut self, id: i64) -> Task<Message> {
        const MOMENT: Duration = Duration::from_millis(2_500);

        self.marks += 1;
        let mark = self.marks;
        self.marked = Some((mark, id));
        Task::future(async move {
            tokio::time::sleep(MOMENT).await;
            Message::Unmark(mark)
        })
    }

    /// The passage around a message that could not be loaded, while the notice
    /// about it shows. Only for this place, or for any with `None`.
    fn missing(&self, place: Option<&Place>) -> Option<&Passage> {
        let pending = self.history.pending.as_ref();
        let pending = pending.filter(|it| it.load(Part::Around) == passage::Load::Failed);
        pending.filter(|it| place.is_none_or(|place| it.place == *place))
    }

    /// The open passage, if it is in this place: the messages around the one
    /// that was jumped to.
    fn passage(&self, place: &Place) -> Option<&Passage> {
        let passage = self.history.passage.as_ref();
        passage.filter(|it| it.place == *place)
    }

    /// The open passage of this place, while messages between it and the newest
    /// ones are missing.
    fn detached(&self, place: &Place) -> Option<&Passage> {
        self.passage(place).filter(|it| !it.is_complete())
    }

    /// The highlighted message that was just jumped to.
    pub fn marked(&self) -> Option<i64> {
        self.marked.map(|(_, id)| id)
    }

    /// The messages of a place that a pane shows.
    fn shown(&self, place: &Place) -> impl Iterator<Item = &message::Message> {
        let (apart, known) = match self.detached(place) {
            Some(passage) => (passage.messages.as_slice(), &[][..]),
            None => (&[][..], self.history.messages(&place.base())),
        };
        let floor = self.history.floor(place);
        let known = known.iter();
        let known = known.filter(move |message| place.shows(message) && message.id >= floor);
        apart.iter().chain(known)
    }

    /// How far the shown messages of a place reach.
    pub fn extent(&self, place: &Place) -> reading::Shown {
        let passage = self.passage(place);
        reading::Shown {
            last: self.shown(place).last().map(|message| message.id),
            is_latest: passage.is_none_or(Passage::is_complete),
        }
    }

    /// Whether the oldest message of a place is among the shown ones.
    fn has_oldest(&self, place: &Place) -> bool {
        match self.detached(place) {
            Some(passage) => passage.load(Part::Older) == passage::Load::Done,
            None => self.history.load(place) == Some(Load::Ready { has_oldest: true }),
        }
    }

    /// The message that the "new messages" line goes above, where `first` is
    /// the oldest unread message. `None` while messages before it are missing.
    fn starts_at(&self, place: &Place, first: i64) -> Option<i64> {
        let mut is_after = self.has_oldest(place);
        for message in self.shown(place) {
            if message.id >= first {
                return (is_after || message.id == first).then_some(message.id);
            }
            is_after = true;
        }
        None
    }

    /// The messages of the open passage, in any place.
    pub fn passage_messages(&self) -> &[message::Message] {
        let passage = self.history.passage.as_ref();
        passage.map_or(&[], |passage| &passage.messages)
    }

    /// Open a thread or a post of a channel in the main pane, or beside the
    /// channel.
    pub fn narrow(
        &mut self,
        stream_id: i64,
        topic: Name,
        pane: Pane,
        client: &Client,
    ) -> Task<Message> {
        // The chat stays where it was scrolled while a thread opens beside it.
        let chat = self.place_in(Pane::Main, &Base::Channel(stream_id));
        self.history
            .leave(|it| pane == Pane::Main || it.place != chat);
        self.selected_topic = Some(topic);
        self.is_beside = pane == Pane::Beside;
        let messages = self.load(self.place(&Base::Channel(stream_id)), client);
        Task::batch([conversation::scroll_to_end(pane.list()), messages])
    }

    /// Close the thread or the post, so that only the channel is open.
    pub fn close_topic(&mut self) {
        self.close_beside();
        self.selected_topic = None;
        self.history.leave(|_| true);
    }

    /// Go from a thread or a post to its channel, and scroll to the latest
    /// message.
    pub fn go_up(&mut self) -> Task<Message> {
        self.close_topic();
        conversation::scroll_to_end(Pane::Main.list())
    }

    /// Close the thread beside the channel. The channel stays as it is.
    pub fn close_beside(&mut self) {
        if self.is_beside {
            let closed = self.selected_topic.take();
            let is_closed = |it: &mut Passage| it.place.name() == closed.as_ref();
            self.history.pending.take_if(is_closed);
            self.is_beside = false;
            self.reading.close(Pane::Beside);
            self.reactions.close();
        }
    }

    /// Load the messages of a direct conversation, unless they are loaded or
    /// loading. A channel waits for [`set_home`](Self::set_home).
    pub fn request_history(&mut self, base: &Base, client: &Client) -> Task<Message> {
        self.load(base.narrowed(None), client)
    }

    /// Catch up after a reconnect: reload what is open, and mark the rest to be
    /// reloaded when it is opened. Topics can have been renamed in the
    /// meantime, so first ask the server where the open ones and those with
    /// drafts are. The signed-in user is subscribed to these `channels`.
    pub fn resume(
        &mut self,
        client: &Client,
        base: Option<&Base>,
        channels: Vec<i64>,
    ) -> Task<Message> {
        self.history.expire();
        self.newest = None;
        let open = [Pane::Main, Pane::Beside].map(|pane| {
            let place = base.map(|base| self.place_in(pane, base));
            place.and_then(|place| place.as_topic().cloned())
        });
        let topics = open
            .into_iter()
            .flatten()
            .chain(self.composer.topics().cloned())
            .chain(self.targets.iter().map(|(id, name)| Topic::new(id, name)));
        let topics: BTreeSet<Topic> = topics.chain(self.outbox.topics()).collect();
        // A channel's own chat (the topic with the empty name) can't be
        // renamed, so it does not have to wait.
        let topics = topics.into_iter().filter(|topic| !topic.name.is_empty());
        let whole = base.map(|base| self.place_in(Pane::Main, base));
        let whole = whole.filter(|place| place.name().is_none_or(Name::is_empty));
        let whole = whole.map_or_else(Task::none, |place| self.load(place, client));
        let topics = topics.map(|topic| {
            let known = self.history.known_in(&topic);
            (topic, known)
        });
        self.absences += 1;
        let number = self.absences;
        let absence = absence::Search::new(number, topics, self.absence.take());
        let Some(answer) = absence.ask(client.clone()) else {
            return Task::batch([whole, self.catch_up(client, base)]);
        };
        self.absence = Some(absence);
        let located = Task::perform(answer, move |answer| Message::Located {
            number,
            channels: channels.clone(),
            answer,
        });
        Task::batch([whole, located])
    }

    /// Load what is open, unless it is loaded or loading.
    pub fn refresh(&mut self, client: &Client, base: Option<&Base>) -> Task<Message> {
        let Some(base) = base else {
            return Task::none();
        };
        Task::batch([Pane::Main, Pane::Beside].map(|pane| {
            let place = self.place_in(pane, base);
            self.load(place, client)
        }))
    }

    /// Load the open conversation, and ask the server whether uncertain
    /// messages of the outbox arrived.
    pub fn catch_up(&mut self, client: &Client, base: Option<&Base>) -> Task<Message> {
        let open = self.refresh(client, base);
        let uncertain: Vec<_> = self.outbox.uncertain().collect();
        let mut others = self.outbox.arrived().clone();
        let client = client.clone();
        // One after the other, as two messages can have the same text.
        let confirmed = async move {
            let mut arrived = Vec::new();
            for (id, request) in uncertain {
                if let Ok(Some(found)) = request.confirm(client.clone(), others.clone()).await {
                    others.insert(found);
                    arrived.push((id, found));
                }
            }
            arrived
        };
        let confirmed = Task::future(confirmed).then(|arrived| {
            Task::batch(arrived.into_iter().map(|(id, found)| {
                let result = Ok(found);
                Task::done(Message::Sent { id, result })
            }))
        });
        Task::batch([open, confirmed])
    }

    /// Show messages with these emoji and linkifiers.
    pub fn reread(&mut self, emoji: &Arc<Standard>, linkifiers: &Arc<linkifier::List>) {
        if self.history.reread(emoji, linkifiers) {
            self.outbox.read(|content| self.history.read(content));
        }
    }

    /// The address of the server.
    pub fn server(&self) -> &str {
        self.history.server()
    }

    /// The known messages of a channel or a direct conversation.
    pub fn messages(&self, base: &Base) -> &[message::Message] {
        self.history.messages(base)
    }

    /// Insert a real-time message from the event queue.
    pub fn insert_message(&mut self, message: message::Message) {
        self.outbox.receive(slice::from_ref(&message), true);
        self.history.insert(message);
    }

    /// Apply the edited text of a message.
    pub fn edit_message(&mut self, id: i64, text: String) {
        self.history.edit(id, text);
    }

    /// Star messages, or remove their star.
    pub fn star_messages(&mut self, ids: &[i64], is_starred: bool) {
        self.history.star(ids, is_starred);
    }

    /// Handle a reaction event from the event queue.
    pub fn handle_reaction(
        &mut self,
        message_id: i64,
        reaction: Reaction,
        op: event_queue::reaction::Op,
    ) {
        self.history.react(message_id, reaction, op);
    }

    /// Delete messages. Returns the topics they were in.
    pub fn delete_messages(&mut self, ids: &[i64]) -> Vec<Topic> {
        self.outbox.forget(ids);
        self.composer.forget(ids);
        self.history.delete(ids).into_iter().collect()
    }

    /// Set the newest message id of all channels. From then on, new messages
    /// arrive as events.
    pub fn learn_newest(&mut self, id: i64) {
        self.newest = self.newest.max(Some(id));
    }

    /// Whether the app is still looking for topics that moved while the
    /// connection was lost.
    pub fn is_catching_up(&self) -> bool {
        self.absence.is_some()
    }

    /// Apply a move of messages to another topic, while `base` is open.
    pub fn relocate(&mut self, relocation: &Relocation, base: Option<&Base>) {
        self.history.relocate(relocation);
        let absence = self.absence.as_mut();
        if absence.is_none_or(|absence| absence.relocate(relocation)) {
            self.follow(slice::from_ref(relocation), base);
        }
    }

    /// Apply the moves that were found after the connection was lost.
    pub fn find(&mut self, moves: &[Relocation], base: Option<&Base>) {
        self.history.find(moves);
        self.follow(moves, base);
    }

    /// Apply moves to drafts, edits and the open conversation.
    fn follow(&mut self, moves: &[Relocation], base: Option<&Base>) {
        self.outbox.relocate(moves);
        self.reading.relocate(moves);
        let open = base.map(|base| [Pane::Main, Pane::Beside].map(|it| self.destination(it, base)));
        self.composer
            .relocate(moves, open.as_slice().as_flattened());
        self.targets.relocate(moves);
        let Some(Base::Channel(stream_id)) = base else {
            return;
        };
        let moved = |name: &Name| relocation::of_topic(moves, *stream_id, name);
        let edited = self.feed.as_mut().and_then(|feed| feed.edited.as_mut());
        if let Some(edited) = edited
            && let Some(moved) = moved(edited).filter(|it| it.follows())
        {
            edited.clone_from(&moved.to.name);
        }
        if let Some(home) = &mut self.home
            && let Some(moved) = moved(home).filter(|it| it.follows() && it.stays())
        {
            home.clone_from(&moved.to.name);
        }
        let Some(moved) = self.selected_topic.as_ref().and_then(moved) else {
            return;
        };
        if moved.stays() {
            self.selected_topic = Some(moved.to.name.clone());
        } else if !self.is_writing(&Place::Topic(moved.from.clone())) {
            // A thread that moved to another channel closes, unless it has a
            // draft. The draft stays visible and is not sent anywhere else.
            self.close_topic();
        }
    }

    /// Close the open channel or direct conversation.
    pub fn leave(&mut self) {
        // Keep the chosen topic of channels with a draft, and reset the rest.
        let targets = self.targets.iter();
        let targets = targets.map(|(id, name)| (id, Place::topic(id, name)));
        let left = targets.filter(|(_, place)| !self.is_writing(place));
        let left: Vec<i64> = left.map(|(id, _)| id).collect();
        for stream_id in left {
            self.targets.clear(stream_id);
        }
        self.composer.stop_choosing();
        self.feed = None;
        self.home = None;
        self.selected_topic = None;
        self.is_beside = false;
        self.history.leave(|_| true);
        self.reactions.close();
    }
}

/// The message list of a pane, with cards for the `threads` started from it,
/// and the composer.
#[expect(clippy::too_many_arguments, reason = "each is state of its own")]
pub fn view<'a>(
    state: &'a State,
    pane: Pane,
    open: Option<Open<'a>>,
    org: &'a org::Org,
    settings: Settings<'_>,
    gallery: &'a gallery::State,
    typing: &typing::State,
    threads: &[Thread<'a>],
) -> Element<'a, Message> {
    let Some(open) = open else {
        return notice::empty("No channel selected", None);
    };
    let base = open.base();
    let place = state.place_in(pane, &base);
    let is_unrolled = state.unrolls(pane);
    if matches!(place, Place::Channel(_)) && !is_unrolled {
        // It is not known yet which topic is the channel's own chat.
        return conversation::loading();
    }
    let span = state.span(&place);
    let threads = threads.iter().filter(|thread| {
        let span = span.as_ref();
        span.is_some_and(|span| span.contains(&thread.first.id))
    });
    let threads = threads.copied().map(Event::Thread);
    let messages = if let Some(passage) = state.detached(&place) {
        match passage.load(Part::Around) {
            passage::Load::Done => {
                let known = passage.messages.iter().map(Event::Message);
                let known = known.chain(threads).collect();
                transcript(state, pane, open, known, org, settings, gallery)
            }
            passage::Load::Failed => notice::failed("Couldn't load messages", Message::Reload),
            passage::Load::More | passage::Load::Loading => conversation::loading(),
        }
    } else {
        let floor = state.history.floor(&place);
        let known = state.history.messages(&base).iter();
        let known = known.filter(|message| place.shows(message) && message.id >= floor);
        let known: Vec<Event<'a>> = known.map(Event::Message).chain(threads).collect();
        let is_empty = known.is_empty() && state.outbox.shown_in(&place).next().is_none();
        match state.history.load(&place) {
            Some(Load::Failed) if is_empty => {
                notice::failed("Couldn't load messages", Message::Reload)
            }
            None | Some(Load::Loading) if is_empty => conversation::loading(),
            _ => transcript(state, pane, open, known, org, settings, gallery),
        }
    };
    let failed = state.missing(Some(&place)).map(|_| {
        let words = "Couldn't load the message";
        conversation::failed(words, Message::Seek)
    });
    let messages = conversation::overlay(messages, failed);
    // Users who may not post here can still edit their earlier messages.
    let written = state.destination(pane, &base);
    let is_editing = state.composer.is_editing(&written);
    match open.is_read_only().filter(|_| !is_editing) {
        Some(reason) => conversation::read_only(messages, reason, settings.is_compact),
        None => {
            let composer = composer::view(
                &state.composer,
                pane,
                open,
                written,
                is_unrolled,
                org,
                settings,
            );
            let typing = typing::words(typing, &place, org);
            let typing = typing.map(|(who, what)| component::typing(who, what));
            let composer = composer.map(Message::Composer).boxed();
            conversation::with_composer(messages, typing, composer)
        }
    }
}

/// Hide the notice about a passage that could not be loaded after some seconds.
fn dismiss(id: u64) -> Task<Message> {
    const WAIT: Duration = Duration::from_secs(8);

    Task::future(async move {
        tokio::time::sleep(WAIT).await;
        Message::Dismiss(id)
    })
}

/// How many bits of a key hold the kind of row.
const BITS: u32 = 4;

fn key(row: Row, id: i64) -> u64 {
    (id.unsigned_abs() << BITS) | row as u64
}

/// The kind of row and the id in a key. The kind is `None` for rows that don't
/// show which messages are visible.
fn row(key: u64) -> (Option<Row>, i64) {
    let kind = key & ((1 << BITS) - 1);
    let mut rows = [Row::Message, Row::Thread, Row::Welcome].into_iter();
    let row = rows.find(|row| *row as u64 == kind);
    (row, i64::try_from(key >> BITS).unwrap_or_default())
}

/// Messages by the same sender within this many seconds share a heading.
pub(super) const GROUP_SECONDS: i64 = 300;

fn transcript<'a>(
    state: &'a State,
    pane: Pane,
    open: Open<'a>,
    mut events: Vec<Event<'a>>,
    org: &'a org::Org,
    settings: Settings<'_>,
    gallery: &'a gallery::State,
) -> Element<'a, Message> {
    events.sort_by_key(|event| event.message().id);
    let sent = events.iter().filter_map(|event| match event {
        Event::Message(message) => Some(*message),
        Event::Thread(_) | Event::Outgoing(_) => None,
    });
    let messages: Vec<&message::Message> = sent.collect();
    let base = open.base();
    let place = state.place_in(pane, &base);
    let waiting = state.outbox.shown_in(&place).map(Event::Outgoing);
    // The id for rows that exist once in a list, so that their keys differ
    // between conversations.
    let whole = match &base {
        Base::Channel(id) => *id,
        Base::Direct(people) => people.ids().iter().sum(),
    };
    let mut items: Vec<Item<'a, Message>> = Vec::with_capacity(events.len() + 1);
    let written = state.destination(pane, &base);
    let is_writing = state.is_writing(&written);
    let can_write = open.is_read_only().is_none();
    let answering = state.composer.answered(&written).filter(|_| can_write);
    let passage = state.passage(&place);
    // Messages between the passage and the newest ones are missing, so messages
    // in the outbox don't show below it.
    let apart = state.detached(&place);
    if apart.is_none() {
        events.extend(waiting);
    }
    let reach = state.history.reach(&place).filter(|_| apart.is_none());
    let has_oldest = state.has_oldest(&place);
    let line = state.reading.line(pane);
    let start = line.and_then(|line| Some((line.id, state.starts_at(&place, line.id)?)));
    let newest = messages.last().map(|message| message.id);
    let older = apart.map(|it| it.load(Part::Older));
    let problem = if older.or(reach.map(|it| it.older)) == Some(passage::Load::Failed) {
        Some(("Couldn't load messages.", Message::Near(Part::Older)))
    } else {
        (apart.is_none() && state.history.load(&place) == Some(Load::Failed))
            .then_some(("Couldn't load new messages.", Message::Reload))
    };
    if has_oldest {
        items.push(conversation::item(
            key(Row::Welcome, whole),
            welcome(open, &place, messages.first().copied(), org, settings),
        ));
    }
    if let Some((words, on_retry)) = problem {
        items.push(conversation::item(
            key(Row::Problem, whole),
            conversation::problem(words, on_retry),
        ));
    }
    // The message at the edge of the passage. More messages load when it
    // becomes visible.
    let edge = |part, message: Option<&&message::Message>| {
        let has_more = apart.is_some_and(|it| it.load(part) == passage::Load::More);
        message.filter(|_| has_more).map(|it| it.id)
    };
    let first = edge(Part::Older, messages.first());
    let last = edge(Part::Newer, messages.last());
    // Messages from before a gap can be loaded as well. So more load both at
    // the gap and at the first message.
    let has_more = |it: &history::Reach| it.older == passage::Load::More;
    let gap = reach.filter(has_more).and_then(|reach| {
        let mut messages = messages.iter();
        messages.find(|it| it.id >= reach.from).map(|it| it.id)
    });
    let first = first.or(messages.first().filter(|_| gap.is_some()).map(|it| it.id));

    let is_unrolled = state.unrolls(pane);
    let channel = open.channel();
    let heading = |topic: &Name| {
        let write = can_write.then(|| Message::WriteTo(topic.clone()));
        let open = Message::SelectTopic(topic.clone());
        let title = channel.map_or_else(|| sidebar::topic_name(topic), |it| it.title(topic));
        let line = conversation::topic(title.to_owned(), open, write);
        let target = Target::Topic(Place::topic(whole, topic));
        context::target(line, Message::Context(target))
    };
    // A thread shows when it began. In compact chat dates only appear in
    // dividers, so an older page also needs a date above its first message.
    let is_thread = channel.is_some_and(|it| it.thread(&place).is_some());
    let mut previous: Option<&message::Message> = None;
    let mut last_thread = None;
    let mut last_topic = None;
    for event in events {
        let message = event.message();
        let is_new_day = match previous {
            Some(last) => time::day(last.timestamp) != time::day(message.timestamp),
            None => {
                (is_thread && has_oldest)
                    || ((settings.is_compact || settings.hides_timestamps)
                        && time::day(message.timestamp) != time::day(settings.now))
            }
        };
        let divider = start.filter(|(_, start)| *start == message.id);
        if let Some((line, _)) = divider {
            let date = is_new_day.then(|| time::date(message.timestamp, settings.now));
            items.push(conversation::item(
                key(Row::New, line),
                conversation::divider(date),
            ));
        } else if is_new_day {
            items.push(conversation::item(
                key(Row::Day, message.id),
                conversation::day(time::date(message.timestamp, settings.now)),
            ));
        }
        if let Event::Thread(thread) = event {
            let row = card(thread, state, org, settings);
            items.push(conversation::item(key(Row::Thread, message.id), row));
            last_thread = Some(message.id);
            previous = Some(message);
            continue;
        }
        let outgoing = match event {
            Event::Outgoing(outgoing) => Some(outgoing),
            _ => None,
        };
        let topic = event.topic();
        let is_other = is_unrolled && last_topic.replace(topic) != Some(topic);
        if is_other {
            let key = match outgoing {
                Some(outgoing) => key(Row::Heading, outgoing.id.cast_signed()),
                None => key(Row::Topic, message.id),
            };
            items.push(conversation::item(key, heading(topic)));
        }
        let continues = !settings.is_compact
            && divider.is_none()
            && !is_other
            && last_thread != previous.map(|last| last.id)
            && previous.is_some_and(|last| {
                last.sender_id == message.sender_id
                    && message.timestamp.saturating_sub(last.timestamp) < GROUP_SECONDS
            });
        let is_writing =
            is_writing || outgoing.is_some_and(|it| state.is_writing(&Place::from(&it.request.to)));
        let post = Post {
            message,
            pane,
            content: outgoing.map_or_else(
                || state.history.content(message.id),
                |outgoing| Some(&outgoing.content),
            ),
            outgoing,
            is_writing,
            gallery,
            open,
            continues: continues && !is_new_day,
            is_marked: state.marked() == Some(message.id),
            is_answered: outgoing.is_none() && answering == Some(message.id),
            answered: state.history.answered(message),
            reactions: &state.reactions,
        };
        let mut post = post.view(org, settings).map(Message::from).boxed();
        for (part, _) in [(Part::Older, first.or(gap)), (Part::Newer, last)]
            .into_iter()
            .filter(|(_, id)| *id == Some(message.id))
        {
            let near = sensor(post).key(message.id);
            post = near.on_show(move |_| Message::Near(part)).boxed();
        }
        let key = match outgoing {
            Some(outgoing) => key(Row::Outgoing, outgoing.id.cast_signed()),
            None => key(Row::Message, message.id),
        };
        items.push(conversation::item(key, post));
        previous = Some(message);
    }
    if apart.is_some_and(|it| it.load(Part::Newer) == passage::Load::Failed) {
        items.push(conversation::item(
            key(Row::Newer, whole),
            conversation::problem("Couldn't load messages.", Message::Near(Part::Newer)),
        ));
    }
    let list = conversation::list(
        pane.list(),
        items,
        passage.map_or(conversation::Opening::End, |passage| {
            conversation::Opening::Row(key(Row::Message, passage.target()))
        }),
        conversation::End {
            is_followed: passage.is_none(),
            has_button: apart.is_some() || state.reading.is_far(pane),
            has_composer: can_write || state.composer.is_editing(&written),
        },
        move |viewport| Message::Scrolled {
            viewport,
            last: newest,
        },
        Message::Detached,
        Message::ScrollToEnd,
    );
    let Some(line) = state.reading.unseen(pane) else {
        return conversation::overlay(list, None);
    };
    let count = match line.count {
        1 => "1 new message".to_owned(),
        count => format!("{count} new messages"),
    };
    let first = state.message(line.id);
    let words = match first.map(|first| time::since(first.timestamp, settings.now)) {
        Some(since) => format!("{count} since {since}"),
        None => count,
    };
    let bar = conversation::unread(words, Message::JumpToNew, Message::MarkAsRead);
    conversation::overlay(list, Some(bar))
}

/// The card of a thread in the message list, with its latest message.
fn card<'a>(
    thread: Thread<'a>,
    state: &'a State,
    org: &'a org::Org,
    settings: Settings<'_>,
) -> Element<'a, Message> {
    let Thread {
        name,
        first,
        latest,
        ..
    } = thread;
    let place = Place::topic(first.stream_id.unwrap_or_default(), name);
    let tally = org.tally(&place);
    let server = &org.account.server_url;
    let words = content::summary(&latest.content, server, &org.emoji.catalog.standard);
    let row = component::thread::start(
        sidebar::topic_name(name),
        thread::author(org, first, settings.names),
        settings.time(first.timestamp),
        thread.count(),
        (
            thread::person(org, latest, settings.names),
            words,
            time::ago(latest.timestamp, settings.now),
        ),
        Message::SelectTopic(name.clone()),
        Message::ShowThreads,
    )
    .compact(settings.is_compact)
    .hide_timestamps(settings.hides_timestamps)
    .open(state.topic(Pane::Beside) == Some(name))
    .unread(tally.is_unread)
    .mentions(tally.mentions);
    let row = context::target(row, Message::Context(Target::Topic(place)));
    if settings.is_compact {
        return row.into();
    }
    let sender = latest.sender_id;
    sensor(row)
        .key(sender)
        .on_show(move |_| Message::RequestAvatar(sender))
        .boxed()
}

/// The welcome text above the `first` message of a place.
fn welcome<'a>(
    open: Open<'a>,
    place: &Place,
    first: Option<&'a message::Message>,
    org: &'a org::Org,
    settings: Settings<'_>,
) -> Element<'a, Message> {
    let open = match open {
        Open::Channel(open) => open,
        Open::Direct(open) => return direct::welcome(open, settings.is_compact),
    };
    if let Some(title) = open.thread(place) {
        let author = first.map(|first| {
            let person = org.person(first.sender_id);
            let name = person.map_or(&first.sender_full_name, |person| &person.full_name);
            (name.into(), settings.names.tone(first.sender_id, person))
        });
        let id = first.map(|first| first.sender_id).unwrap_or_default();
        let on_press = move |edges| Message::Profile { id, edges };
        return conversation::beginning(title.to_owned(), author, on_press);
    }
    let name = &open.stream.name;
    conversation::welcome(
        open.kind,
        settings.channels.color(open.stream),
        format!("Welcome to #{name}!"),
        format!("This is the start of the #{name} channel."),
    )
}

/// The kinds of rows in the message list. Each is part of the row's key, since
/// the ids of messages and channels can be equal.
#[derive(Clone, Copy)]
enum Row {
    Message = 0,
    Thread = 1,
    Day = 2,
    Welcome = 3,
    Problem = 4,
    Outgoing = 5,
    Newer = 6,
    New = 7,
    /// The topic heading above messages of an unrolled channel.
    Topic = 8,
    /// The topic heading above messages that are being sent.
    Heading = 9,
}

/// The key of the welcome row at the start of a chat. Tests use it to report
/// that row as visible.
#[cfg(test)]
pub const START: u64 = Row::Welcome as u64;

/// An entry in the message list.
#[derive(Clone, Copy)]
enum Event<'a> {
    Message(&'a message::Message),
    Thread(Thread<'a>),
    /// A message in the outbox. These come below all messages that arrived.
    Outgoing(&'a Outgoing),
}

impl<'a> Event<'a> {
    /// The message, or the first message of the thread. Their ids are ordered
    /// by time.
    fn message(self) -> &'a message::Message {
        match self {
            Self::Message(message) => message,
            Self::Thread(thread) => thread.first,
            Self::Outgoing(outgoing) => &outgoing.message,
        }
    }

    /// The topic of the message, or the one it is being sent to. That topic can
    /// have been renamed since the message was written.
    fn topic(self) -> &'a Name {
        match self {
            Self::Outgoing(outgoing) => outgoing
                .request
                .to
                .topic()
                .map_or(Name::UNNAMED, |it| &it.name),
            Self::Message(_) | Self::Thread(_) => &self.message().topic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::panes::sidebar::Shape;
    use canard_model::emoji::{Emoji, Kind};
    use canard_model::linkifier::Linkifier;
    use ui::content::text_editor::{self, Edit};
    use ui::interaction::Id;
    use ui::runtime::keyboard::key::Named;
    use ui::testing;

    use crate::panes::gallery::Bitmap;
    use crate::panes::{channel, name};

    /// A channel of the fake server.
    const GENERAL: i64 = 2;

    /// Apply a message, and then every message that its tasks produce.
    async fn finish(chat: &mut State, client: &Client, message: Message) {
        let mut messages = vec![message];
        while let Some(message) = messages.pop() {
            let pane = chat.pane();
            let task = chat
                .update(message, client, Some(&Base::Channel(GENERAL)), pane)
                .task;
            messages.extend(testing::finish(task).await);
        }
    }

    fn typed(text: &str) -> Message {
        let paste = Edit::Paste(std::sync::Arc::new(text.to_owned()));
        Message::Composer(composer::Message::Typed(text_editor::Action::Edit(paste)))
    }

    /// What Enter does in this topic.
    fn submit(topic: &str) -> Message {
        let place = Place::topic(GENERAL, topic);
        Message::Composer(composer::Message::Submit(place))
    }

    /// The conversation that the composer writes to.
    fn current(chat: &State) -> Place {
        chat.place_in(chat.pane(), &Base::Channel(GENERAL))
    }

    /// Load the channel, with this topic as its own chat.
    async fn enter(chat: &mut State, client: &Client, home: &str) {
        let loaded = chat.set_home(&Base::Channel(GENERAL), Some(&home.into()), client);
        for message in testing::finish(loaded).await {
            finish(chat, client, message).await;
        }
    }

    fn update(chat: &mut State, message: Message) {
        let _ = chat.update(
            message,
            &fixture::nowhere(),
            Some(&Base::Channel(GENERAL)),
            chat.pane(),
        );
    }

    fn text(chat: &State) -> String {
        chat.composer
            .draft(&current(chat))
            .text
            .text()
            .trim()
            .into()
    }

    fn spot(place: &Place) -> Spot {
        let place = place.clone();
        Spot {
            place,
            pane: Pane::Main,
        }
    }

    /// A channel whose only topic is "boats", with message 1 by another user.
    fn chat() -> State {
        let mut chat = State::new("https://harbor.example");
        chat.home = Some("boats".into());
        chat.insert_message(message::Message {
            stream_id: Some(GENERAL),
            ..fixture::message(1, 2, "boats", 100, "A leak")
        });
        chat
    }

    fn reply() -> Message {
        Message::StartReply(Reply {
            message_id: 1,
            sender: "Imke".into(),
            content: "A leak".into(),
            ..Default::default()
        })
    }

    fn renamed(to: Topic) -> Relocation {
        Relocation {
            ids: vec![0, 1],
            from: Topic::new(GENERAL, "boats"),
            to,
            is_whole: true,
            is_unsubscribed: false,
        }
    }

    /// The answer to a request for the messages of a place.
    async fn loaded(client: &Client, place: Place) -> Message {
        let page = history::load(client.clone(), place.clone()).await;
        Message::HistoryLoaded { place, page }
    }

    /// How many messages with this text the server has.
    async fn count(client: &Client, words: &str) -> usize {
        use canard_client::api::message;
        let narrow = message::channel_narrow(GENERAL);
        let page = message::get(client, message::Range::newest(&narrow, 50)).await;
        let messages = page.unwrap().messages;
        messages.iter().filter(|it| it.content == words).count()
    }

    #[tokio::test]
    async fn what_is_written_in_the_chat_goes_to_the_topic_without_a_name() {
        let (_server, client) = fixture::server().await;
        let mut chat = State::new("https://harbor.example");
        enter(&mut chat, &client, "").await;
        finish(&mut chat, &client, typed("a **new** one")).await;
        let place = current(&chat);
        assert_eq!(place, Place::topic(GENERAL, ""));
        finish(&mut chat, &client, submit("")).await;
        assert!(text(&chat).is_empty());
        assert_eq!(chat.outbox.shown_in(&place).count(), 1);
        let newest = api::message::newest_of_topic(&client, GENERAL, "").await;
        assert_eq!(newest.unwrap().unwrap().content, "a **new** one");

        // The app receives its own message through the event queue.
        let reload = loaded(&client, place.clone()).await;
        finish(&mut chat, &client, reload).await;
        assert_eq!(chat.outbox.shown_in(&place).count(), 0);
        let sent = chat.shown(&place).last().unwrap().clone();
        assert_eq!(sent.content, "a **new** one");

        let reaction = Message::Reactions(reactions::Message::Add {
            message_id: sent.id,
            emoji: tada(),
        });
        finish(&mut chat, &client, reaction).await;
        let reload = loaded(&client, place).await;
        finish(&mut chat, &client, reload).await;
        let sent = chat.history.message(sent.id).unwrap();
        assert_eq!(sent.reactions[0].emoji_name, "tada");
    }

    #[tokio::test]
    async fn an_unrolled_channel_shows_no_gaps_and_loads_what_came_before() {
        let (_server, client) = fixture::server().await;
        let first = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        for index in 0..60 {
            let topic = ["", "tea"][index % 2];
            let words = format!("line {index}");
            api::message::send(&client, GENERAL, topic, &words)
                .await
                .unwrap();
        }
        let first = first.unwrap();
        let whole = Place::channel(GENERAL);
        let base = Base::Channel(GENERAL);
        let mut chat = State::new("https://harbor.example");
        // Messages of an old thread are loaded already.
        let boats = loaded(&client, Place::topic(GENERAL, "boats")).await;
        finish(&mut chat, &client, boats).await;
        chat.unroll(Some(Some(Name::UNNAMED)));
        assert_eq!(
            chat.shown(&whole).count(),
            0,
            "it is not known what is between"
        );
        let load = chat.set_home(&base, None, &client);
        for message in testing::finish(load).await {
            finish(&mut chat, &client, message).await;
        }
        let has_first = |chat: &State| chat.shown(&whole).any(|it| it.id == first);
        assert_eq!(chat.shown(&whole).count(), 50);
        assert!(!has_first(&chat));
        finish(&mut chat, &client, Message::Near(Part::Older)).await;
        assert!(has_first(&chat));
        let ids: Vec<i64> = chat.shown(&whole).map(|it| it.id).collect();
        assert!(ids.is_sorted());

        // Jumping to a message shows it among the messages of all topics.
        let mut chat = State::new("https://harbor.example");
        chat.unroll(Some(Some(Name::UNNAMED)));
        let went = chat.go_to(spot(&whole), first, &client);
        for message in testing::finish(went).await {
            finish(&mut chat, &client, message).await;
        }
        assert!(has_first(&chat));
        assert!(chat.shown(&whole).any(|it| it.topic.as_str() == "tea"));
        finish(&mut chat, &client, Message::Near(Part::Newer)).await;
        assert!(chat.shown(&whole).any(|it| it.content == "line 59"));
    }

    #[tokio::test]
    async fn what_is_written_in_a_thread_goes_there_and_nowhere_else() {
        let (_server, client) = fixture::server().await;
        for pane in [Pane::Main, Pane::Beside] {
            let mut chat = chat();
            chat.home = Some(Name::default());
            let _ = chat.narrow(GENERAL, "boats".into(), pane, &fixture::nowhere());
            finish(&mut chat, &client, typed("ahoy")).await;
            // Enter that was meant for the chat does nothing here.
            finish(&mut chat, &client, submit("")).await;
            assert_eq!(text(&chat), "ahoy");
            finish(&mut chat, &client, submit("boats")).await;
            let newest = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            assert_eq!(newest.unwrap().unwrap().content, "ahoy");
        }
        assert_eq!(count(&client, "ahoy").await, 2);
    }

    #[tokio::test]
    async fn a_message_that_was_not_sent_keeps_everything_and_is_sent_once() {
        let (server, client) = fixture::server().await;
        let mut chat = chat();
        let place = current(&chat);
        for (condition, words) in [("fail", "refused"), ("lost", "unanswered")] {
            server.set("sends", condition).unwrap();
            finish(&mut chat, &client, reply()).await;
            finish(&mut chat, &client, typed(words)).await;
            finish(&mut chat, &client, submit("boats")).await;
            let failed = chat.outbox.shown_in(&place).next().unwrap();
            assert!(matches!(failed.progress, outbox::Progress::Failed(_)));
            assert_eq!(failed.draft.text.text().trim(), words);
            assert!(failed.draft.reply.is_some());
            let (id, content) = (failed.id, failed.request.content.clone());
            server.set("sends", "ok").unwrap();
            finish(&mut chat, &client, Message::Retry(id)).await;
            assert_eq!(count(&client, &content).await, 1, "{words}");
            let arrived = chat.outbox.shown_in(&place).next().unwrap();
            let outbox::Progress::Arrived(message_id) = arrived.progress else {
                panic!("it arrives");
            };
            chat.delete_messages(&[message_id]);
        }
    }

    #[tokio::test]
    async fn an_unsaved_edit_is_not_dropped_for_something_else() {
        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        let other = api::message::send(&client, GENERAL, "boats", "another").await;
        let other = fixture::message(other.unwrap(), 2, "boats", 200, "another");
        chat.insert_message(message::Message {
            stream_id: Some(GENERAL),
            ..other.clone()
        });
        let edited = |chat: &State| {
            let text = chat.composer.text(&current(chat)).text();
            text.trim().to_owned()
        };
        // An edit without changes can be replaced.
        let _ = chat.edit(other.id, Pane::Main, &Base::Channel(GENERAL));
        assert_eq!(edited(&chat), "another");
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        finish(&mut chat, &client, typed(", all")).await;

        finish(&mut chat, &client, reply()).await;
        assert_eq!(edited(&chat), "ahoy, all");
        for id in [other.id, id] {
            let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
            assert_eq!(edited(&chat), "ahoy, all");
        }
        finish(&mut chat, &client, save()).await;
        assert_eq!(count(&client, "ahoy, all").await, 1);
        finish(&mut chat, &client, reply()).await;
        assert!(chat.composer.draft(&current(&chat)).reply.is_some());
    }

    #[test]
    fn an_action_for_a_topic_that_is_closed_leaves_the_channel_alone() {
        use composer::Command;

        let boats = Place::topic(GENERAL, "boats");
        let submit = composer::Message::Submit(boats.clone());
        let cut = composer::Message::Command {
            place: boats,
            command: Command::Cut,
        };
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        // Another thread can be open by then.
        for next in [None, Some("lunch")] {
            let mut chat = chat();
            chat.home = Some(Name::default());
            update(&mut chat, typed("a draft"));
            let all = text_editor::Action::SelectAll;
            update(&mut chat, Message::Composer(composer::Message::Typed(all)));
            update(&mut chat, Message::SelectTopic("boats".into()));
            chat.close_beside();
            if let Some(topic) = next {
                update(&mut chat, Message::SelectTopic(topic.into()));
                update(&mut chat, typed("another"));
            }
            for message in [
                submit.clone(),
                cut.clone(),
                composer::Message::Typed(text_editor::Action::Edit(Edit::Insert('x'))),
            ] {
                if next.is_some() && matches!(message, composer::Message::Typed(_)) {
                    continue;
                }
                let message = Message::Composer(message);
                let _ = chat.update(
                    message,
                    &client,
                    Some(&Base::Channel(GENERAL)),
                    Pane::Beside,
                );
            }
            let channel = chat.composer.text(&Place::topic(GENERAL, "")).text();
            assert_eq!(channel.trim(), "a draft");
            if next.is_some() {
                assert_eq!(text(&chat), "another");
            }
            assert_eq!(chat.outbox.topics().count(), 0);
        }
    }

    /// A channel with a draft, where a message is being edited.
    async fn editing(client: &Client) -> (State, i64) {
        let id = api::message::send(client, GENERAL, "boats", "ahoy").await;
        let id = id.unwrap();
        let mut chat = chat();
        enter(&mut chat, client, "boats").await;
        finish(&mut chat, client, typed("a draft")).await;
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        (chat, id)
    }

    /// The text in the visible composer.
    fn in_sight(chat: &State) -> String {
        let text = chat.composer.text(&current(chat)).text();
        text.trim().to_owned()
    }

    fn save() -> Message {
        Message::Composer(composer::Message::SaveEdit)
    }

    #[tokio::test]
    async fn an_enter_too_many_after_an_edit_does_not_send_the_draft() {
        let (_server, client) = fixture::server().await;
        for is_changed in [true, false] {
            let (mut chat, id) = editing(&client).await;
            if is_changed {
                finish(&mut chat, &client, typed("!")).await;
            }
            finish(&mut chat, &client, save()).await;
            assert!(!chat.composer.is_editing(&current(&chat)));
            for _ in 0..3 {
                finish(&mut chat, &client, submit("boats")).await;
            }
            assert_eq!(text(&chat), "a draft");
            assert_eq!(count(&client, "a draft").await, 0);

            // Enter sends the draft once the user has typed again.
            finish(&mut chat, &client, typed(" of mine")).await;
            finish(&mut chat, &client, submit("boats")).await;
            assert_eq!(count(&client, "a draft of mine").await, 1);
            api::message::delete(&client, id).await.unwrap();
            let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let own = own.unwrap().unwrap().id;
            api::message::delete(&client, own).await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_draft_can_be_sent_a_moment_after_an_edit() {
        let (_server, client) = fixture::server().await;
        let (mut chat, _) = editing(&client).await;
        finish(&mut chat, &client, save()).await;
        tokio::time::sleep(Duration::from_millis(700)).await;
        finish(&mut chat, &client, submit("boats")).await;
        assert_eq!(count(&client, "a draft").await, 1);
    }

    #[tokio::test]
    async fn an_edit_of_a_deleted_message_is_not_sent_as_a_new_one() {
        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        finish(&mut chat, &client, typed(", all")).await;
        chat.delete_messages(&[id]);
        let place = current(&chat);
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all");
        finish(&mut chat, &client, typed(" of you")).await;
        finish(&mut chat, &client, save()).await;
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all of you");
        finish(
            &mut chat,
            &client,
            Message::Composer(composer::Message::CancelEdit),
        )
        .await;
        assert_eq!(chat.composer.text(&place).text().trim(), "a draft");
        assert_eq!(count(&client, "ahoy, all of you").await, 0);
    }

    #[tokio::test]
    async fn an_edit_goes_along_when_its_topic_goes_to_another_channel() {
        const HELP: i64 = 6;

        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        finish(&mut chat, &client, typed(", all")).await;
        chat.relocate(
            &moved(vec![id], Topic::new(HELP, "boats")),
            Some(&Base::Channel(GENERAL)),
        );
        let place = Place::topic(HELP, "boats");
        assert!(chat.composer.is_editing(&place));
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all");
    }

    #[tokio::test]
    async fn the_response_to_a_cancelled_edit_does_not_end_the_next_edit() {
        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        finish(&mut chat, &client, typed("!")).await;
        let saved = chat.update(save(), &client, Some(&Base::Channel(GENERAL)), Pane::Main);
        let late = testing::finish(saved.task).await;
        update(&mut chat, Message::Composer(composer::Message::CancelEdit));
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        finish(&mut chat, &client, typed(", all")).await;
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let saved = chat.update(save(), &nowhere, Some(&Base::Channel(GENERAL)), Pane::Main);
        for answer in late.into_iter().chain(testing::finish(saved.task).await) {
            finish(&mut chat, &client, answer).await;
            assert!(chat.composer.is_editing(&current(&chat)));
        }
        assert_eq!(in_sight(&chat), "ahoy, all", "it was not saved");
    }

    #[tokio::test]
    async fn what_is_typed_while_an_edit_is_saved_is_not_lost() {
        let (_server, client) = fixture::server().await;
        let (mut chat, _) = editing(&client).await;
        finish(&mut chat, &client, typed(", all")).await;
        let saved = chat.update(save(), &client, Some(&Base::Channel(GENERAL)), Pane::Main);
        finish(&mut chat, &client, typed(" of you")).await;
        for answer in testing::finish(saved.task).await {
            finish(&mut chat, &client, answer).await;
        }
        assert_eq!(count(&client, "ahoy, all").await, 1);
        assert_eq!(in_sight(&chat), "ahoy, all of you");
        finish(&mut chat, &client, save()).await;
        assert_eq!(count(&client, "ahoy, all of you").await, 1);
        assert_eq!(in_sight(&chat), "a draft");
    }

    #[tokio::test]
    async fn two_edits_that_come_together_are_finished_one_after_the_other() {
        let (_server, client) = fixture::server().await;
        for open in ["boats", "ships"] {
            let mut chat = chat();
            let mut ids = Vec::new();
            for topic in ["boats", "ships"] {
                let id = api::message::send(&client, GENERAL, topic, topic).await;
                ids.push(id.unwrap());
            }
            for topic in ["boats", "ships"] {
                let loaded = loaded(&client, Place::topic(GENERAL, topic)).await;
                finish(&mut chat, &client, loaded).await;
            }
            let other = if open == "boats" { "ships" } else { "boats" };
            for topic in [other, open] {
                let _ = chat.narrow(GENERAL, topic.into(), Pane::Main, &fixture::nowhere());
                let index = usize::from(topic == "ships");
                let _ = chat.edit(ids[index], Pane::Main, &Base::Channel(GENERAL));
                update(&mut chat, typed("!"));
            }
            let to = Topic::new(GENERAL, "ships");
            chat.relocate(&moved(vec![ids[0]], to), Some(&Base::Channel(GENERAL)));
            // The visible edit stays in the composer.
            assert_eq!(in_sight(&chat), format!("{open}!"));
            finish(&mut chat, &client, save()).await;
            assert_eq!(in_sight(&chat), format!("{other}!"));
            finish(&mut chat, &client, save()).await;
            assert!(!chat.composer.is_editing(&current(&chat)));
            for id in ids {
                api::message::delete(&client, id).await.unwrap();
            }
        }
    }

    #[tokio::test]
    async fn a_message_that_may_have_arrived_is_looked_for_before_it_is_changed() {
        for outcome in ["lost", "unknown"] {
            let (server, client) = fixture::server().await;
            server.set("sends", "lost").unwrap();
            let mut chat = chat();
            finish(&mut chat, &client, typed("ahoy")).await;
            finish(&mut chat, &client, submit("boats")).await;
            let place = current(&chat);
            let id = chat.outbox.shown_in(&place).next().unwrap().id;
            if outcome == "unknown" {
                // The server can't be reached, so the message stays in the
                // outbox.
                let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
                finish(&mut chat, &nowhere, Message::Edit(id)).await;
                assert_eq!(text(&chat), "");
                assert!(matches!(
                    &chat.outbox.get(id).unwrap().progress,
                    outbox::Progress::Failed(reason)
                        if reason == "Couldn't check if this was sent. Check your connection."
                ));
                // The text goes back into the composer once the server answers.
                assert!(chat.outbox.uncertain().next().is_some());
                continue;
            }
            finish(&mut chat, &client, Message::Edit(id)).await;
            assert_eq!(text(&chat), "", "it did arrive");
            assert_eq!(count(&client, "ahoy").await, 1);
            // A message that did not arrive goes back into the composer.
            let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let own = own.unwrap().unwrap().id;
            server.set("sends", "lost").unwrap();
            finish(&mut chat, &client, typed("again")).await;
            finish(&mut chat, &client, submit("boats")).await;
            let new = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let new = new.unwrap().unwrap().id;
            assert!(new > own);
            api::message::delete(&client, new).await.unwrap();
            let mut failed = chat.outbox.shown_in(&place).filter(|it| it.is_failed());
            let id = failed.next().unwrap().id;
            drop(failed);
            finish(&mut chat, &client, Message::Edit(id)).await;
            assert_eq!(text(&chat), "again");
            assert!(chat.outbox.get(id).is_none());
        }
    }

    #[tokio::test]
    async fn a_message_can_be_changed_at_once_while_there_is_no_connection() {
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut chat = chat();
        chat.learn_newest(1);
        finish(&mut chat, &nowhere, typed("ahoy")).await;
        finish(&mut chat, &nowhere, submit("boats")).await;
        assert_eq!(text(&chat), "");
        finish(&mut chat, &nowhere, Message::Edit(0)).await;
        assert_eq!(text(&chat), "ahoy");
    }

    #[tokio::test]
    async fn two_messages_with_the_same_text_are_not_mixed_up() {
        // The last message did not arrive, or both did.
        for (topics, is_whole) in [
            (["boats", "lunch"], false),
            (["boats", "boats"], false),
            (["boats", "boats"], true),
        ] {
            let (server, client) = fixture::server().await;
            let mut chat = chat();
            let newest = api::message::newest_sent(&client).await.unwrap();
            chat.learn_newest(newest.unwrap());
            let mut arrived = Vec::new();
            for topic in topics {
                server.set("sends", "lost").unwrap();
                let _ = chat.narrow(GENERAL, topic.into(), Pane::Main, &fixture::nowhere());
                finish(&mut chat, &client, typed("ok")).await;
                finish(&mut chat, &client, submit(topic)).await;
                let own = api::message::newest_sent(&client).await;
                arrived.extend(own.unwrap());
            }
            if !is_whole {
                let last = arrived.pop().unwrap();
                api::message::delete(&client, last).await.unwrap();
            }
            for message in
                testing::finish(chat.catch_up(&client, Some(&Base::Channel(GENERAL)))).await
            {
                finish(&mut chat, &client, message).await;
            }
            assert_eq!(chat.outbox.arrived(), &arrived.into_iter().collect());
            let failed: Vec<_> = chat.outbox.uncertain().map(|(id, _)| id).collect();
            assert_eq!(failed, if is_whole { vec![] } else { vec![1] });
            for id in failed {
                finish(&mut chat, &client, Message::Retry(id)).await;
            }
            assert_eq!(count(&client, "ok").await, 2);
        }
    }

    #[tokio::test]
    async fn an_older_message_with_the_same_text_is_not_taken_for_a_lost_one() {
        const HELP: i64 = 6;

        let (server, client) = fixture::server().await;
        let mut chat = chat();
        // Sent on another device, in a channel the app has not loaded yet.
        api::message::send(&client, HELP, "boats", "ok")
            .await
            .unwrap();
        server.set("sends", "lost").unwrap();
        finish(&mut chat, &client, typed("ok")).await;
        finish(&mut chat, &client, submit("boats")).await;
        // Delete it, as if it had not arrived.
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        api::message::delete(&client, own).await.unwrap();
        let place = current(&chat);
        let id = chat.outbox.shown_in(&place).next().unwrap().id;
        finish(&mut chat, &client, Message::Retry(id)).await;
        assert_eq!(count(&client, "ok").await, 1);
    }

    #[tokio::test]
    async fn a_response_about_an_earlier_disconnect_is_not_used_for_the_next() {
        let (_server, client) = fixture::server().await;
        let mut chat = chat();
        let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        let id = id.unwrap();
        let loaded = loaded(&client, Place::topic(GENERAL, "boats")).await;
        finish(&mut chat, &client, loaded).await;
        let _ = chat.narrow(GENERAL, "boats".into(), Pane::Main, &fixture::nowhere());
        update(&mut chat, typed("an answer"));
        let first =
            testing::finish(chat.resume(&client, Some(&Base::Channel(GENERAL)), vec![GENERAL]))
                .await;
        api::message::rename_topic(&client, id, "ships")
            .await
            .unwrap();
        let second =
            testing::finish(chat.resume(&client, Some(&Base::Channel(GENERAL)), vec![GENERAL]))
                .await;
        let mut found = Vec::new();
        for answer in first.into_iter().chain(second) {
            let action = chat.update(answer, &client, Some(&Base::Channel(GENERAL)), Pane::Main);
            if let Some(Instruction::Located { relocations, .. }) = action.instruction {
                found.extend(relocations.into_iter().map(|it| it.to.name));
            }
        }
        assert_eq!(found, ["ships".into()]);
    }

    #[tokio::test]
    async fn a_topic_that_is_renamed_into_another_shows_both() {
        for is_answered in [true, false] {
            let (_server, client) = fixture::server().await;
            for topic in ["ships", "boats"] {
                let id = api::message::send(&client, GENERAL, topic, topic).await;
                id.unwrap();
            }
            let mut chat = State::new("https://harbor.example");
            let narrowed = chat.narrow(GENERAL, "boats".into(), Pane::Main, &client);
            // The answer can also arrive after the topic was renamed.
            let mut answers = testing::finish(narrowed).await;
            if is_answered {
                for answer in std::mem::take(&mut answers) {
                    finish(&mut chat, &client, answer).await;
                }
            }
            let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let id = own.unwrap().unwrap().id;
            api::message::rename_topic(&client, id, "ships")
                .await
                .unwrap();
            let to = Topic::new(GENERAL, "ships");
            chat.relocate(&moved(vec![id], to), Some(&Base::Channel(GENERAL)));
            let loaded = chat.refresh(&client, Some(&Base::Channel(GENERAL)));
            answers.extend(testing::finish(loaded).await);
            for answer in answers {
                finish(&mut chat, &client, answer).await;
            }
            let ships = Place::topic(GENERAL, "ships");
            assert_eq!(current(&chat), ships);
            let messages = chat.messages(&Base::Channel(GENERAL)).iter();
            let shown = messages.filter(|it| ships.shows(it)).map(|it| &*it.content);
            assert_eq!(
                shown.collect::<Vec<_>>(),
                ["ships", "boats"],
                "{is_answered}"
            );
            assert!(matches!(
                chat.history.load(&ships),
                Some(Load::Ready { .. })
            ));
        }
    }

    /// A move of the whole topic.
    fn moved(ids: Vec<i64>, to: Topic) -> Relocation {
        Relocation {
            ids,
            from: Topic::new(GENERAL, "boats"),
            to,
            is_whole: true,
            is_unsubscribed: false,
        }
    }

    #[tokio::test]
    async fn a_message_that_is_being_sent_follows_its_renamed_topic() {
        const HELP: i64 = 6;

        for (to, channel) in [("ships", GENERAL), ("ships", HELP)] {
            let (server, client) = fixture::server().await;
            server.set("sends", "fail").unwrap();
            let mut chat = chat();
            finish(&mut chat, &client, typed("ahoy")).await;
            let sent = chat.update(
                submit("boats"),
                &client,
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
            let answers = testing::finish(sent.task).await;
            chat.relocate(
                &moved(vec![1], Topic::new(channel, to)),
                Some(&Base::Channel(GENERAL)),
            );
            for answer in answers {
                finish(&mut chat, &client, answer).await;
            }
            let place = Place::topic(channel, to);
            let failed = chat.outbox.shown_in(&place).next().unwrap();
            assert!(failed.is_failed());
            let id = failed.id;
            server.set("sends", "ok").unwrap();
            finish(&mut chat, &client, Message::Retry(id)).await;
            let newest = api::message::newest_of_topic(&client, channel, to).await;
            assert_eq!(newest.unwrap().unwrap().content, "ahoy");
            assert_eq!(
                count(&client, "ahoy").await,
                usize::from(channel == GENERAL)
            );
        }
    }

    #[tokio::test]
    async fn a_message_that_may_have_arrived_is_looked_for_under_every_name_of_its_topic() {
        for is_moved in [true, false] {
            let (server, client) = fixture::server().await;
            server.set("sends", "lost").unwrap();
            let mut chat = chat();
            finish(&mut chat, &client, typed("ahoy")).await;
            let sent = chat.update(
                submit("boats"),
                &client,
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
            let answers = testing::finish(sent.task).await;
            if is_moved {
                // The topic is renamed before this, or after it.
                let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
                let id = own.unwrap().unwrap().id;
                api::message::rename_topic(&client, id, "ships")
                    .await
                    .unwrap();
            }
            chat.relocate(
                &moved(vec![1], Topic::new(GENERAL, "ships")),
                Some(&Base::Channel(GENERAL)),
            );
            for answer in answers {
                finish(&mut chat, &client, answer).await;
            }
            let ships = Place::topic(GENERAL, "ships");
            let id = chat.outbox.shown_in(&ships).next().unwrap().id;
            server.set("sends", "ok").unwrap();
            finish(&mut chat, &client, Message::Retry(id)).await;
            assert_eq!(count(&client, "ahoy").await, 1, "{is_moved}");
        }
    }

    #[tokio::test]
    async fn a_message_that_failed_goes_back_to_the_composer() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = chat();
        finish(&mut chat, &client, typed("ahoy")).await;
        finish(&mut chat, &client, submit("boats")).await;
        assert!(text(&chat).is_empty());
        let place = current(&chat);
        let id = chat.outbox.shown_in(&place).next().unwrap().id;
        finish(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "ahoy");
        assert_eq!(chat.outbox.shown_in(&place).count(), 0);
    }

    #[tokio::test]
    async fn a_message_that_failed_waits_while_another_is_written() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = chat();
        let place = current(&chat);
        finish(&mut chat, &client, reply()).await;
        finish(&mut chat, &client, typed("first")).await;
        finish(&mut chat, &client, submit("boats")).await;
        let id = chat.outbox.shown_in(&place).next().unwrap().id;

        // A reply to another message.
        let other = Message::StartReply(Reply {
            message_id: 2,
            sender: "Teo".into(),
            content: "Soup".into(),
            ..Default::default()
        });
        finish(&mut chat, &client, other).await;
        finish(&mut chat, &client, typed("second")).await;
        finish(&mut chat, &client, Message::Edit(id)).await;
        let answered = |chat: &State| {
            let draft = chat.composer.draft(&current(chat));
            draft.reply.as_ref().map(|it| it.message_id)
        };
        assert_eq!(text(&chat), "second");
        assert_eq!(answered(&chat), Some(2));
        assert_eq!(chat.outbox.shown_in(&place).count(), 1);

        // Once that reply is sent, the first message can be edited, with its
        // quote.
        finish(&mut chat, &client, submit("boats")).await;
        finish(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "first");
        assert_eq!(answered(&chat), Some(1));
    }

    #[tokio::test]
    async fn an_unanswered_message_is_found_when_the_connection_is_back() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let mut chat = chat();
        finish(&mut chat, &client, typed("ahoy")).await;
        finish(&mut chat, &client, submit("boats")).await;
        let place = current(&chat);
        for message in
            testing::finish(chat.resume(&client, Some(&Base::Channel(GENERAL)), Vec::new())).await
        {
            finish(&mut chat, &client, message).await;
        }
        assert_eq!(chat.outbox.shown_in(&place).count(), 0);
        assert_eq!(count(&client, "ahoy").await, 1);
        assert!(
            chat.history
                .messages(&Base::Channel(GENERAL))
                .iter()
                .any(|it| it.content == "ahoy")
        );
    }

    /// A chat with message 2, and a thread with message 1.
    fn with_thread() -> State {
        let mut chat = chat();
        chat.home = Some(Name::default());
        chat.insert_message(message::Message {
            stream_id: Some(GENERAL),
            ..fixture::message(2, 2, "", 200, "Lunch?")
        });
        chat
    }

    /// Reply to the message in the chat.
    fn answer() -> Message {
        Message::StartReply(Reply {
            message_id: 2,
            sender: "Imke".into(),
            content: "Lunch?".into(),
            ..Default::default()
        })
    }

    #[test]
    fn each_chat_and_thread_has_a_draft_of_its_own() {
        const HELP: i64 = 6;
        let mut chat = with_thread();
        update(&mut chat, typed("for the chat"));
        update(&mut chat, answer());
        update(&mut chat, Message::SelectTopic("boats".into()));
        assert!(text(&chat).is_empty());
        assert!(chat.composer.draft(&current(&chat)).reply.is_none());
        update(&mut chat, typed("for the thread"));
        // Another channel can have a chat and a thread with the same names.
        chat.leave();
        chat.home = Some(Name::default());
        for topic in [None, Some("boats".into())] {
            chat.selected_topic = topic;
            let place = chat.place_in(Pane::Main, &Base::Channel(HELP));
            assert!(chat.composer.draft(&place).is_empty());
        }
        chat.selected_topic = None;
        assert_eq!(text(&chat), "for the chat");
        assert!(chat.composer.draft(&current(&chat)).reply.is_some());
        update(&mut chat, Message::SelectTopic("boats".into()));
        assert_eq!(text(&chat), "for the thread");
    }

    #[test]
    fn each_of_two_conversations_has_its_own_draft_and_reply() {
        let mut chat = with_thread();
        update(&mut chat, Message::SelectTopic("boats".into()));
        let main = |chat: &mut State, message| {
            let _ = chat.update(
                message,
                &fixture::nowhere(),
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
        };
        let written = |chat: &State, pane| {
            let draft = chat
                .composer
                .draft(&chat.place_in(pane, &Base::Channel(GENERAL)));
            (draft.text.text().trim().to_owned(), draft.reply.is_some())
        };
        main(&mut chat, typed("to all"));
        // A reply is written in the conversation of the message.
        main(&mut chat, reply());
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), false));
        main(&mut chat, answer());
        update(&mut chat, typed("to the thread"));
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), true));
        assert_eq!(
            written(&chat, Pane::Beside),
            ("to the thread".into(), false)
        );

        // The emoji picker opens only in the pane where it was requested.
        let toggle = || Message::Reactions(reactions::Message::TogglePicker(1));
        let emoji = fixture::emoji();
        let is_open =
            |chat: &State, pane| chat.reactions.picker(1, pane, &emoji, |it| it).is_some();
        main(&mut chat, toggle());
        assert!(is_open(&chat, Pane::Main) && !is_open(&chat, Pane::Beside));
        update(&mut chat, toggle());
        assert!(!is_open(&chat, Pane::Main) && is_open(&chat, Pane::Beside));

        // Each pane has its own button to the latest message.
        main(&mut chat, Message::Detached(true));
        assert!(chat.reading.is_far(Pane::Main) && !chat.reading.is_far(Pane::Beside));

        update(&mut chat, Message::Composer(composer::Message::Leave));
        assert_eq!(current(&chat), Place::topic(GENERAL, ""));
        assert!(chat.reading.is_far(Pane::Main));
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), true));
    }

    #[tokio::test]
    async fn a_message_to_a_thread_beside_the_chat_shows_only_there() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = with_thread();
        finish(&mut chat, &client, Message::SelectTopic("boats".into())).await;
        finish(&mut chat, &client, typed("ahoy")).await;
        finish(&mut chat, &client, submit("boats")).await;
        let [main, beside] =
            [Pane::Main, Pane::Beside].map(|pane| chat.place_in(pane, &Base::Channel(GENERAL)));
        assert_eq!(chat.outbox.shown_in(&main).count(), 0);
        let id = chat.outbox.shown_in(&beside).next().unwrap().id;
        // The composer of the chat does not take it either.
        let _ = chat.update(
            Message::Edit(id),
            &client,
            Some(&Base::Channel(GENERAL)),
            Pane::Main,
        );
        assert!(chat.composer.draft(&main).is_empty());
        finish(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "ahoy");
    }

    #[test]
    fn an_upload_ends_in_the_draft_it_was_started_from() {
        let mut chat = with_thread();
        let boats = Place::topic(GENERAL, "boats");
        // The user goes to the chat before the picture is read.
        let pasted = Message::Composer(composer::Message::ImagePasted {
            place: boats.clone(),
            image: testing::bitmap(),
        });
        update(&mut chat, pasted);
        assert!(chat.composer.draft(&current(&chat)).attachments.is_empty());
        let uploaded = Message::Composer(composer::Message::UploadCompleted {
            id: chat.composer.draft(&boats).attachments[0].id,
            result: Ok(composer::Uploaded {
                url: "/user_uploads/2/a.png".into(),
                thumbnail: Bitmap::small(::image::DynamicImage::new_rgb8(1, 1)),
            }),
        });
        update(&mut chat, uploaded);
        assert!(chat.composer.draft(&boats).attachments[0].is_ready());
    }

    #[test]
    fn a_pasted_picture_opens_with_its_draft_before_upload_and_after_restart() {
        let mut chat = chat();
        let place = current(&chat);
        update(&mut chat, typed("Still writing"));
        for (width, height) in [(3, 2), (5, 9)] {
            let image = ui::runtime::clipboard::Image {
                size: (width, height).into(),
                rgba: vec![255; (width * height * 4) as usize].into(),
            };
            let pasted = composer::Message::ImagePasted {
                place: place.clone(),
                image,
            };
            update(&mut chat, Message::Composer(pasted));
        }
        let open = |chat: &mut State, id| {
            chat.update(
                Message::Composer(composer::Message::PreviewAttachment(id)),
                &fixture::nowhere(),
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            )
            .instruction
        };
        for restored in [false, true] {
            if restored {
                let saved = chat.composer.written().collect();
                chat.composer = composer::State::default();
                chat.composer.restore(saved, Vec::new());
            }
            let id = chat.composer.draft(&place).attachments[1].id;
            let Some(Instruction::Pictures(gallery::Message::Preview { selected, .. })) =
                open(&mut chat, id)
            else {
                panic!("the picture should open locally");
            };
            let first = selected.neighbour(gallery::Direction::Previous).unwrap();
            assert!(selected.neighbour(gallery::Direction::Next).is_none());
            assert_eq!(first.current().pixels, (3, 2));
            assert_eq!(selected.current().pixels, (5, 9));
            let draft = chat.composer.draft(&place);
            assert_eq!(draft.attachments.len(), 2);
            assert_eq!(draft.attachments[1].handle, selected.current().handle);
            assert_eq!(text(&chat), "Still writing");
        }
        let id = chat.composer.draft(&place).attachments[1].id;
        update(
            &mut chat,
            Message::Composer(composer::Message::RemoveAttachment(id)),
        );
        assert!(open(&mut chat, id).is_none());
    }

    #[test]
    fn a_picture_that_failed_stays_when_the_text_is_sent() {
        let mut chat = chat();
        let place = current(&chat);
        let pasted = Message::Composer(composer::Message::ImagePasted {
            place: place.clone(),
            image: testing::bitmap(),
        });
        update(&mut chat, pasted);
        let failed = Message::Composer(composer::Message::UploadCompleted {
            id: chat.composer.draft(&place).attachments[0].id,
            result: Err(fixture::lost().into()),
        });
        update(&mut chat, failed);
        update(&mut chat, typed("ahoy"));
        let _ = chat.update(
            submit("boats"),
            &fixture::nowhere(),
            Some(&Base::Channel(GENERAL)),
            chat.pane(),
        );
        assert!(text(&chat).is_empty());
        assert_eq!(chat.composer.draft(&place).attachments.len(), 1);
    }

    #[test]
    fn an_answer_to_a_deleted_message_keeps_its_text() {
        let mut chat = chat();
        update(&mut chat, reply());
        update(&mut chat, typed("Fixed"));
        chat.delete_messages(&[1]);
        assert_eq!(text(&chat), "Fixed");
        assert!(chat.composer.draft(&current(&chat)).reply.is_none());
    }

    #[test]
    fn the_open_thread_and_its_draft_take_the_new_name() {
        for pane in [Pane::Main, Pane::Beside] {
            take_the_new_name(pane);
        }
    }

    fn take_the_new_name(pane: Pane) {
        let mut chat = with_thread();
        let _ = chat.narrow(GENERAL, "boats".into(), pane, &fixture::nowhere());
        update(&mut chat, reply());
        update(&mut chat, typed("Fixed"));
        chat.relocate(
            &renamed(Topic::new(GENERAL, "leaks")),
            Some(&Base::Channel(GENERAL)),
        );
        assert_eq!(chat.topic(pane), Some(&"leaks".into()));
        assert_eq!(text(&chat), "Fixed");
        assert!(chat.composer.draft(&current(&chat)).reply.is_some());
        assert_eq!(
            chat.history.messages(&Base::Channel(GENERAL))[0].topic,
            "leaks".into()
        );

        // The thread moves to another channel, so it closes.
        let gone = Relocation {
            from: Topic::new(GENERAL, "leaks"),
            ..renamed(Topic::new(6, "leaks"))
        };
        chat.relocate(&gone, Some(&Base::Channel(GENERAL)));
        assert_eq!(chat.selected_topic, None);
        assert_eq!(chat.pane(), Pane::Main);
        assert_eq!(text(&chat), "");
        let there = chat.composer.draft(&Place::topic(6, "leaks"));
        assert_eq!(there.text.text().trim(), "Fixed");
        assert!(there.reply.is_some());
    }

    #[test]
    fn what_is_written_for_a_thread_that_went_out_of_reach_stays_with_it() {
        let mut chat = with_thread();
        let _ = chat.narrow(GENERAL, "boats".into(), Pane::Beside, &fixture::nowhere());
        update(&mut chat, typed("Fixed"));
        let lost = Relocation {
            is_unsubscribed: true,
            ..renamed(Topic::new(99, "boats"))
        };
        chat.relocate(&lost, Some(&Base::Channel(GENERAL)));
        assert_eq!(current(&chat), Place::topic(GENERAL, "boats"));
        assert_eq!(text(&chat), "Fixed");
        assert_eq!(chat.unlisted(GENERAL, &[]), [&"boats".into()]);
    }

    #[test]
    fn a_topic_that_is_renamed_while_it_loads_is_loaded_under_its_new_name() {
        for pane in [Pane::Main, Pane::Beside] {
            load_under_the_new_name(pane);
        }
    }

    fn load_under_the_new_name(pane: Pane) {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let message = |id, topic: &str| message::Message {
            stream_id: Some(GENERAL),
            ..fixture::message(id, 2, topic, 100 + id, "")
        };
        let mut chat = chat();
        let _ = chat.set_home(&Base::Channel(GENERAL), Some(Name::UNNAMED), &client);
        let _ = chat.narrow(GENERAL, "boats".into(), pane, &client);
        chat.relocate(
            &renamed(Topic::new(GENERAL, "leaks")),
            Some(&Base::Channel(GENERAL)),
        );
        let open = current(&chat);
        assert_eq!(open, Place::topic(GENERAL, "leaks"));
        assert_eq!(chat.history.load(&open), Some(Load::Loading));

        // This answer is from before the rename.
        {
            let place = Place::topic(GENERAL, "boats");
            let page = Page {
                messages: vec![message(0, "boats"), message(1, "boats")],
                has_oldest: true,
                has_newest: true,
            };
            let page = Ok(page);
            update(&mut chat, Message::HistoryLoaded { place, page });
            let known = chat.history.messages(&Base::Channel(GENERAL));
            assert_eq!(known.len(), 2);
            assert!(known.iter().all(|it| it.topic.as_str() == "leaks"));
        }
        let ready = Some(Load::Ready { has_oldest: true });
        assert_eq!(chat.history.load(&open), ready);
        assert_eq!(chat.history.load(&Place::topic(GENERAL, "boats")), None);

        // A thread that moves to another channel is not reopened either.
        let _ = chat.narrow(GENERAL, "rope".into(), pane, &client);
        let gone = Relocation {
            ids: vec![5],
            from: Topic::new(GENERAL, "rope"),
            to: Topic::new(6, "rope"),
            is_whole: true,
            is_unsubscribed: false,
        };
        chat.relocate(&gone, Some(&Base::Channel(GENERAL)));
        let late = Message::HistoryLoaded {
            place: Place::topic(GENERAL, "rope"),
            page: Ok(Page {
                messages: vec![message(5, "rope")],
                has_oldest: true,
                has_newest: true,
            }),
        };
        update(&mut chat, late);
        assert_eq!(chat.history.messages(&Base::Channel(GENERAL)).len(), 2);
        assert_eq!(chat.history.messages(&Base::Channel(6)).len(), 1);
    }

    #[test]
    fn messages_that_were_deleted_during_a_disconnect_disappear() {
        let mut chat = chat();
        let place = current(&chat);
        let message = |id| message::Message {
            stream_id: Some(GENERAL),
            ..fixture::message(id, 2, "boats", 100 + id, "")
        };
        let page = |ids: &[i64]| Message::HistoryLoaded {
            place: place.clone(),
            page: Ok(Page {
                messages: ids.iter().map(|id| message(*id)).collect(),
                has_oldest: true,
                has_newest: true,
            }),
        };
        update(&mut chat, page(&[1, 2, 3]));
        update(&mut chat, page(&[1, 3]));
        let ids: Vec<i64> = chat
            .history
            .messages(&Base::Channel(GENERAL))
            .iter()
            .map(|it| it.id)
            .collect();
        assert_eq!(ids, [1, 3]);
    }

    #[test]
    fn the_log_does_not_say_who_is_in_a_conversation() {
        let people = People::new([1, 54_321]);
        let place = Place::Direct(people.clone());
        let base = Base::Direct(people);
        let lost = || Err(fixture::lost());
        let mut chat = State::new("https://harbor.example");
        let log = fixture::logged(|| {
            let update = |chat: &mut State, message| {
                let _ = chat.update(message, &fixture::nowhere(), Some(&base), Pane::Main);
            };
            let loaded = |page| Message::HistoryLoaded {
                place: place.clone(),
                page,
            };
            update(&mut chat, loaded(lost()));
            let newest = fixture::direct(70, 1, &[1, 54_321], 100, "Hello");
            let page = Page {
                messages: vec![newest],
                has_oldest: false,
                has_newest: true,
            };
            update(&mut chat, loaded(Ok(page)));
            let from = chat.history.begin_older(&place).unwrap();
            let older = Message::OlderLoaded {
                place: place.clone(),
                from,
                page: lost(),
            };
            update(&mut chat, older);
            let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
            let _ = chat.go_to(spot(&place), 7, &nowhere);
            let around = Message::PassageLoaded {
                id: chat.history.pending.as_ref().unwrap().id,
                part: Part::Around,
                page: lost(),
            };
            update(&mut chat, around);
            let mixed = composer::Message::Submit(Place::Direct(People::new([1, 54_322])));
            update(&mut chat, Message::Composer(mixed));
        });
        assert_eq!(log.lines().count(), 3, "{log}");
        assert!(!log.contains("54321") && !log.contains("54322"), "{log}");
    }

    #[test]
    fn a_failed_request_for_messages_is_repeated() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut chat = State::new("https://harbor.example");
        let _ = chat.set_home(&Base::Channel(GENERAL), Some(Name::UNNAMED), &client);
        let place = current(&chat);
        assert_eq!(chat.history.load(&place), Some(Load::Loading));
        let failed = Message::HistoryLoaded {
            place: place.clone(),
            page: Err(fixture::lost()),
        };
        update(&mut chat, failed);
        assert_eq!(chat.history.load(&place), Some(Load::Failed));
        let _ = chat.update(
            Message::Reload,
            &client,
            Some(&Base::Channel(GENERAL)),
            chat.pane(),
        );
        assert_eq!(chat.history.load(&place), Some(Load::Loading));
    }

    fn shown(org: &org::Org) -> testing::View<'_, Message> {
        with_layout(org, false, false)
    }

    fn with_layout(
        org: &org::Org,
        is_compact: bool,
        hides_timestamps: bool,
    ) -> testing::View<'_, Message> {
        let panes = org.panes.as_ref().unwrap();
        let channel = Open::Channel(open::Channel {
            stream: &org.streams[0],
            kind: conversation::Channel::Public,
            shape: Shape::of(&panes.sidebar, org, &org.streams[0]),
            topics: panes.sidebar.listing(org.streams[0].id).topics(),
        });
        let settings = Settings {
            theme: &testing::theme(),
            palette: &testing::palette(),
            names: name::Style::Plain,
            channels: channel::Style::Plain,
            is_compact,
            hides_timestamps,
            now: fixture::NOW,
            several: false,
            previews: true,
        };
        testing::view(
            view(
                &panes.chat,
                Pane::Main,
                Some(channel),
                org,
                settings,
                &panes.gallery,
                &panes.typing,
                &[],
            ),
            (800.0, 1600.0),
        )
    }

    /// The messages a view published, without those that ask for avatars.
    fn published(ui: testing::View<'_, Message>) -> Vec<Message> {
        ui.into_messages()
            .filter(|message| {
                !matches!(
                    message,
                    Message::RequestAvatar(_) | Message::Scrolled { .. } | Message::Detached(_)
                )
            })
            .collect()
    }

    fn change(org: &mut org::Org, message: Message) {
        let panes = org.panes.as_mut().unwrap();
        let _ = panes.chat.update(
            message,
            &fixture::nowhere(),
            Some(&Base::Channel(fixture::OPEN)),
            Pane::Main,
        );
    }

    #[test]
    fn messages_in_a_row_share_a_heading() {
        let mut org = fixture::org();
        org.panes.as_mut().unwrap().chat = State::new("https://harbor.example");
        let _ = org.arrange_channel();
        let history = |second| Message::HistoryLoaded {
            place: Place::topic(fixture::OPEN, ""),
            page: Ok(Page {
                messages: vec![
                    fixture::message(1, 2, "", 1_000_000, "first"),
                    fixture::message(2, 2, "", second, "second"),
                ],
                has_oldest: true,
                has_newest: true,
            }),
        };
        // The second heading asks for the avatar again.
        let headings = |org: &org::Org| {
            let mut ui = shown(org);
            testing::redraw(&mut ui);
            ui.into_messages()
                .filter(|message| matches!(message, Message::RequestAvatar(2)))
                .count()
        };
        change(&mut org, history(1_000_000 + GROUP_SECONDS - 1));
        assert_eq!(headings(&org), 1);
        change(&mut org, history(1_000_000 + GROUP_SECONDS));
        assert_eq!(headings(&org), 2);
    }

    #[test]
    fn compact_chat_repeats_the_sender_without_requesting_avatars() {
        let org = fixture::org();
        let mut ui = with_layout(&org, true, false);
        testing::redraw(&mut ui);
        let words = testing::words(&mut ui);
        let messages = fixture::messages();
        let sent = messages[0].timestamp;
        assert!(words.contains(&time::date(sent, fixture::NOW)));
        assert!(words.contains(&time::compact(sent)));
        let by_imke = messages.iter().filter(|it| it.sender_id == 2).count();
        assert_eq!(
            words.iter().filter(|it| *it == "Imke Brandt").count(),
            by_imke
        );
        assert!(
            !ui.into_messages()
                .any(|it| matches!(it, Message::RequestAvatar(_)))
        );
    }

    #[test]
    fn compact_drafts_and_edits_start_under_the_message_text() {
        let mut org = fixture::org();
        change(&mut org, typed("A new message"));
        for editing in [false, true] {
            if editing {
                let chat = &mut org.panes.as_mut().unwrap().chat;
                let _ = chat.edit(7, Pane::Main, &Base::Channel(fixture::OPEN));
                // Losing permission to post still allows edits of earlier messages.
                org.streams[0].is_closed = true;
            }
            for hidden in [false, true] {
                let mut ui = with_layout(&org, true, hidden);
                testing::click_last(&mut ui, "Ada Novak");
                assert!(
                    ui.drain()
                        .any(|it| matches!(it, Message::Composer(composer::Message::Focus)))
                );
                let body = ui.find("The north light is out again.").unwrap().bounds();
                let editor = ui.click(Id::new(Pane::Main.text())).unwrap().bounds();
                assert_eq!(editor.x, body.x);
                let _ = ui.tap_key(Named::Enter);
                let sent = published(ui);
                if editing {
                    assert!(
                        sent.iter()
                            .any(|it| matches!(it, Message::Composer(composer::Message::SaveEdit)))
                    );
                } else {
                    assert!(sent.iter().any(|it| matches!(
                        it, Message::Composer(composer::Message::Submit(place))
                            if *place == Place::topic(fixture::OPEN, "")
                    )));
                }
            }
        }
    }

    #[test]
    fn hidden_timestamps_keep_the_date_and_reveal_each_messages_own_time() {
        let mut org = fixture::org();
        org.panes.as_mut().unwrap().chat = State::new("https://harbor.example");
        let _ = org.arrange_channel();
        let first = fixture::NOW - 2 * time::DAY;
        let next = first + 120;
        let history = Message::HistoryLoaded {
            place: Place::topic(fixture::OPEN, ""),
            page: Ok(Page {
                messages: vec![
                    fixture::message(1, 2, "", first, "First"),
                    fixture::message(2, 2, "", next, "Next"),
                ],
                has_oldest: true,
                has_newest: true,
            }),
        };
        change(&mut org, history);

        for compact in [false, true] {
            let clock = if compact { time::compact } else { time::clock };
            for (words, sent) in [("First", first), ("Next", next)] {
                let mut ui = with_layout(&org, compact, true);
                let visible = testing::words(&mut ui);
                assert!(visible.contains(&time::date(first, fixture::NOW)));
                for timestamp in [first, next] {
                    assert!(!visible.contains(&clock(timestamp)));
                    assert!(!visible.contains(&time::moment(timestamp, fixture::NOW)));
                }
                let bounds = ui.find(words).unwrap().bounds();
                testing::hover(&mut ui, bounds.center_x(), bounds.center_y());
                testing::wait(&mut ui);
                assert!(testing::words(&mut ui).contains(&clock(sent)));
                assert_eq!(ui.find(words).unwrap().bounds(), bounds);
            }
        }
    }

    #[test]
    fn a_reaction_of_ones_own_is_taken_back_and_another_is_joined() {
        let org = fixture::org();
        let mut ui = shown(&org);
        ui.click("2").unwrap();
        assert!(matches!(
            published(ui)[..],
            [Message::Reactions(reactions::Message::Remove {
                message_id: 8,
                ..
            })]
        ));
        let mut ui = shown(&org);
        ui.click("1").unwrap();
        assert!(matches!(
            published(ui)[..],
            [Message::Reactions(reactions::Message::Add {
                message_id: 8,
                ..
            })]
        ));
    }

    fn tada() -> Emoji {
        Emoji {
            name: "tada".into(),
            code: "1f389".into(),
            kind: Kind::Unicode,
        }
    }

    #[test]
    fn a_message_is_read_again_once_the_names_of_emoji_are_known() {
        let mut org = fixture::org();
        let ocean = message::Message {
            stream_id: Some(fixture::OPEN),
            ..fixture::message(99, 2, "", fixture::NOW, "By the :ocean:")
        };
        let _ = org.handle_event(event_queue::Event::Message(ocean));
        assert!(shown(&org).find("By the :ocean:").is_ok());
        let standard = fixture::emoji().catalog.standard;
        let named = Some(("/names".to_owned(), standard.as_ref().clone()));
        let named = org::emoji::Message::Named(named);
        let _ = org.update(org::Message::Emoji(named), fixture::NOW);
        assert!(shown(&org).find("By the :ocean:").is_err());
    }

    /// Turns `#12` into a link to this website.
    fn linkifiers(website: &str) -> event_queue::Event {
        event_queue::Event::Linkifiers(vec![Linkifier {
            pattern: r"#(?P<id>\d+)".into(),
            template: format!("{website}/{{id}}"),
        }])
    }

    /// The link that opens when the text `#12` is pressed.
    fn pressed(org: &org::Org) -> Option<String> {
        let mut ui = shown(org);
        let place = ui.find("#12").unwrap().bounds();
        testing::click(&mut ui, place.x + 4.0, place.center_y());
        published(ui).into_iter().find_map(|message| match message {
            Message::LinkClicked(url) => Some(url),
            _ => None,
        })
    }

    #[test]
    fn links_follow_the_linkifiers_and_are_there_after_a_restart() {
        let message = message::Message {
            stream_id: Some(fixture::OPEN),
            ..fixture::message(99, 2, "", fixture::NOW, "#12")
        };
        let mut org = fixture::org();
        let _ = org.handle_event(event_queue::Event::Message(message.clone()));
        assert_eq!(pressed(&org), None);
        for website in ["https://a.example", "https://b.example"] {
            let _ = org.handle_event(linkifiers(website));
            assert_eq!(pressed(&org), Some(format!("{website}/12")));
        }

        let mut restarted = org::Org::new(org::Id(0), fixture::account());
        let open = Base::Channel(fixture::OPEN);
        let panes = restarted.panes.as_mut().unwrap();
        let _ = panes.chat.set_home(&open, Some(Name::UNNAMED), &org.client);
        change(
            &mut restarted,
            Message::HistoryLoaded {
                place: Place::topic(fixture::OPEN, ""),
                page: Ok(Page {
                    messages: vec![message],
                    ..Page::default()
                }),
            },
        );
        assert_eq!(pressed(&restarted), Some("https://b.example/12".into()));

        let _ = org.handle_event(event_queue::Event::Linkifiers(Vec::new()));
        assert_eq!(pressed(&org), None);
    }

    #[test]
    fn a_message_that_is_not_sent_yet_has_links() {
        let mut org = fixture::org();
        let _ = org.handle_event(linkifiers("https://a.example"));
        change(&mut org, typed("#12"));
        let place = Place::topic(fixture::OPEN, "");
        change(
            &mut org,
            Message::Composer(composer::Message::Submit(place)),
        );
        assert_eq!(pressed(&org), Some("https://a.example/12".into()));
        let _ = org.handle_event(linkifiers("https://b.example"));
        assert_eq!(pressed(&org), Some("https://b.example/12".into()));
    }

    #[test]
    fn a_quick_emoji_is_added() {
        let mut org = fixture::org();
        let open = org.panes.as_mut().unwrap();
        open.chat.reactions.favorites.record(&tada());

        let mut ui = shown(&org);
        let place = ui.find("The north light is out again.").unwrap().bounds();
        testing::hover(&mut ui, place.x + 4.0, place.y + 4.0);
        testing::wait(&mut ui);
        ui.click("\u{1F44D}").unwrap();
        assert!(matches!(
            &published(ui)[..],
            [Message::Reactions(reactions::Message::Add { emoji, .. })] if emoji.name == "+1"
        ));
    }

    #[test]
    fn a_message_by_an_owner_has_no_mark() {
        let mut org = fixture::org();
        org.users[1].role = canard_model::user::Role::Owner;
        let mut ui = shown(&org);
        let name = ui.find("Imke Brandt").unwrap().bounds();
        // Where a role badge with a tooltip would be.
        testing::rest(&mut ui, name.x + name.width + 12.0, name.center_y());
        assert!(ui.find("Owner").is_err());
    }

    #[test]
    fn enter_sends_only_when_there_is_something_to_send() {
        let mut org = fixture::org();
        let sends = |org: &org::Org| {
            let mut ui = shown(org);
            testing::click(&mut ui, 400.0, 1564.0);
            let _ = ui.tap_key(Named::Enter);
            published(ui).iter().any(|message| {
                matches!(message, Message::Composer(composer::Message::Submit { .. }))
            })
        };
        assert!(!sends(&org));
        let typed = text_editor::Action::Edit(text_editor::Edit::Insert('a'));
        change(&mut org, Message::Composer(composer::Message::Typed(typed)));
        assert!(sends(&org));
    }

    #[test]
    fn a_reply_shows_whom_it_answers_and_can_be_cancelled() {
        let mut org = fixture::org();
        change(
            &mut org,
            Message::StartReply(Reply {
                message_id: 8,
                sender: "Imke Brandt".into(),
                content: "hello".into(),
                ..Default::default()
            }),
        );
        let mut ui = shown(&org);
        assert!(testing::words(&mut ui).contains(&"Replying to".to_owned()));
        ui.click(testing::symbol("x")).unwrap();
        assert!(matches!(
            published(ui)[..],
            [Message::Composer(composer::Message::CancelReply)]
        ));
    }

    #[test]
    fn the_composer_says_where_it_writes_and_offers_no_other_place() {
        let mut org = fixture::org();
        let mut ui = shown(&org);
        assert!(
            testing::words(&mut ui)
                .iter()
                .all(|it| !it.contains("Posting in"))
        );
        drop(ui);
        change(
            &mut org,
            Message::Composer(composer::Message::Typed(text_editor::Action::Edit(
                Edit::Insert('a'),
            ))),
        );
        let mut ui = shown(&org);
        testing::click(&mut ui, 400.0, 1564.0);
        let _ = ui.tap_key(Named::Enter);
        assert!(published(ui).iter().any(|message| matches!(
            message,
            Message::Composer(composer::Message::Submit(place))
                if *place == Place::topic(fixture::OPEN, "")
        )));
    }

    #[test]
    fn a_channel_that_failed_to_load_can_be_tried_again() {
        let mut org = fixture::org();
        org.panes.as_mut().unwrap().chat = State::new("https://harbor.example");
        let _ = org.arrange_channel();
        let failed = Message::HistoryLoaded {
            place: Place::topic(fixture::OPEN, ""),
            page: Err(fixture::lost()),
        };
        change(&mut org, failed);
        let mut ui = shown(&org);
        ui.click("Retry").unwrap();
        assert!(matches!(published(ui)[..], [Message::Reload]));
    }

    #[test]
    fn the_start_of_a_channel_shows_only_when_it_is_known() {
        let mut org = fixture::org();
        assert!(shown(&org).find("Welcome to #announcements!").is_ok());
        for has_oldest in [false, true] {
            let loaded = Message::HistoryLoaded {
                place: Place::topic(fixture::OPEN, ""),
                page: Ok(Page {
                    messages: Vec::new(),
                    has_oldest,
                    has_newest: true,
                }),
            };
            change(&mut org, loaded);
            let is_shown = shown(&org).find("Welcome to #announcements!").is_ok();
            assert_eq!(is_shown, has_oldest);
        }
    }

    #[test]
    fn a_channel_where_one_may_not_post_says_so_in_place_of_the_composer() {
        let mut org = fixture::org();
        org.streams[0].is_closed = true;
        let mut ui = shown(&org);
        let reason = "You do not have permission to send messages in this channel.";
        let standard = ui.find(reason).unwrap().bounds().center_y();
        assert!(ui.find("Posting in").is_err());
        let mut compact = with_layout(&org, true, false);
        let center = compact.find(reason).unwrap().bounds().center_y();
        let saved = ui::theme::DOCK - ui::theme::compact_dock();
        assert_eq!(center - standard, ui::theme::MARGIN + saved / 2.0);
        assert!(compact.find(Id::new(Pane::Main.text())).is_err());
    }
}
