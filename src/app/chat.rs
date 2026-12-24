//! The conversation that is open, in a channel or with some people: its messages
//! and what is being written.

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
use ui::component::anchor::Reach;
use ui::component::conversation::{self, Item, Sight};
use ui::component::{self, context, notice};
use ui::content::{markdown, text_editor};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use self::absence::Absence;
use self::composer::{Draft, Reply};
use self::feed::{Aims, Feed};
use self::history::{History, Load};
use self::outbox::{Outbox, Outgoing};
use self::passage::Passage;
use self::post::Post;
use crate::app::context::Target;
use crate::app::delivery::{Failure, Letter, To};
use crate::app::gallery::{self, Gallery};
use crate::app::relocation::{self, Relocation, Topic};
use crate::app::stream;
use crate::app::thread::{self, Thread};
use crate::app::typing;
use crate::org;
use crate::org::emoji::catalog::Standard;

pub use favorites::Favorites;
pub use open::Open;
pub use passage::Part;
pub use place::{Base, Pane, Place, Spot};
pub use post::Look;

/// What happens in a conversation.
#[derive(Debug, Clone)]
pub enum Message {
    /// The newest messages of a place were loaded, or not.
    HistoryLoaded {
        place: Place,
        page: Result<Page, Error>,
    },
    /// What came before the message `from` in a place was loaded, or not.
    OlderLoaded {
        place: Place,
        from: i64,
        page: Result<Page, Error>,
    },
    /// Messages around the one that was gone to were loaded, or not.
    PassageLoaded {
        id: u64,
        part: Part,
        page: Result<Page, Error>,
    },
    /// The first or the last of them came into view.
    Near(Part),
    /// The message that was gone to is not marked any longer.
    Unmark(u64),
    /// Go to the message again that could not be reached.
    SeekAgain,
    /// Say no longer that this passage could not be loaded.
    GiveUp(u64),
    /// Load the open conversation again after that failed.
    Reload,
    Composer(composer::Message),
    Reactions(reactions::Message),
    /// A message was sent, or not.
    Sent {
        id: u64,
        result: Result<i64, Box<Failure>>,
    },
    /// Send a message again that failed.
    Retry(u64),
    /// Put a message that failed back into the composer.
    Edit(u64),
    /// The server was asked whether a message arrived that is to go back to
    /// the composer of this place.
    Sought {
        id: u64,
        place: Place,
        found: Result<Option<i64>, Error>,
    },
    /// Drop a message that failed.
    Discard(u64),
    /// Open a thread beside the channel.
    SelectTopic(String),
    /// Write to a topic of the channel, which is unrolled.
    WriteTo(String),
    /// Show all threads of the channel.
    ShowThreads,
    /// The server said where some messages are that were known before the
    /// connection was gone. The person is in these `channels`.
    Located {
        /// Which absence this is about.
        number: u64,
        channels: Vec<i64>,
        answer: Result<absence::Answer, Error>,
    },
    /// Something else of the messages is in view.
    Scrolled {
        sight: Sight,
        /// The newest message in the list.
        last: Option<i64>,
    },
    /// The latest message is now far below what is in view, or not any longer.
    Strayed(bool),
    /// Go to where the new messages start.
    JumpToNew,
    /// Mark what is open as read.
    MarkAsRead,
    /// Return to the latest message.
    ScrollToEnd,
    /// Start answering a message.
    StartReply(Reply),
    Pictures(gallery::Message),
    /// A link in a markdown message was clicked.
    LinkClicked(markdown::Uri),
    /// Someone was pressed, which reaches this far from the pointer.
    Profile {
        id: i64,
        reach: Reach,
    },
    /// Request loading an avatar (triggered by sensor visibility).
    RequestAvatar(i64),
    /// Open a menu.
    Context(Target),
    /// Remove the previews from a message. Someone who `is_sure` is not asked.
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
            post::Message::Profile { id, reach } => Self::Profile { id, reach },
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
    /// Messages in here were loaded, which other panes can learn from.
    Loaded(Base),
    /// These topics moved while the connection was gone. After that is taken
    /// in, [`State::catch_up`] goes on.
    Located {
        relocations: Vec<Relocation>,
        channels: Vec<i64>,
    },
    /// What the cache holds of the chat changed.
    Persist,
    /// Something happened to a picture. The other panes show them too.
    Pictures(gallery::Message),
    /// This picture was uploaded, and need not be downloaded.
    Uploaded(composer::Uploaded),
    /// Open a menu.
    Context(Target),
    /// Remove the previews from a message. Someone who `is_sure` is not asked.
    Strip { id: i64, is_sure: bool },
    /// Show all threads of the channel.
    ShowThreads,
    /// Tell of a person beside where they were pressed.
    Profile { id: i64, reach: Reach },
    /// Show everyone who reacted to a message, this emoji first.
    Reactions { message_id: i64, emoji: Emoji },
    /// Go where a link leads.
    Follow(markdown::Uri),
    /// Mark this place as read.
    Read(Place),
    /// Edit the last message of one's own in a pane. The org knows whether
    /// that is allowed.
    EditLast(Pane),
}

/// The conversations of an organization, and how one is seen.
pub struct State {
    /// Who is signed in, once that is known.
    pub me: Option<i64>,
    history: History,
    pub composer: composer::State,
    pub reactions: reactions::State,
    outbox: Outbox,
    /// The topic that is the open channel's own chat, if it has one and that
    /// is known.
    home: Option<String>,
    /// The open channel as a whole, if it is unrolled.
    feed: Option<Feed>,
    /// Where the person writes to from there.
    aims: Aims,
    /// The open thread or post, or `None` while only the channel is.
    pub selected_topic: Option<String>,
    /// Whether that is beside the channel and not in its place.
    is_beside: bool,
    /// How far what is open was read.
    pub reading: reading::State,
    /// The message that someone went to, with the number of that mark.
    marked: Option<(u64, i64)>,
    /// How many marks there were.
    marks: u64,
    /// How many passages were opened.
    passages: u64,
    /// What is looked for since the connection is back.
    absence: Option<Absence>,
    /// How often the connection was back.
    absences: u64,
    /// The newest message of any channel when that was last asked for, if it
    /// was since the connection is back.
    newest: Option<i64>,
}

impl State {
    /// The chat with the people of this server.
    pub fn new(server: &str) -> Self {
        Self {
            me: None,
            history: History::new(server),
            composer: composer::State::default(),
            reactions: reactions::State::default(),
            outbox: Outbox::default(),
            home: None,
            feed: None,
            aims: Aims::default(),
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

    /// The pane that the open thread is in, or the only one.
    pub fn pane(&self) -> Pane {
        if self.is_beside {
            Pane::Beside
        } else {
            Pane::Main
        }
    }

    /// The thread or the post that is open in a pane.
    pub fn topic(&self, pane: Pane) -> Option<&str> {
        let is_there = self.is_beside == (pane == Pane::Beside);
        self.selected_topic.as_deref().filter(|_| is_there)
    }

    /// The conversation that is open in a pane while `base` is. Unless it is
    /// unrolled, the channel as a whole stands for one that has none, or where
    /// that is not known yet.
    pub fn place_in(&self, pane: Pane, base: &Base) -> Place {
        let home = self.home.as_deref().filter(|_| pane == Pane::Main);
        base.narrowed(self.topic(pane).or(home))
    }

    /// Where the person is while `base` is open: in a thread, or in the
    /// channel as such.
    pub fn place(&self, base: &Base) -> Place {
        base.narrowed(self.selected_topic.as_deref())
    }

    /// Whether the open channel shows its own chat, or all of its topics.
    pub fn is_home(&self) -> bool {
        (self.home.is_some() || self.feed.is_some()) && self.topic(Pane::Main).is_none()
    }

    /// Whether the open channel shows the messages of all its topics.
    pub fn is_unrolled(&self) -> bool {
        self.feed.is_some() && self.topic(Pane::Main).is_none()
    }

    /// Whether this pane does.
    fn unrolls(&self, pane: Pane) -> bool {
        pane == Pane::Main && self.is_unrolled()
    }

    /// Unroll the open channel, or no longer. Its messages need no topic if it
    /// has one for them that is `unnamed`.
    pub fn unroll(&mut self, unnamed: Option<Option<&str>>) {
        let Some(unnamed) = unnamed else {
            self.feed = None;
            self.composer.stop_choosing();
            return;
        };
        let feed = self.feed.get_or_insert_default();
        if feed.unnamed.as_deref() != unnamed {
            feed.unnamed = unnamed.map(str::to_owned);
        }
    }

    /// What is written in while `base` is open in a pane. In an unrolled
    /// channel that is one of its topics, or the channel as a whole if a topic
    /// has to be chosen.
    pub fn written_in(&self, pane: Pane, base: &Base) -> Place {
        let place = self.place_in(pane, base);
        let (Place::Channel(stream_id), Some(feed)) = (&place, &self.feed) else {
            return place;
        };
        let edited = feed.edited.as_deref();
        let edited = edited.map(|name| Place::topic(*stream_id, name));
        edited
            .filter(|it| self.composer.is_editing(it))
            .unwrap_or_else(|| self.aimed_at(*stream_id, feed))
    }

    /// The topic for a new message in an unrolled channel: the one that was
    /// chosen, or else that of the newest message in the list.
    fn aimed_at(&self, stream_id: i64, feed: &Feed) -> Place {
        let whole = Place::Channel(stream_id);
        if let Some(name) = self.aims.get(stream_id) {
            return Place::topic(stream_id, name);
        }
        let newest = self.shown(&whole).last().map(|it| it.topic.as_str());
        let named = newest.filter(|name| !api::message::is_unnamed(name));
        let topic = named.or(feed.unnamed.as_deref());
        topic.map_or(whole, |name| Place::topic(stream_id, name))
    }

    /// Write to this topic of an unrolled channel, with what was being written
    /// to another. Returns whether that is so: an edit with new words stays.
    fn aim(&mut self, stream_id: i64, topic: String) -> bool {
        let Some(feed) = &self.feed else {
            return false;
        };
        let aimed = self.aimed_at(stream_id, feed);
        let written = self.written_in(Pane::Main, &Base::Channel(stream_id));
        if !self.composer.make_way(&written) {
            return false;
        }
        self.composer.stop_choosing();
        self.composer.carry(&aimed, Place::topic(stream_id, &topic));
        self.aims.set(stream_id, topic);
        true
    }

    /// Stay with the topic that something is written to, whatever arrives.
    fn keep_aim(&mut self, base: &Base) {
        let (Some(stream_id), Some(feed)) = (base.channel(), &self.feed) else {
            return;
        };
        let aimed = self.aimed_at(stream_id, feed);
        if self.aims.get(stream_id).is_none()
            && self.is_writing(&aimed)
            && let Some(name) = aimed.name()
        {
            self.aims.set(stream_id, name.to_owned());
        }
    }

    /// Take in which topic is the open channel's own chat, and load that if it
    /// is in sight.
    pub fn settle(
        &mut self,
        base: &Base,
        home: Option<&str>,
        client: Option<&Client>,
    ) -> Task<Message> {
        if self.home.as_deref() != home {
            self.home = home.map(str::to_owned);
        }
        self.keep_aim(base);
        // While topics are looked for, one can have the name of another.
        if self.is_catching_up() && home.is_some_and(|home| !home.is_empty()) {
            return Task::none();
        }
        if self.home.is_some() && self.selected_topic == self.home {
            // It needs no other pane, and no way back to itself.
            self.close_beside();
            self.selected_topic = None;
        }
        let place = self.place_in(Pane::Main, base);
        // One that failed waits for the person.
        if self.history.load(&place).is_some() {
            return Task::none();
        }
        self.load(place, client)
    }

    /// The part of a conversation that is shown without gaps, by the ids that
    /// messages of any time in it can have. `None` while it loads.
    pub fn span(&self, place: &Place) -> Option<RangeInclusive<i64>> {
        if let Some(passage) = self.apart(place) {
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

    /// The part of the chat in `place` that is near what is in view, by the ids
    /// that messages in it can have, and how many of its messages are there or
    /// below.
    pub fn near(&self, place: &Place) -> Option<(RangeInclusive<i64>, usize)> {
        /// How many messages before the first in view are near.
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

    /// Whether something is being written in a place.
    pub fn is_writing(&self, place: &Place) -> bool {
        !self.composer.draft(place).is_empty() || self.composer.is_editing(place)
    }

    /// Where the text goes that is written in a pane, if there is any and that
    /// is known. An edit is not for anyone to wait for.
    pub fn writes_to(&self, open: Open<'_>, pane: Pane) -> Option<To> {
        let place = self.written_in(pane, &open.base());
        let is_written = !self.composer.draft(&place).text.is_empty();
        let is_written = is_written && !self.composer.is_editing(&place);
        place.address().filter(|_| is_written)
    }

    /// The topics of a channel that something is written for and that no list
    /// has: they went out of reach, or did not come to be.
    pub fn strays<'a>(
        &'a self,
        stream_id: i64,
        topics: &[canard_model::topic::Topic],
    ) -> Vec<&'a str> {
        let written = self.composer.topics().chain(self.outbox.failed());
        let here = written.filter(|topic| topic.stream_id == stream_id);
        let names = here.map(|topic| topic.name.as_str());
        let is_stray = |name: &&str| !topics.iter().any(|it| it.name == *name);
        let names: BTreeSet<&str> = names.filter(is_stray).collect();
        names.into_iter().collect()
    }

    /// A known message.
    pub fn message(&self, id: i64) -> Option<&message::Message> {
        self.history.message(id)
    }

    /// Whether the server has not answered about a message that was sent.
    pub fn is_sending(&self) -> bool {
        self.outbox.is_busy()
    }

    /// The messages that did not arrive, as drafts of where they were to go.
    pub fn failed(&self) -> impl Iterator<Item = composer::unsent::Written> {
        self.outbox.written()
    }

    /// A message on its way.
    pub fn outgoing(&self, id: u64) -> Option<&Outgoing> {
        self.outbox.get(id)
    }

    /// Start editing a message, where that is open in a pane while `base` is.
    pub fn edit(&mut self, id: i64, pane: Pane, base: &Base) -> Task<Message> {
        let place = self.place_in(pane, base);
        let message = self.history.message(id).filter(|it| place.shows(it));
        let Some((content, topic)) = message.map(|it| (it.content.clone(), it.topic.clone()))
        else {
            return Task::none();
        };
        let place = match place {
            Place::Channel(stream_id) => {
                let written = self.written_in(pane, base);
                let place = Place::topic(stream_id, &topic);
                // Another edit has the composer as long as it has new words.
                if written != place && !self.composer.make_way(&written) {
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

    /// Put words into what is being written, in the pane where the person is.
    pub fn insert(&mut self, words: &str, base: &Base) -> Task<Message> {
        let pane = self.pane();
        let place = self.written_in(pane, base);
        self.composer
            .insert(place, words, pane)
            .map(Message::Composer)
    }

    /// The direct conversations that something is being written in, or was not
    /// sent to.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        self.composer.people().chain(self.outbox.people())
    }

    /// Take in a message of one of the panes. Answers of the server say
    /// themselves where they belong.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
        open: Option<&Base>,
        pane: Pane,
    ) -> Action<Instruction, Message> {
        // Answers of the server arrive whatever is open.
        let message = match message {
            Message::HistoryLoaded { place, page } => {
                if let Ok(page) = &page {
                    self.outbox.receive(&page.messages, false);
                }
                let base = place.base();
                self.history.settle(place, page);
                return Action::instruction(Instruction::Loaded(base));
            }
            Message::OlderLoaded { place, from, page } => {
                if let Ok(page) = &page {
                    self.outbox.receive(&page.messages, false);
                }
                let base = place.base();
                let is_outdated = self.history.settle_older(&place, from, page);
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
                let is_open = self.history.settle_passage(id, part, page);
                if self.unreached(None).is_some_and(|it| it.id == id) {
                    return Action::task(give_up(id));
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
            Message::GiveUp(id) => {
                let is_over = |it: &mut Passage| {
                    it.id == id && it.load(Part::Around) == passage::Load::Failed
                };
                self.history.sought.take_if(is_over);
                return Action::none();
            }
            Message::Unmark(id) => {
                self.marked.take_if(|(marked, _)| *marked == id);
                return Action::none();
            }
            Message::Sent { id, result } => {
                let history = &self.history;
                self.outbox
                    .settle(id, result, |id| history.message(id).is_some());
                return Action::none();
            }
            Message::Sought { id, place, found } => {
                let is_open = open.is_some_and(|it| self.place_in(pane, it).holds(&place));
                let is_writing = |it: &Base| self.is_writing(&self.written_in(pane, it));
                let is_writing = open.is_some_and(is_writing) || self.is_writing(&place);
                match found {
                    Ok(Some(found)) => {
                        let history = &self.history;
                        let is_known = |id| history.message(id).is_some();
                        self.outbox.settle(id, Ok(found), is_known);
                    }
                    Ok(None) if is_open && !is_writing => {
                        return Action::task(self.take_back(id, place, pane));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        tracing::warn!("Failed to look for a message: {err}");
                        self.outbox.doubt(id);
                    }
                }
                return Action::none();
            }
            Message::Located {
                number,
                channels,
                answer,
            } => {
                // An answer from before another absence says nothing of that.
                let is_awaited = |absence: &Absence| absence.number == number;
                if !self.absence.as_ref().is_some_and(is_awaited) {
                    return Action::none();
                }
                let relocations = match answer {
                    Ok(answer) => {
                        let absence = self.absence.take();
                        absence.map_or_else(Vec::new, |absence| absence.moved(&answer))
                    }
                    // What is known stays for the next time.
                    Err(err) => {
                        tracing::error!("Failed to look for topics that moved: {err}");
                        Vec::new()
                    }
                };
                return match client {
                    Some(client) if relocations.is_empty() => {
                        Action::task(self.catch_up(client, open))
                    }
                    _ => Action::instruction(Instruction::Located {
                        relocations,
                        channels,
                    }),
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
                // A topic that was closed does not stand for its channel.
                let is_open = pane == Pane::Main || self.is_beside;
                let open = open.filter(|_| is_open);
                let open = open.map(|base| self.written_in(pane, base));
                let stream_id = open.as_ref().and_then(Place::stream_id);
                let action = self.composer.update(msg, client, open, pane);
                let written = action.task.map(Message::Composer);
                return match (action.instruction, client) {
                    (Some(composer::Instruction::Send { draft, to }), Some(client)) => {
                        let sent = self.send(draft, to, pane, client);
                        Action::task(Task::batch([written, sent]))
                    }
                    (Some(composer::Instruction::Uploaded(uploaded)), ..) => {
                        Action::task(written).with_instruction(Instruction::Uploaded(uploaded))
                    }
                    (Some(composer::Instruction::Context(target)), ..) => {
                        Action::instruction(Instruction::Context(target))
                    }
                    (Some(composer::Instruction::Aim(topic)), ..) => {
                        if let Some(stream_id) = stream_id.filter(|_| self.unrolls(pane)) {
                            self.aim(stream_id, topic);
                        }
                        Action::task(written)
                    }
                    (Some(composer::Instruction::EditLast), ..) => {
                        Action::task(written).with_instruction(Instruction::EditLast(pane))
                    }
                    (Some(composer::Instruction::Follow(link)), ..) => {
                        Action::task(written).with_instruction(Instruction::Follow(link))
                    }
                    (Some(composer::Instruction::Leave), ..) => {
                        self.close_beside();
                        Action::task(written)
                    }
                    _ => Action::task(written),
                };
            }
            Message::Pictures(msg) => return Action::instruction(Instruction::Pictures(msg)),
            Message::Context(target) => return Action::instruction(Instruction::Context(target)),
            Message::Profile { id, reach } => {
                return Action::instruction(Instruction::Profile { id, reach });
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
            Message::SeekAgain => Action::task(self.load_passage(Part::Around, client)),
            Message::Near(Part::Older) if self.apart(&place).is_none() => {
                Action::task(self.load_older(place, client))
            }
            Message::Near(part) => Action::task(self.load_passage(part, client)),
            Message::Retry(id) => {
                let Some(client) = client else {
                    return Action::none();
                };
                let Some(letter) = self.outbox.retry(id, time::now()) else {
                    return Action::none();
                };
                Action::task(self.deliver(id, letter, client))
            }
            // What is being written stays as it is.
            Message::Edit(_) if self.is_writing(&self.written_in(pane, base)) => Action::none(),
            Message::Edit(id) => {
                let to = self.outbox.get(id).map(|it| &it.letter.to);
                let place = to.filter(|to| place.has(to)).map(Place::from);
                let Some(place) = place.filter(|it| !self.is_writing(it)) else {
                    return Action::none();
                };
                let uncertain = self.outbox.uncertain().find(|(it, _)| *it == id);
                let Some((_, letter)) = uncertain else {
                    return Action::task(self.take_back(id, place, pane));
                };
                // It is not written again if it did arrive.
                let Some(client) = client else {
                    return Action::none();
                };
                let others = self.outbox.arrived().clone();
                let sought = letter.confirm(client.clone(), others);
                Action::task(Task::perform(sought, move |found| Message::Sought {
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
                    self.aim(stream_id, topic);
                }
                Action::task(component::composer::focus(pane.text()))
            }
            Message::ShowThreads => Action::instruction(Instruction::ShowThreads),
            Message::Scrolled { sight, last } => {
                if sight.is_at_end {
                    // The newest message is in view, so the list follows it.
                    let is_over = |it: &mut Passage| it.place == place && it.is_complete();
                    self.history.passage.take_if(is_over);
                }
                self.reading.see(pane, sight, last);
                Action::none()
            }
            Message::Strayed(is_far) => {
                self.reading.stray(pane, is_far);
                Action::none()
            }
            Message::JumpToNew => {
                let Some(line) = self.reading.line(pane) else {
                    return Action::none();
                };
                let is_here = self.starts_at(&place, line.id).is_some();
                Action::task(if is_here {
                    self.history.sought = None;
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
                self.reading.stray(pane, false);
                Action::task(conversation::scroll_to_end(pane.list()))
            }
            // It is answered where it is.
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
                if !self.aim(topic.stream_id, topic.name.clone()) {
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
            | Message::GiveUp(_)
            | Message::Sent { .. }
            | Message::Sought { .. }
            | Message::Located { .. }
            | Message::Composer(_)
            | Message::Pictures(_)
            | Message::Context(_)
            | Message::Profile { .. }
            | Message::Strip { .. }
            | Message::Reactions(_) => Action::none(),
        }
    }

    /// Put a message that failed back into the composer of a place.
    fn take_back(&mut self, id: u64, place: Place, pane: Pane) -> Task<Message> {
        let Some(outgoing) = self.outbox.take(id) else {
            return Task::none();
        };
        if let Some(topic) = place.as_topic().filter(|_| self.unrolls(pane)) {
            self.aims.set(topic.stream_id, topic.name.clone());
        }
        let restored = self.composer.restore(place, outgoing.draft, pane);
        restored.map(Message::Composer)
    }

    /// Send words that were not written in a pane.
    pub fn say(&mut self, to: To, words: &str, client: &Client) -> Task<Message> {
        let draft = Draft {
            text: text_editor::Content::with_text(words),
            ..Draft::default()
        };
        self.send(draft, to, Pane::Main, client)
    }

    /// Send what was written in a pane.
    fn send(&mut self, draft: Draft, to: To, pane: Pane, client: &Client) -> Task<Message> {
        self.history.leave(|it| it.place.has(&to));
        self.reading.dismiss(pane);
        let mut letter = Letter::new(to, draft.content());
        // Without that, the server is asked first.
        let known = self.history.newest();
        letter.after = self
            .newest
            .map(|id| known.map_or(id, |known| known.max(id)));
        let now = time::now();
        let message = self
            .history
            .draft(&letter, self.me.unwrap_or_default(), now);
        let content = self.history.read(&letter.content);
        let id = self
            .outbox
            .push(draft, letter.clone(), message, content, now);
        Task::batch([
            conversation::scroll_to_end(pane.list()),
            self.deliver(id, letter, client),
        ])
    }

    /// Attempt to deliver a letter that has this `id` in the outbox.
    fn deliver(&self, id: u64, letter: Letter, client: &Client) -> Task<Message> {
        let others = self.outbox.arrived().clone();
        let sent = letter.deliver(client.clone(), others);
        Task::perform(sent, move |result| Message::Sent { id, result })
    }

    /// Load the messages of a place, unless they are here or on their way.
    fn load(&mut self, place: Place, client: Option<&Client>) -> Task<Message> {
        // A channel as a whole is no conversation, unless it is unrolled.
        let is_conversation = self.feed.is_some() || !matches!(place, Place::Channel(_));
        let Some(client) = client.filter(|_| is_conversation) else {
            return Task::none();
        };
        if !self.history.begin(&place) {
            return Task::none();
        }
        let page = history::load(client.clone(), place.clone());
        Task::perform(page, move |page| Message::HistoryLoaded { place, page })
    }

    /// Load what came before in a place, unless it is here or on its way.
    fn load_older(&mut self, place: Place, client: Option<&Client>) -> Task<Message> {
        let Some(client) = client else {
            return Task::none();
        };
        let Some(from) = self.history.begin_older(&place) else {
            return Task::none();
        };
        let page = passage::load(client.clone(), place.clone(), Part::Older, from);
        Task::perform(page, move |page| Message::OlderLoaded { place, from, page })
    }

    /// Go to a message of a place that is open in a pane, and mark it for a
    /// moment. One that shows there is only scrolled to. Otherwise the messages
    /// around it are loaded, and what shows stays in sight up to then.
    pub fn go_to(&mut self, spot: Spot, id: i64, client: Option<&Client>) -> Task<Message> {
        let Spot { place, pane } = spot;
        // Who goes elsewhere does not want to go there any more.
        self.history.sought = None;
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
            self.history.sought = Some(passage);
        }
        self.load_passage(Part::Around, client)
    }

    /// Scroll to a row of a pane that has it, unless it is in view.
    fn scroll_to(&self, pane: Pane, row: u64) -> Task<Message> {
        let has_bar = self.reading.unseen(pane).is_some();
        conversation::scroll_to_row(pane.list(), row, has_bar)
    }

    /// Load a part of the open passage, or what is around the message that is
    /// sought, unless it is here or on its way.
    fn load_passage(&mut self, part: Part, client: Option<&Client>) -> Task<Message> {
        let sought = self
            .history
            .sought
            .as_mut()
            .filter(|_| part == Part::Around);
        let is_sought = sought.is_some();
        let Some(passage) = sought.or(self.history.passage.as_mut()) else {
            return Task::none();
        };
        let id = passage.id;
        let Some(client) = client else {
            if !is_sought {
                return Task::none();
            }
            passage.fail(part);
            return give_up(id);
        };
        let Some(from) = passage.begin(part) else {
            return Task::none();
        };
        let page = passage::load(client.clone(), passage.place.clone(), part, from);
        Task::perform(page, move |page| Message::PassageLoaded { id, part, page })
    }

    /// Mark a message that someone went to, for a moment.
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

    /// What is around a message that could not be reached, if that is to be
    /// said in this place, or in any.
    fn unreached(&self, place: Option<&Place>) -> Option<&Passage> {
        let sought = self.history.sought.as_ref();
        let sought = sought.filter(|it| it.load(Part::Around) == passage::Load::Failed);
        sought.filter(|it| place.is_none_or(|place| it.place == *place))
    }

    /// The messages around the one that someone went to, if they are in this
    /// place.
    fn passage(&self, place: &Place) -> Option<&Passage> {
        let passage = self.history.passage.as_ref();
        passage.filter(|it| it.place == *place)
    }

    /// The same, as long as it is not known what is between them and the
    /// newest.
    fn apart(&self, place: &Place) -> Option<&Passage> {
        self.passage(place).filter(|it| !it.is_complete())
    }

    /// The message that is marked, as someone just went to it.
    pub fn marked(&self) -> Option<i64> {
        self.marked.map(|(_, id)| id)
    }

    /// The messages that a pane shows of a place.
    fn shown(&self, place: &Place) -> impl Iterator<Item = &message::Message> {
        let (apart, known) = match self.apart(place) {
            Some(passage) => (passage.messages.as_slice(), &[][..]),
            None => (&[][..], self.history.messages(&place.base())),
        };
        let floor = self.history.floor(place);
        let known = known.iter();
        let known = known.filter(move |message| place.shows(message) && message.id >= floor);
        apart.iter().chain(known)
    }

    /// How far they go.
    pub fn extent(&self, place: &Place) -> reading::Shown {
        let passage = self.passage(place);
        reading::Shown {
            last: self.shown(place).last().map(|message| message.id),
            is_latest: passage.is_none_or(Passage::is_complete),
        }
    }

    /// Whether the oldest message of a place is among those that show.
    fn has_oldest(&self, place: &Place) -> bool {
        match self.apart(place) {
            Some(passage) => passage.load(Part::Older) == passage::Load::Done,
            None => self.history.load(place) == Some(Load::Ready { has_oldest: true }),
        }
    }

    /// The message that the new ones start at, if `first` is the oldest of
    /// them. `None` while it is not known which come before it.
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

    /// Those messages, wherever they are.
    pub fn passage_messages(&self) -> &[message::Message] {
        let passage = self.history.passage.as_ref();
        passage.map_or(&[], |passage| &passage.messages)
    }

    /// Open a thread or a post of a channel in its place, or beside it.
    pub fn narrow(
        &mut self,
        stream_id: i64,
        topic: String,
        pane: Pane,
        client: Option<&Client>,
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

    /// Go up to the channel, in the pane that is left.
    pub fn close_topic(&mut self) {
        self.close_beside();
        self.selected_topic = None;
        self.history.leave(|_| true);
    }

    /// Go from a thread or a post to its channel.
    pub fn go_up(&mut self) -> Task<Message> {
        self.close_topic();
        conversation::scroll_to_end(Pane::Main.list())
    }

    /// Close the thread beside the channel, which stays as it is.
    pub fn close_beside(&mut self) {
        if self.is_beside {
            let closed = self.selected_topic.take();
            let is_closed = |it: &mut Passage| it.place.name() == closed.as_deref();
            self.history.sought.take_if(is_closed);
            self.is_beside = false;
            self.reading.close(Pane::Beside);
            self.reactions.close();
        }
    }

    /// Load the messages of a direct conversation, unless they are here or on
    /// their way. A channel waits for [`settle`](Self::settle).
    pub fn request_history(&mut self, base: &Base, client: Option<&Client>) -> Task<Message> {
        self.load(base.narrowed(None), client)
    }

    /// Catch up after the connection was gone: load what is open again, and
    /// the rest when it is opened. Topics can have another name by now, so
    /// those that matter are looked for first. The person is in these
    /// `channels`.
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
            .chain(self.aims.iter().map(|(id, name)| Topic::new(id, name)));
        let topics: BTreeSet<Topic> = topics.chain(self.outbox.topics()).collect();
        // A channel's own chat is where it was, so it does not have to wait.
        let topics = topics.into_iter().filter(|topic| !topic.name.is_empty());
        let whole = base.map(|base| self.place_in(Pane::Main, base));
        let whole = whole.filter(|place| place.name().is_none_or(str::is_empty));
        let whole = whole.map_or_else(Task::none, |place| self.load(place, Some(client)));
        let topics = topics.map(|topic| {
            let known = self.history.known_in(&topic);
            (topic, known)
        });
        self.absences += 1;
        let number = self.absences;
        let absence = Absence::new(number, topics, self.absence.take());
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

    /// Load what is open, unless it is here or on its way.
    pub fn refresh(&mut self, client: &Client, base: Option<&Base>) -> Task<Message> {
        let Some(base) = base else {
            return Task::none();
        };
        Task::batch([Pane::Main, Pane::Beside].map(|pane| {
            let place = self.place_in(pane, base);
            self.load(place, Some(client))
        }))
    }

    /// Load the open topic, and look for messages that may have arrived.
    pub fn catch_up(&mut self, client: &Client, base: Option<&Base>) -> Task<Message> {
        let open = self.refresh(client, base);
        let uncertain: Vec<_> = self.outbox.uncertain().collect();
        let mut others = self.outbox.arrived().clone();
        let client = client.clone();
        // One after the other, as two can say the same.
        let confirmed = async move {
            let mut arrived = Vec::new();
            for (id, letter) in uncertain {
                if let Ok(Some(found)) = letter.confirm(client.clone(), others.clone()).await {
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

    /// Read emoji in messages by these names.
    pub fn spell(&mut self, emoji: &Arc<Standard>) {
        self.history.spell(emoji);
        self.outbox.read(|content| self.history.read(content));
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

    /// Take in the new text of a message.
    pub fn edit_message(&mut self, id: i64, text: String) {
        self.history.edit(id, text);
    }

    /// Mark messages with a star, or take it off.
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

    /// Delete messages. Returns the topics that lost some.
    pub fn delete_messages(&mut self, ids: &[i64]) -> Vec<Topic> {
        self.outbox.forget(ids);
        self.composer.forget(ids);
        self.history.delete(ids).into_iter().collect()
    }

    /// Take in which message is the newest of all channels. From here on
    /// they are heard of as they are sent.
    pub fn learn_newest(&mut self, id: i64) {
        self.newest = self.newest.max(Some(id));
    }

    /// Whether topics that moved while the connection was gone are still
    /// looked for.
    pub fn is_catching_up(&self) -> bool {
        self.absence.is_some()
    }

    /// Follow messages to their new topic, while `base` is open.
    pub fn relocate(&mut self, relocation: &Relocation, base: Option<&Base>) {
        self.history.relocate(relocation);
        let absence = self.absence.as_mut();
        if absence.is_none_or(|absence| absence.relocate(relocation)) {
            self.follow(slice::from_ref(relocation), base);
        }
    }

    /// Take in where topics are that moved while the connection was gone.
    pub fn find(&mut self, moves: &[Relocation], base: Option<&Base>) {
        self.history.find(moves);
        self.follow(moves, base);
    }

    /// Bring what is written and what is open to where its topic is now.
    fn follow(&mut self, moves: &[Relocation], base: Option<&Base>) {
        self.outbox.relocate(moves);
        self.reading.relocate(moves);
        let open = base.map(|base| [Pane::Main, Pane::Beside].map(|it| self.written_in(it, base)));
        self.composer
            .relocate(moves, open.as_slice().as_flattened());
        self.aims.relocate(moves);
        let Some(Base::Channel(stream_id)) = base else {
            return;
        };
        let moved = |name: &String| relocation::of_topic(moves, *stream_id, name);
        let edited = self.feed.as_mut().and_then(|feed| feed.edited.as_mut());
        if let Some(edited) = edited
            && let Some(moved) = moved(edited).filter(|it| it.brings_along())
        {
            edited.clone_from(&moved.to.name);
        }
        if let Some(home) = &mut self.home
            && let Some(moved) = moved(home).filter(|it| it.brings_along() && it.stays())
        {
            home.clone_from(&moved.to.name);
        }
        let Some(moved) = self.selected_topic.as_ref().and_then(moved) else {
            return;
        };
        if moved.stays() {
            self.selected_topic = Some(moved.to.name.clone());
        } else if !self.is_writing(&Place::Topic(moved.from.clone())) {
            // What is written for it stays in sight, and goes nowhere else.
            self.close_topic();
        }
    }

    /// Leave the channel or the direct conversation that is open.
    pub fn leave(&mut self) {
        // Where something is written stays, and all else starts over.
        let aims = self.aims.iter();
        let aims = aims.map(|(id, name)| (id, Place::topic(id, name)));
        let left = aims.filter(|(_, place)| !self.is_writing(place));
        let left: Vec<i64> = left.map(|(id, _)| id).collect();
        for stream_id in left {
            self.aims.clear(stream_id);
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

/// Say for a while that a passage could not be loaded.
fn give_up(id: u64) -> Task<Message> {
    const WHILE: Duration = Duration::from_secs(8);

    Task::future(async move {
        tokio::time::sleep(WHILE).await;
        Message::GiveUp(id)
    })
}

/// Messages by one person within this many seconds share a heading.
const GROUP_SECONDS: i64 = 300;

/// The messages of a pane with the `threads` that started between them, and the
/// composer below.
#[expect(clippy::too_many_arguments, reason = "each is state of its own")]
pub fn view<'a>(
    state: &'a State,
    pane: Pane,
    open: Option<Open<'a>>,
    org: &'a org::Org,
    look: Look<'_>,
    gallery: &'a Gallery,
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
        // It is not known yet which conversation it is.
        return conversation::loading();
    }
    let span = state.span(&place);
    let threads = threads.iter().filter(|thread| {
        let span = span.as_ref();
        span.is_some_and(|span| span.contains(&thread.first.id))
    });
    let threads = threads.copied().map(Event::Began);
    let messages = if let Some(passage) = state.apart(&place) {
        match passage.load(Part::Around) {
            passage::Load::Done => {
                let known = passage.messages.iter().map(Event::Said);
                let known = known.chain(threads).collect();
                transcript(state, pane, open, known, org, look, gallery)
            }
            passage::Load::Failed => notice::failed("Couldn't load messages", Message::Reload),
            passage::Load::More | passage::Load::Loading => conversation::loading(),
        }
    } else {
        let floor = state.history.floor(&place);
        let known = state.history.messages(&base).iter();
        let known = known.filter(|message| place.shows(message) && message.id >= floor);
        let known: Vec<Event<'a>> = known.map(Event::Said).chain(threads).collect();
        let is_empty = known.is_empty() && state.outbox.shown_in(&place).next().is_none();
        match state.history.load(&place) {
            Some(Load::Failed) if is_empty => {
                notice::failed("Couldn't load messages", Message::Reload)
            }
            None | Some(Load::Loading) if is_empty => conversation::loading(),
            _ => transcript(state, pane, open, known, org, look, gallery),
        }
    };
    let unreached = state.unreached(Some(&place)).map(|_| {
        let words = "Couldn't load the message";
        conversation::unreached(words, Message::SeekAgain)
    });
    let messages = conversation::under(messages, unreached);
    // One who may not write here can still change what they wrote before.
    let written = state.written_in(pane, &base);
    let is_editing = state.composer.is_editing(&written);
    match open.is_read_only().filter(|_| !is_editing) {
        Some(reason) => conversation::read_only(messages, reason),
        None => {
            let composer = composer::view(
                &state.composer,
                pane,
                open,
                written,
                is_unrolled,
                look.several,
                |reply| match reply.sender_id {
                    Some(id) => look.names.tone(id, org.person(id)),
                    None => component::Tone::Body,
                },
            );
            let typing = typing::words(typing, &place, org);
            let typing = typing.map(|(who, what)| component::typing(who, what));
            let composer = composer.map(Message::Composer).boxed();
            conversation::with_composer(messages, typing, composer)
        }
    }
}

/// The keys of the rows that come with a message or a channel, which share a
/// list with the messages themselves.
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
    /// The topic that the messages below are in.
    Topic = 8,
    /// The same above messages on their way.
    Goal = 9,
}

/// How many bits of a key say which row it is.
const BITS: u32 = 4;

fn key(row: Row, id: i64) -> u64 {
    (id.unsigned_abs() << BITS) | row as u64
}

/// The row that a key is for, if it tells which messages are in view, and the
/// id in it.
fn row(key: u64) -> (Option<Row>, i64) {
    let kind = key & ((1 << BITS) - 1);
    let mut rows = [Row::Message, Row::Thread, Row::Welcome].into_iter();
    let row = rows.find(|row| *row as u64 == kind);
    (row, i64::try_from(key >> BITS).unwrap_or_default())
}

/// The key of a row at the start of a chat, for a test to say it is in view.
#[cfg(test)]
pub const START: u64 = Row::Welcome as u64;

/// What happened in a chat.
#[derive(Clone, Copy)]
enum Event<'a> {
    Said(&'a message::Message),
    Began(Thread<'a>),
    /// It is on its way, and below all that arrived.
    Sent(&'a Outgoing),
}

impl<'a> Event<'a> {
    /// The message, or the one that a thread began with. Their ids are in the
    /// order of time.
    fn message(self) -> &'a message::Message {
        match self {
            Self::Said(message) => message,
            Self::Began(thread) => thread.first,
            Self::Sent(outgoing) => &outgoing.message,
        }
    }

    /// The topic that it is in, or on its way to. That can have another name
    /// since the message was written.
    fn topic(self) -> &'a str {
        match self {
            Self::Sent(outgoing) => outgoing.letter.to.topic().map_or("", |it| &it.name),
            Self::Said(_) | Self::Began(_) => &self.message().topic,
        }
    }
}

fn transcript<'a>(
    state: &'a State,
    pane: Pane,
    open: Open<'a>,
    mut events: Vec<Event<'a>>,
    org: &'a org::Org,
    look: Look<'_>,
    gallery: &'a Gallery,
) -> Element<'a, Message> {
    events.sort_by_key(|event| event.message().id);
    let said = events.iter().filter_map(|event| match event {
        Event::Said(message) => Some(*message),
        Event::Began(_) | Event::Sent(_) => None,
    });
    let messages: Vec<&message::Message> = said.collect();
    let base = open.base();
    let place = state.place_in(pane, &base);
    let waiting = state.outbox.shown_in(&place).map(Event::Sent);
    // Tells the rows apart that there is one of from those of other places.
    let whole = match &base {
        Base::Channel(id) => *id,
        Base::Direct(people) => people.ids().iter().sum(),
    };
    let mut items: Vec<Item<'a, Message>> = Vec::with_capacity(events.len() + 1);
    let written = state.written_in(pane, &base);
    let is_writing = state.is_writing(&written);
    let can_write = open.is_read_only().is_none();
    let answering = state.composer.answered(&written).filter(|_| can_write);
    let passage = state.passage(&place);
    // What is between a passage and the newest messages is not here yet.
    let apart = state.apart(&place);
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
            welcome(open, &place, messages.first().copied(), org, look),
        ));
    }
    if let Some((words, on_retry)) = problem {
        items.push(conversation::item(
            key(Row::Problem, whole),
            conversation::problem(words, on_retry),
        ));
    }
    // Where more are loaded when it comes into view.
    let edge = |part, message: Option<&&message::Message>| {
        let has_more = apart.is_some_and(|it| it.load(part) == passage::Load::More);
        message.filter(|_| has_more).map(|it| it.id)
    };
    let first = edge(Part::Older, messages.first());
    let last = edge(Part::Newer, messages.last());
    // Messages from before a gap can be known as well, so more are loaded both
    // at the gap and at the first of all.
    let has_more = |it: &history::Reach| it.older == passage::Load::More;
    let gap = reach.filter(has_more).and_then(|reach| {
        let mut messages = messages.iter();
        messages.find(|it| it.id >= reach.from).map(|it| it.id)
    });
    let first = first.or(messages.first().filter(|_| gap.is_some()).map(|it| it.id));

    let is_unrolled = state.unrolls(pane);
    let heading = |topic: &str| {
        let write = can_write.then(|| Message::WriteTo(topic.to_owned()));
        let open = Message::SelectTopic(topic.to_owned());
        let line = conversation::topic(stream::topic_name(topic).to_owned(), open, write);
        let target = Target::Topic(Place::topic(whole, topic));
        context::target(line, Message::Context(target))
    };
    // Even the first day of a thread is told, as it says when that began.
    let is_thread = open.channel().is_some_and(|it| it.thread(&place).is_some());
    let mut previous: Option<&message::Message> = None;
    let mut last_thread = None;
    let mut last_topic = None;
    for event in events {
        let message = event.message();
        let is_new_day = previous.map_or(is_thread && has_oldest, |last| {
            time::day(last.timestamp) != time::day(message.timestamp)
        });
        let news = start.filter(|(_, start)| *start == message.id);
        if let Some((line, _)) = news {
            let date = is_new_day.then(|| time::date(message.timestamp, look.now));
            items.push(conversation::item(
                key(Row::New, line),
                conversation::news(date),
            ));
        } else if is_new_day {
            items.push(conversation::item(
                key(Row::Day, message.id),
                conversation::day(time::date(message.timestamp, look.now)),
            ));
        }
        if let Event::Began(thread) = event {
            let row = began(thread, state, org, look);
            items.push(conversation::item(key(Row::Thread, message.id), row));
            last_thread = Some(message.id);
            previous = Some(message);
            continue;
        }
        let outgoing = match event {
            Event::Sent(outgoing) => Some(outgoing),
            _ => None,
        };
        let topic = event.topic();
        let is_other = is_unrolled && last_topic.replace(topic) != Some(topic);
        if is_other {
            let key = match outgoing {
                Some(outgoing) => key(Row::Goal, outgoing.id.cast_signed()),
                None => key(Row::Topic, message.id),
            };
            items.push(conversation::item(key, heading(topic)));
        }
        let continues = news.is_none()
            && !is_other
            && last_thread != previous.map(|last| last.id)
            && previous.is_some_and(|last| {
                last.sender_id == message.sender_id
                    && message.timestamp.saturating_sub(last.timestamp) < GROUP_SECONDS
            });
        let is_writing =
            is_writing || outgoing.is_some_and(|it| state.is_writing(&Place::from(&it.letter.to)));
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
        let mut post = post.view(org, look).map(Message::from).boxed();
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
        },
        move |sight| Message::Scrolled {
            sight,
            last: newest,
        },
        Message::Strayed,
        Message::ScrollToEnd,
    );
    let Some(line) = state.reading.unseen(pane) else {
        return conversation::under(list, None);
    };
    let count = match line.count {
        1 => "1 new message".to_owned(),
        count => format!("{count} new messages"),
    };
    let first = state.message(line.id);
    let words = match first.map(|first| time::since(first.timestamp, look.now)) {
        Some(since) => format!("{count} since {since}"),
        None => count,
    };
    let bar = conversation::unseen(words, Message::JumpToNew, Message::MarkAsRead);
    conversation::under(list, Some(bar))
}

/// Where a thread started, with what was said in it last.
fn began<'a>(
    thread: Thread<'a>,
    state: &'a State,
    org: &'a org::Org,
    look: Look<'_>,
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
    let words = content::gist(&latest.content, server, &org.emoji.catalog.standard);
    let row = component::thread::start(
        stream::topic_name(name),
        thread::author(org, first, look.names),
        time::moment(first.timestamp, look.now),
        thread.count(),
        (
            thread::person(org, latest, look.names),
            words,
            time::ago(latest.timestamp, look.now),
        ),
        Message::SelectTopic(name.to_owned()),
        Message::ShowThreads,
    )
    .open(state.topic(Pane::Beside) == Some(name))
    .unread(tally.is_unread)
    .mentions(tally.mentions);
    let row = context::target(row, Message::Context(Target::Topic(place)));
    let sender = latest.sender_id;
    sensor(row)
        .key(sender)
        .on_show(move |_| Message::RequestAvatar(sender))
        .boxed()
}

/// What is above the `first` message of a place.
fn welcome<'a>(
    open: Open<'a>,
    place: &Place,
    first: Option<&'a message::Message>,
    org: &'a org::Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let open = match open {
        Open::Channel(open) => open,
        Open::Direct(open) => return direct::welcome(open),
    };
    if let Some(title) = open.thread(place) {
        let author = first.map(|first| {
            let person = org.person(first.sender_id);
            let name = person.map_or(&first.sender_full_name, |person| &person.full_name);
            (name.into(), look.names.tone(first.sender_id, person))
        });
        let id = first.map(|first| first.sender_id).unwrap_or_default();
        let on_press = move |reach| Message::Profile { id, reach };
        return conversation::beginning(title.to_owned(), author, on_press);
    }
    let name = &open.stream.name;
    conversation::welcome(
        open.kind,
        format!("Welcome to #{name}!"),
        format!("This is the start of the #{name} channel."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::stream::Shape;
    use crate::fixture;
    use canard_model::emoji::{Emoji, Kind};
    use ui::content::text_editor::{self, Edit};
    use ui::runtime::keyboard::key::Named;
    use ui::testing;

    use crate::app::gallery::Bitmap;
    use crate::app::name;

    /// A channel of the fake server.
    const GENERAL: i64 = 2;

    /// Apply a message, and then all that its tasks publish.
    async fn settle(chat: &mut State, client: &Client, message: Message) {
        let mut messages = vec![message];
        while let Some(message) = messages.pop() {
            let pane = chat.pane();
            let task = chat
                .update(message, Some(client), Some(&Base::Channel(GENERAL)), pane)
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

    /// The conversation that one writes in.
    fn here(chat: &State) -> Place {
        chat.place_in(chat.pane(), &Base::Channel(GENERAL))
    }

    /// Load the channel, of which this topic is the chat.
    async fn enter(chat: &mut State, client: &Client, home: &str) {
        let loaded = chat.settle(&Base::Channel(GENERAL), Some(home), Some(client));
        for message in testing::finish(loaded).await {
            settle(chat, client, message).await;
        }
    }

    fn update(chat: &mut State, message: Message) {
        let _ = chat.update(message, None, Some(&Base::Channel(GENERAL)), chat.pane());
    }

    fn text(chat: &State) -> String {
        chat.composer.draft(&here(chat)).text.text().trim().into()
    }

    fn spot(place: &Place) -> Spot {
        let place = place.clone();
        Spot {
            place,
            pane: Pane::Main,
        }
    }

    /// The only topic of a channel, "boats", with message 1 by someone.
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
            is_lost: false,
        }
    }

    /// The answer to a request for the messages of a place.
    async fn loaded(client: &Client, place: Place) -> Message {
        let page = history::load(client.clone(), place.clone()).await;
        Message::HistoryLoaded { place, page }
    }

    /// How often the server has a message with these words.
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
        settle(&mut chat, &client, typed("a **new** one")).await;
        let place = here(&chat);
        assert_eq!(place, Place::topic(GENERAL, ""));
        settle(&mut chat, &client, submit("")).await;
        assert!(text(&chat).is_empty());
        assert_eq!(chat.outbox.shown_in(&place).count(), 1);
        let newest = api::message::newest_of_topic(&client, GENERAL, "").await;
        assert_eq!(newest.unwrap().unwrap().content, "a **new** one");

        // The app hears of its own message from the event queue.
        let reload = loaded(&client, place.clone()).await;
        settle(&mut chat, &client, reload).await;
        assert_eq!(chat.outbox.shown_in(&place).count(), 0);
        let sent = chat.shown(&place).last().unwrap().clone();
        assert_eq!(sent.content, "a **new** one");

        let reaction = Message::Reactions(reactions::Message::Add {
            message_id: sent.id,
            emoji: tada(),
        });
        settle(&mut chat, &client, reaction).await;
        let reload = loaded(&client, place).await;
        settle(&mut chat, &client, reload).await;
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
        // An old thread is known already.
        let boats = loaded(&client, Place::topic(GENERAL, "boats")).await;
        settle(&mut chat, &client, boats).await;
        chat.unroll(Some(Some("")));
        assert_eq!(
            chat.shown(&whole).count(),
            0,
            "it is not known what is between"
        );
        let load = chat.settle(&base, None, Some(&client));
        for message in testing::finish(load).await {
            settle(&mut chat, &client, message).await;
        }
        let has_first = |chat: &State| chat.shown(&whole).any(|it| it.id == first);
        assert_eq!(chat.shown(&whole).count(), 50);
        assert!(!has_first(&chat));
        settle(&mut chat, &client, Message::Near(Part::Older)).await;
        assert!(has_first(&chat));
        let ids: Vec<i64> = chat.shown(&whole).map(|it| it.id).collect();
        assert!(ids.is_sorted());

        // Going to a message leads there among all of them.
        let mut chat = State::new("https://harbor.example");
        chat.unroll(Some(Some("")));
        let went = chat.go_to(spot(&whole), first, Some(&client));
        for message in testing::finish(went).await {
            settle(&mut chat, &client, message).await;
        }
        assert!(has_first(&chat));
        assert!(chat.shown(&whole).any(|it| it.topic == "tea"));
        settle(&mut chat, &client, Message::Near(Part::Newer)).await;
        assert!(chat.shown(&whole).any(|it| it.content == "line 59"));
    }

    #[tokio::test]
    async fn what_is_written_in_a_thread_goes_there_and_nowhere_else() {
        let (_server, client) = fixture::server().await;
        for pane in [Pane::Main, Pane::Beside] {
            let mut chat = chat();
            chat.home = Some(String::new());
            let _ = chat.narrow(GENERAL, "boats".into(), pane, None);
            settle(&mut chat, &client, typed("ahoy")).await;
            // Enter that was meant for the chat does nothing here.
            settle(&mut chat, &client, submit("")).await;
            assert_eq!(text(&chat), "ahoy");
            settle(&mut chat, &client, submit("boats")).await;
            let newest = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            assert_eq!(newest.unwrap().unwrap().content, "ahoy");
        }
        assert_eq!(count(&client, "ahoy").await, 2);
    }

    #[tokio::test]
    async fn a_message_that_was_not_sent_keeps_everything_and_is_sent_once() {
        let (server, client) = fixture::server().await;
        let mut chat = chat();
        let place = here(&chat);
        for (condition, words) in [("fail", "refused"), ("lost", "unanswered")] {
            server.set("sends", condition).unwrap();
            settle(&mut chat, &client, reply()).await;
            settle(&mut chat, &client, typed(words)).await;
            settle(&mut chat, &client, submit("boats")).await;
            let failed = chat.outbox.shown_in(&place).next().unwrap();
            assert!(matches!(failed.progress, outbox::Progress::Failed(_)));
            assert_eq!(failed.draft.text.text().trim(), words);
            assert!(failed.draft.reply.is_some());
            let (id, content) = (failed.id, failed.letter.content.clone());
            server.set("sends", "ok").unwrap();
            settle(&mut chat, &client, Message::Retry(id)).await;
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
            let text = chat.composer.text(&here(chat)).text();
            text.trim().to_owned()
        };
        // Nothing is lost as long as nothing changed.
        let _ = chat.edit(other.id, Pane::Main, &Base::Channel(GENERAL));
        assert_eq!(edited(&chat), "another");
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        settle(&mut chat, &client, typed(", all")).await;

        settle(&mut chat, &client, reply()).await;
        assert_eq!(edited(&chat), "ahoy, all");
        for id in [other.id, id] {
            let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
            assert_eq!(edited(&chat), "ahoy, all");
        }
        settle(&mut chat, &client, save()).await;
        assert_eq!(count(&client, "ahoy, all").await, 1);
        settle(&mut chat, &client, reply()).await;
        assert!(chat.composer.draft(&here(&chat)).reply.is_some());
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
        // Another can be open there by then.
        for next in [None, Some("lunch")] {
            let mut chat = chat();
            chat.home = Some(String::new());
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
                    Some(&client),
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
        settle(&mut chat, client, typed("a draft")).await;
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        (chat, id)
    }

    /// The words that are in sight where one writes.
    fn in_sight(chat: &State) -> String {
        let text = chat.composer.text(&here(chat)).text();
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
                settle(&mut chat, &client, typed("!")).await;
            }
            settle(&mut chat, &client, save()).await;
            assert!(!chat.composer.is_editing(&here(&chat)));
            for _ in 0..3 {
                settle(&mut chat, &client, submit("boats")).await;
            }
            assert_eq!(text(&chat), "a draft");
            assert_eq!(count(&client, "a draft").await, 0);

            // Someone who goes on to write means it.
            settle(&mut chat, &client, typed(" of mine")).await;
            settle(&mut chat, &client, submit("boats")).await;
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
        settle(&mut chat, &client, save()).await;
        tokio::time::sleep(Duration::from_millis(700)).await;
        settle(&mut chat, &client, submit("boats")).await;
        assert_eq!(count(&client, "a draft").await, 1);
    }

    #[tokio::test]
    async fn new_words_for_a_message_that_is_deleted_do_not_become_another() {
        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        settle(&mut chat, &client, typed(", all")).await;
        chat.delete_messages(&[id]);
        let place = here(&chat);
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all");
        settle(&mut chat, &client, typed(" of you")).await;
        settle(&mut chat, &client, save()).await;
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all of you");
        settle(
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
        settle(&mut chat, &client, typed(", all")).await;
        chat.relocate(
            &moved(vec![id], Topic::new(HELP, "boats")),
            Some(&Base::Channel(GENERAL)),
        );
        let place = Place::topic(HELP, "boats");
        assert!(chat.composer.is_editing(&place));
        assert_eq!(chat.composer.text(&place).text().trim(), "ahoy, all");
    }

    #[tokio::test]
    async fn an_answer_about_an_edit_that_was_left_does_not_end_the_next() {
        let (_server, client) = fixture::server().await;
        let (mut chat, id) = editing(&client).await;
        settle(&mut chat, &client, typed("!")).await;
        let saved = chat.update(
            save(),
            Some(&client),
            Some(&Base::Channel(GENERAL)),
            Pane::Main,
        );
        let late = testing::finish(saved.task).await;
        update(&mut chat, Message::Composer(composer::Message::CancelEdit));
        let _ = chat.edit(id, Pane::Main, &Base::Channel(GENERAL));
        settle(&mut chat, &client, typed(", all")).await;
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let saved = chat.update(
            save(),
            Some(&nowhere),
            Some(&Base::Channel(GENERAL)),
            Pane::Main,
        );
        for answer in late.into_iter().chain(testing::finish(saved.task).await) {
            settle(&mut chat, &client, answer).await;
            assert!(chat.composer.is_editing(&here(&chat)));
        }
        assert_eq!(in_sight(&chat), "ahoy, all", "it was not saved");
    }

    #[tokio::test]
    async fn what_is_typed_while_an_edit_is_saved_is_not_lost() {
        let (_server, client) = fixture::server().await;
        let (mut chat, _) = editing(&client).await;
        settle(&mut chat, &client, typed(", all")).await;
        let saved = chat.update(
            save(),
            Some(&client),
            Some(&Base::Channel(GENERAL)),
            Pane::Main,
        );
        settle(&mut chat, &client, typed(" of you")).await;
        for answer in testing::finish(saved.task).await {
            settle(&mut chat, &client, answer).await;
        }
        assert_eq!(count(&client, "ahoy, all").await, 1);
        assert_eq!(in_sight(&chat), "ahoy, all of you");
        settle(&mut chat, &client, save()).await;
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
                settle(&mut chat, &client, loaded).await;
            }
            let other = if open == "boats" { "ships" } else { "boats" };
            for topic in [other, open] {
                let _ = chat.narrow(GENERAL, topic.into(), Pane::Main, None);
                let index = usize::from(topic == "ships");
                let _ = chat.edit(ids[index], Pane::Main, &Base::Channel(GENERAL));
                update(&mut chat, typed("!"));
            }
            let to = Topic::new(GENERAL, "ships");
            chat.relocate(&moved(vec![ids[0]], to), Some(&Base::Channel(GENERAL)));
            // The one that was in sight stays there.
            assert_eq!(in_sight(&chat), format!("{open}!"));
            settle(&mut chat, &client, save()).await;
            assert_eq!(in_sight(&chat), format!("{other}!"));
            settle(&mut chat, &client, save()).await;
            assert!(!chat.composer.is_editing(&here(&chat)));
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
            settle(&mut chat, &client, typed("ahoy")).await;
            settle(&mut chat, &client, submit("boats")).await;
            let place = here(&chat);
            let id = chat.outbox.shown_in(&place).next().unwrap().id;
            if outcome == "unknown" {
                // Nobody answers, so it stays as it is.
                let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
                settle(&mut chat, &nowhere, Message::Edit(id)).await;
                assert_eq!(text(&chat), "");
                assert!(matches!(
                    &chat.outbox.get(id).unwrap().progress,
                    outbox::Progress::Failed(reason)
                        if reason == "Couldn't check if this was sent. Check your connection."
                ));
                // The words come back once there is an answer.
                assert!(chat.outbox.uncertain().next().is_some());
                continue;
            }
            settle(&mut chat, &client, Message::Edit(id)).await;
            assert_eq!(text(&chat), "", "it did arrive");
            assert_eq!(count(&client, "ahoy").await, 1);
            // One that did not is changed.
            let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let own = own.unwrap().unwrap().id;
            server.set("sends", "lost").unwrap();
            settle(&mut chat, &client, typed("again")).await;
            settle(&mut chat, &client, submit("boats")).await;
            let new = api::message::newest_of_topic(&client, GENERAL, "boats").await;
            let new = new.unwrap().unwrap().id;
            assert!(new > own);
            api::message::delete(&client, new).await.unwrap();
            let mut failed = chat.outbox.shown_in(&place).filter(|it| it.is_failed());
            let id = failed.next().unwrap().id;
            drop(failed);
            settle(&mut chat, &client, Message::Edit(id)).await;
            assert_eq!(text(&chat), "again");
            assert!(chat.outbox.get(id).is_none());
        }
    }

    #[tokio::test]
    async fn a_message_can_be_changed_at_once_while_there_is_no_connection() {
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut chat = chat();
        chat.learn_newest(1);
        settle(&mut chat, &nowhere, typed("ahoy")).await;
        settle(&mut chat, &nowhere, submit("boats")).await;
        assert_eq!(text(&chat), "");
        settle(&mut chat, &nowhere, Message::Edit(0)).await;
        assert_eq!(text(&chat), "ahoy");
    }

    #[tokio::test]
    async fn two_messages_with_the_same_words_do_not_stand_for_each_other() {
        // The last one did not arrive, or else both did.
        for (topics, is_whole) in [
            (["boats", "lunch"], false),
            (["boats", "boats"], false),
            (["boats", "boats"], true),
        ] {
            let (server, client) = fixture::server().await;
            let mut chat = chat();
            let newest = api::message::newest_own(&client).await.unwrap();
            chat.learn_newest(newest.unwrap());
            let mut arrived = Vec::new();
            for topic in topics {
                server.set("sends", "lost").unwrap();
                let _ = chat.narrow(GENERAL, topic.into(), Pane::Main, None);
                settle(&mut chat, &client, typed("ok")).await;
                settle(&mut chat, &client, submit(topic)).await;
                let own = api::message::newest_own(&client).await;
                arrived.extend(own.unwrap());
            }
            if !is_whole {
                let last = arrived.pop().unwrap();
                api::message::delete(&client, last).await.unwrap();
            }
            for message in
                testing::finish(chat.catch_up(&client, Some(&Base::Channel(GENERAL)))).await
            {
                settle(&mut chat, &client, message).await;
            }
            assert_eq!(chat.outbox.arrived(), &arrived.into_iter().collect());
            let failed: Vec<_> = chat.outbox.uncertain().map(|(id, _)| id).collect();
            assert_eq!(failed, if is_whole { vec![] } else { vec![1] });
            for id in failed {
                settle(&mut chat, &client, Message::Retry(id)).await;
            }
            assert_eq!(count(&client, "ok").await, 2);
        }
    }

    #[tokio::test]
    async fn the_same_words_from_before_do_not_stand_for_a_message_that_was_lost() {
        const HELP: i64 = 6;

        let (server, client) = fixture::server().await;
        let mut chat = chat();
        // Sent on another device, where the app has not looked yet.
        api::message::send(&client, HELP, "boats", "ok")
            .await
            .unwrap();
        server.set("sends", "lost").unwrap();
        settle(&mut chat, &client, typed("ok")).await;
        settle(&mut chat, &client, submit("boats")).await;
        // It did not arrive after all.
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        api::message::delete(&client, own).await.unwrap();
        let place = here(&chat);
        let id = chat.outbox.shown_in(&place).next().unwrap().id;
        settle(&mut chat, &client, Message::Retry(id)).await;
        assert_eq!(count(&client, "ok").await, 1);
    }

    #[tokio::test]
    async fn an_answer_about_an_earlier_absence_does_not_stand_for_the_next() {
        let (_server, client) = fixture::server().await;
        let mut chat = chat();
        let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        let id = id.unwrap();
        let loaded = loaded(&client, Place::topic(GENERAL, "boats")).await;
        settle(&mut chat, &client, loaded).await;
        let _ = chat.narrow(GENERAL, "boats".into(), Pane::Main, None);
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
            let action = chat.update(
                answer,
                Some(&client),
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
            if let Some(Instruction::Located { relocations, .. }) = action.instruction {
                found.extend(relocations.into_iter().map(|it| it.to.name));
            }
        }
        assert_eq!(found, ["ships"]);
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
            let narrowed = chat.narrow(GENERAL, "boats".into(), Pane::Main, Some(&client));
            // The answer can also come after the topic has its new name.
            let mut answers = testing::finish(narrowed).await;
            if is_answered {
                for answer in std::mem::take(&mut answers) {
                    settle(&mut chat, &client, answer).await;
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
                settle(&mut chat, &client, answer).await;
            }
            let ships = Place::topic(GENERAL, "ships");
            assert_eq!(here(&chat), ships);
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

    /// All of a topic moved.
    fn moved(ids: Vec<i64>, to: Topic) -> Relocation {
        Relocation {
            ids,
            from: Topic::new(GENERAL, "boats"),
            to,
            is_whole: true,
            is_lost: false,
        }
    }

    #[tokio::test]
    async fn a_message_follows_its_topic_while_it_is_on_its_way() {
        const HELP: i64 = 6;

        for (to, channel) in [("ships", GENERAL), ("ships", HELP)] {
            let (server, client) = fixture::server().await;
            server.set("sends", "fail").unwrap();
            let mut chat = chat();
            settle(&mut chat, &client, typed("ahoy")).await;
            let sent = chat.update(
                submit("boats"),
                Some(&client),
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
            let answers = testing::finish(sent.task).await;
            chat.relocate(
                &moved(vec![1], Topic::new(channel, to)),
                Some(&Base::Channel(GENERAL)),
            );
            for answer in answers {
                settle(&mut chat, &client, answer).await;
            }
            let place = Place::topic(channel, to);
            let failed = chat.outbox.shown_in(&place).next().unwrap();
            assert!(failed.is_failed());
            let id = failed.id;
            server.set("sends", "ok").unwrap();
            settle(&mut chat, &client, Message::Retry(id)).await;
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
            settle(&mut chat, &client, typed("ahoy")).await;
            let sent = chat.update(
                submit("boats"),
                Some(&client),
                Some(&Base::Channel(GENERAL)),
                Pane::Main,
            );
            let answers = testing::finish(sent.task).await;
            if is_moved {
                // Before the topic got its new name, or else after that.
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
                settle(&mut chat, &client, answer).await;
            }
            let ships = Place::topic(GENERAL, "ships");
            let id = chat.outbox.shown_in(&ships).next().unwrap().id;
            server.set("sends", "ok").unwrap();
            settle(&mut chat, &client, Message::Retry(id)).await;
            assert_eq!(count(&client, "ahoy").await, 1, "{is_moved}");
        }
    }

    #[tokio::test]
    async fn a_message_that_failed_goes_back_to_the_composer() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = chat();
        settle(&mut chat, &client, typed("ahoy")).await;
        settle(&mut chat, &client, submit("boats")).await;
        assert!(text(&chat).is_empty());
        let place = here(&chat);
        let id = chat.outbox.shown_in(&place).next().unwrap().id;
        settle(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "ahoy");
        assert_eq!(chat.outbox.shown_in(&place).count(), 0);
    }

    #[tokio::test]
    async fn a_message_that_failed_waits_while_another_is_written() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = chat();
        let place = here(&chat);
        settle(&mut chat, &client, reply()).await;
        settle(&mut chat, &client, typed("first")).await;
        settle(&mut chat, &client, submit("boats")).await;
        let id = chat.outbox.shown_in(&place).next().unwrap().id;

        // An answer to another message.
        let other = Message::StartReply(Reply {
            message_id: 2,
            sender: "Teo".into(),
            content: "Soup".into(),
            ..Default::default()
        });
        settle(&mut chat, &client, other).await;
        settle(&mut chat, &client, typed("second")).await;
        settle(&mut chat, &client, Message::Edit(id)).await;
        let answered = |chat: &State| {
            let draft = chat.composer.draft(&here(chat));
            draft.reply.as_ref().map(|it| it.message_id)
        };
        assert_eq!(text(&chat), "second");
        assert_eq!(answered(&chat), Some(2));
        assert_eq!(chat.outbox.shown_in(&place).count(), 1);

        // Once that is on its way the first can be changed, with its quote.
        settle(&mut chat, &client, submit("boats")).await;
        settle(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "first");
        assert_eq!(answered(&chat), Some(1));
    }

    #[tokio::test]
    async fn an_unanswered_message_is_found_when_the_connection_is_back() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let mut chat = chat();
        settle(&mut chat, &client, typed("ahoy")).await;
        settle(&mut chat, &client, submit("boats")).await;
        let place = here(&chat);
        for message in
            testing::finish(chat.resume(&client, Some(&Base::Channel(GENERAL)), Vec::new())).await
        {
            settle(&mut chat, &client, message).await;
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

    /// A chat with message 2, which has a thread with message 1.
    fn with_thread() -> State {
        let mut chat = chat();
        chat.home = Some(String::new());
        chat.insert_message(message::Message {
            stream_id: Some(GENERAL),
            ..fixture::message(2, 2, "", 200, "Lunch?")
        });
        chat
    }

    /// Answer the message in the chat.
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
        assert!(chat.composer.draft(&here(&chat)).reply.is_none());
        update(&mut chat, typed("for the thread"));
        // Another channel has a chat and a thread with these names too.
        chat.leave();
        chat.home = Some(String::new());
        for topic in [None, Some("boats".to_owned())] {
            chat.selected_topic = topic;
            let place = chat.place_in(Pane::Main, &Base::Channel(HELP));
            assert!(chat.composer.draft(&place).is_empty());
        }
        chat.selected_topic = None;
        assert_eq!(text(&chat), "for the chat");
        assert!(chat.composer.draft(&here(&chat)).reply.is_some());
        update(&mut chat, Message::SelectTopic("boats".into()));
        assert_eq!(text(&chat), "for the thread");
    }

    #[test]
    fn two_conversations_are_written_in_and_answered_apart() {
        let mut chat = with_thread();
        update(&mut chat, Message::SelectTopic("boats".into()));
        let main = |chat: &mut State, message| {
            let _ = chat.update(message, None, Some(&Base::Channel(GENERAL)), Pane::Main);
        };
        let written = |chat: &State, pane| {
            let draft = chat
                .composer
                .draft(&chat.place_in(pane, &Base::Channel(GENERAL)));
            (draft.text.text().trim().to_owned(), draft.reply.is_some())
        };
        main(&mut chat, typed("to all"));
        // A message is answered where it is.
        main(&mut chat, reply());
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), false));
        main(&mut chat, answer());
        update(&mut chat, typed("to the thread"));
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), true));
        assert_eq!(
            written(&chat, Pane::Beside),
            ("to the thread".into(), false)
        );

        // A picker opens where it was asked for.
        let toggle = || Message::Reactions(reactions::Message::TogglePicker(1));
        let emoji = fixture::emoji();
        let is_open =
            |chat: &State, pane| chat.reactions.picker(1, pane, &emoji, |it| it).is_some();
        main(&mut chat, toggle());
        assert!(is_open(&chat, Pane::Main) && !is_open(&chat, Pane::Beside));
        update(&mut chat, toggle());
        assert!(!is_open(&chat, Pane::Main) && is_open(&chat, Pane::Beside));

        // Each has its own way back to the latest message.
        main(&mut chat, Message::Strayed(true));
        assert!(chat.reading.is_far(Pane::Main) && !chat.reading.is_far(Pane::Beside));

        update(&mut chat, Message::Composer(composer::Message::Leave));
        assert_eq!(here(&chat), Place::topic(GENERAL, ""));
        assert!(chat.reading.is_far(Pane::Main));
        assert_eq!(written(&chat, Pane::Main), ("to all".into(), true));
    }

    #[tokio::test]
    async fn a_message_to_a_thread_beside_the_chat_is_seen_there_alone() {
        let (server, client) = fixture::server().await;
        server.set("sends", "fail").unwrap();
        let mut chat = with_thread();
        settle(&mut chat, &client, Message::SelectTopic("boats".into())).await;
        settle(&mut chat, &client, typed("ahoy")).await;
        settle(&mut chat, &client, submit("boats")).await;
        let [main, beside] =
            [Pane::Main, Pane::Beside].map(|pane| chat.place_in(pane, &Base::Channel(GENERAL)));
        assert_eq!(chat.outbox.shown_in(&main).count(), 0);
        let id = chat.outbox.shown_in(&beside).next().unwrap().id;
        // The chat can't take it either.
        let _ = chat.update(
            Message::Edit(id),
            Some(&client),
            Some(&Base::Channel(GENERAL)),
            Pane::Main,
        );
        assert!(chat.composer.draft(&main).is_empty());
        settle(&mut chat, &client, Message::Edit(id)).await;
        assert_eq!(text(&chat), "ahoy");
    }

    #[test]
    fn an_upload_ends_in_the_draft_it_was_started_from() {
        let mut chat = with_thread();
        let boats = Place::topic(GENERAL, "boats");
        // The person goes on to the chat before the picture is read.
        let pasted = Message::Composer(composer::Message::ImagePasted {
            place: boats.clone(),
            image: testing::bitmap(),
        });
        update(&mut chat, pasted);
        assert!(chat.composer.draft(&here(&chat)).attachments.is_empty());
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
    fn a_picture_that_failed_stays_when_the_text_is_sent() {
        let mut chat = chat();
        let place = here(&chat);
        let pasted = Message::Composer(composer::Message::ImagePasted {
            place: place.clone(),
            image: testing::bitmap(),
        });
        update(&mut chat, pasted);
        update(&mut chat, typed("ahoy"));
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let _ = chat.update(
            submit("boats"),
            Some(&client),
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
        assert!(chat.composer.draft(&here(&chat)).reply.is_none());
    }

    #[test]
    fn the_open_thread_and_its_draft_take_the_new_name() {
        for pane in [Pane::Main, Pane::Beside] {
            take_the_new_name(pane);
        }
    }

    fn take_the_new_name(pane: Pane) {
        let mut chat = with_thread();
        let _ = chat.narrow(GENERAL, "boats".into(), pane, None);
        update(&mut chat, reply());
        update(&mut chat, typed("Fixed"));
        chat.relocate(
            &renamed(Topic::new(GENERAL, "leaks")),
            Some(&Base::Channel(GENERAL)),
        );
        assert_eq!(chat.topic(pane), Some("leaks"));
        assert_eq!(text(&chat), "Fixed");
        assert!(chat.composer.draft(&here(&chat)).reply.is_some());
        assert_eq!(
            chat.history.messages(&Base::Channel(GENERAL))[0].topic,
            "leaks"
        );

        // It takes them to another channel, and the chat is left.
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
        let _ = chat.narrow(GENERAL, "boats".into(), Pane::Beside, None);
        update(&mut chat, typed("Fixed"));
        let lost = Relocation {
            is_lost: true,
            ..renamed(Topic::new(99, "boats"))
        };
        chat.relocate(&lost, Some(&Base::Channel(GENERAL)));
        assert_eq!(here(&chat), Place::topic(GENERAL, "boats"));
        assert_eq!(text(&chat), "Fixed");
        assert_eq!(chat.strays(GENERAL, &[]), ["boats"]);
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
        let _ = chat.settle(&Base::Channel(GENERAL), Some(""), Some(&client));
        let _ = chat.narrow(GENERAL, "boats".into(), pane, Some(&client));
        chat.relocate(
            &renamed(Topic::new(GENERAL, "leaks")),
            Some(&Base::Channel(GENERAL)),
        );
        let open = here(&chat);
        assert_eq!(open, Place::topic(GENERAL, "leaks"));
        assert_eq!(chat.history.load(&open), Some(Load::Loading));

        // The answer is from before that.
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
            assert!(known.iter().all(|it| it.topic == "leaks"));
        }
        let ready = Some(Load::Ready { has_oldest: true });
        assert_eq!(chat.history.load(&open), ready);
        assert_eq!(chat.history.load(&Place::topic(GENERAL, "boats")), None);

        // One that goes to another channel does not come back either.
        let _ = chat.narrow(GENERAL, "rope".into(), pane, Some(&client));
        let gone = Relocation {
            ids: vec![5],
            from: Topic::new(GENERAL, "rope"),
            to: Topic::new(6, "rope"),
            is_whole: true,
            is_lost: false,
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
    fn messages_that_went_while_the_connection_was_gone_leave() {
        let mut chat = chat();
        let place = here(&chat);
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
                let _ = chat.update(message, None, Some(&base), Pane::Main);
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
            let _ = chat.go_to(spot(&place), 7, Some(&nowhere));
            let around = Message::PassageLoaded {
                id: chat.history.sought.as_ref().unwrap().id,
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
    fn what_failed_to_load_is_asked_for_again() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut chat = State::new("https://harbor.example");
        let _ = chat.settle(&Base::Channel(GENERAL), Some(""), Some(&client));
        let place = here(&chat);
        assert_eq!(chat.history.load(&place), Some(Load::Loading));
        let failed = Message::HistoryLoaded {
            place: place.clone(),
            page: Err(fixture::lost()),
        };
        update(&mut chat, failed);
        assert_eq!(chat.history.load(&place), Some(Load::Failed));
        let _ = chat.update(
            Message::Reload,
            Some(&client),
            Some(&Base::Channel(GENERAL)),
            chat.pane(),
        );
        assert_eq!(chat.history.load(&place), Some(Load::Loading));
    }

    fn shown(org: &org::Org) -> testing::View<'_, Message> {
        let app = org.app.as_ref().unwrap();
        let channel = Open::Channel(open::Channel {
            stream: &org.streams[0],
            kind: conversation::Channel::Public,
            shape: Shape::of(&app.streams, org, &org.streams[0]),
            topics: app.streams.listing(org.streams[0].id).topics(),
        });
        let look = Look {
            theme: &testing::theme(),
            inks: &testing::inks(),
            names: name::Style::Plain,
            now: fixture::NOW,
            several: false,
            previews: true,
        };
        testing::view(
            view(
                &app.chat,
                Pane::Main,
                Some(channel),
                org,
                look,
                &app.gallery,
                &app.typing,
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
                    Message::RequestAvatar(_) | Message::Scrolled { .. } | Message::Strayed(_)
                )
            })
            .collect()
    }

    fn change(org: &mut org::Org, message: Message) {
        let app = org.app.as_mut().unwrap();
        let _ = app.chat.update(
            message,
            None,
            Some(&Base::Channel(fixture::OPEN)),
            Pane::Main,
        );
    }

    #[test]
    fn messages_in_a_row_share_a_heading() {
        let mut org = fixture::org();
        org.app.as_mut().unwrap().chat = State::new("https://harbor.example");
        let _ = org.settle_channel();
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
        org.update_emoji(org::emoji::Message::Named(named));
        assert!(shown(&org).find("By the :ocean:").is_err());
    }

    #[test]
    fn a_quick_emoji_is_added() {
        let mut org = fixture::org();
        let open = org.app.as_mut().unwrap();
        open.chat.reactions.favorites.record(&tada());

        let mut ui = shown(&org);
        let place = ui.find("The north light is out again.").unwrap().bounds();
        testing::hover(&mut ui, place.x + 4.0, place.y + 4.0);
        testing::settle(&mut ui);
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
        // Where a mark would be, with its hint.
        testing::hover(&mut ui, name.x + name.width + 12.0, name.center_y());
        testing::settle(&mut ui);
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
        org.app.as_mut().unwrap().chat = State::new("https://harbor.example");
        let _ = org.settle_channel();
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
        assert!(ui.find(reason).is_ok());
        assert!(ui.find("Posting in").is_err());
    }
}
