//! A forum with no topic open: a card for each of its topics, and the box
//! that finds them and starts new ones.

pub mod cards;

use std::collections::{HashMap, HashSet};

use canard_client::preview::Preview;
use canard_client::{Client, api, event_queue};
use canard_model::emoji::Emoji;
use canard_model::message;
use canard_model::reaction::Reaction;
use canard_model::stream::Stream;
use canard_model::topic::Topic;
use serde::{Deserialize, Serialize};
use ui::component::{context, forum, notice};
use ui::content::text_editor;
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use self::cards::{Cards, Post};
use crate::app::chat::content::links::{self, Link};
use crate::app::chat::{Look, Place, content, reactions, time};
use crate::app::context::Target;
use crate::app::delivery::{Failure, Letter, To};
use crate::app::gallery::{self, Gallery, Source};
use crate::app::relocation::{self, Relocation};
use crate::app::stream::layouts::{Layout, View};
use crate::app::stream::{self, Listing};
use crate::org;

/// How many cards are added each time the last one scrolls into view.
const PAGE: usize = 40;
/// The longest topic name that Zulip keeps whole.
const MAX_TITLE: usize = 60;
/// How far outside the window a card starts to load.
const AHEAD: f32 = 300.0;
/// Posts without a message for this long are listed as older ones.
const OLD: i64 = 30 * time::DAY;

/// What happens in a forum.
#[derive(Debug, Clone)]
pub enum Message {
    /// The title to find or create changed.
    Title(String),
    /// The text of the new post was edited.
    Write(text_editor::Action),
    /// Start writing a new post.
    Compose,
    /// Close the new post. What was written is dropped.
    Discard,
    /// Send the new post.
    Publish,
    /// A new post was sent, or not. The id is of the attempt.
    Published {
        id: u64,
        stream_id: i64,
        result: Result<i64, Box<Failure>>,
    },
    /// A card was pressed.
    Open(String),
    /// The card of a topic scrolled into view.
    Show(Topic),
    /// The card of a topic left the view.
    Hide(String),
    /// What a card shows was loaded, or not.
    Loaded(cards::Loaded),
    /// The last card scrolled into view.
    More,
    /// Load the names of the posts again after that failed.
    Reload,
    Pictures(gallery::Message),
    /// Show a channel in another way, or as the organization does.
    Arrange {
        stream_id: i64,
        view: Option<View>,
    },
    /// Show everyone who reacted to a message, this emoji first.
    Reactions {
        message_id: i64,
        emoji: Emoji,
    },
    /// Open a menu.
    Context(Target),
}

/// What the parent has to do.
pub enum Instruction {
    /// Open this topic of the forum.
    Open(String),
    /// A new post is there. Open it if its author still waits for that.
    Published { stream_id: i64, title: String },
    /// Load the topics of the forum again.
    Reload,
    /// Something happened to a picture. The other panes show them too.
    Pictures(gallery::Message),
    /// The start of a post arrived.
    Loaded {
        stream_id: i64,
        /// The first message, if it has a link to show.
        linked: Option<i64>,
    },
    /// Show a channel in another way, or as the organization does.
    Arrange { stream_id: i64, view: Option<View> },
    /// Show everyone who reacted to a message, this emoji first.
    Reactions { message_id: i64, emoji: Emoji },
    /// Open a menu.
    Context(Target),
}

/// The channel whose posts are listed.
#[derive(Clone, Copy)]
pub struct List<'a> {
    pub stream: &'a Stream,
    pub topics: Listing<'a>,
    pub layout: Layout,
    /// Whether the channel can be a chat instead.
    pub allows_chat: bool,
    /// The pictures that its cards show.
    pub gallery: &'a Gallery,
    /// The topic that is open beside it.
    pub open: Option<&'a str>,
}

/// The new post of a forum, whose title also filters its cards.
#[derive(Default)]
pub struct Draft {
    title: String,
    content: text_editor::Content,
    is_open: bool,
    /// Whether it was started as a thread, beside a chat.
    is_thread: bool,
    /// The attempt to send it that is under way.
    sending: Option<u64>,
    /// The letter of an attempt that may have arrived.
    uncertain: Option<Letter>,
    error: Option<String>,
}

impl Draft {
    /// The title as it was typed.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The text of the first message.
    pub fn content(&self) -> &text_editor::Content {
        &self.content
    }

    /// Why it was not sent.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether something is written below the title.
    pub fn has_words(&self) -> bool {
        !self.content.text().trim().is_empty()
    }

    /// Whether one of these topics has the title, unless that is this one.
    pub fn is_taken(&self, topics: &[Topic]) -> bool {
        let title = self.title.trim().to_lowercase();
        self.sending.is_none()
            && !title.is_empty()
            && topics
                .iter()
                .any(|topic| topic.name.to_lowercase() == title)
    }
}

/// A new post in the form that it has on disk while the app starts again.
#[derive(Serialize, Deserialize)]
pub struct Unsent {
    stream_id: i64,
    title: String,
    content: String,
    is_open: bool,
    is_thread: bool,
    uncertain: Option<Letter>,
}

/// The posts of every forum, and what is searched or written. The threads of
/// other channels start and load in the same way.
pub struct State {
    drafts: HashMap<i64, Draft>,
    pub cards: Cards,
    /// The id of the next attempt to send a post.
    next_id: u64,
    /// How many cards are laid out.
    shown: usize,
}

impl State {
    /// Start with nothing loaded.
    pub fn new() -> Self {
        Self {
            drafts: HashMap::new(),
            cards: Cards::default(),
            next_id: 0,
            shown: PAGE,
        }
    }

    /// Start at the top of another forum.
    pub fn enter(&mut self) {
        self.shown = PAGE;
        self.cards.leave();
    }

    /// What is written for a new post or thread of a channel.
    pub fn draft(&self, stream_id: i64) -> Option<&Draft> {
        self.drafts.get(&stream_id)
    }

    /// Whether a post is on its way.
    pub fn is_sending(&self) -> bool {
        self.drafts.values().any(|draft| draft.sending.is_some())
    }

    /// The posts that are written and not sent.
    pub fn unsent(&self) -> impl Iterator<Item = Unsent> {
        let drafts = self.drafts.iter();
        let drafts =
            drafts.filter(|(_, draft)| !draft.title.trim().is_empty() || draft.has_words());
        drafts.map(|(stream_id, draft)| Unsent {
            stream_id: *stream_id,
            title: draft.title.clone(),
            content: draft.content.text(),
            is_open: draft.is_open,
            is_thread: draft.is_thread,
            uncertain: draft.uncertain.clone(),
        })
    }

    /// Go on with posts that were written before the app started again.
    pub fn take_up(&mut self, posts: Vec<Unsent>) {
        for post in posts {
            let draft = Draft {
                title: post.title,
                content: text_editor::Content::with_text(post.content.trim_end()),
                is_open: post.is_open,
                is_thread: post.is_thread,
                uncertain: post.uncertain,
                ..Draft::default()
            };
            self.drafts.insert(post.stream_id, draft);
        }
    }

    /// Start a thread in a channel, or go on with the one that was started.
    pub fn begin(&mut self, stream_id: i64) {
        let draft = self.drafts.entry(stream_id).or_default();
        draft.is_thread = true;
        draft.is_open = false;
    }

    /// Have what was started as a thread of a channel be a new post, as it has
    /// posts now.
    pub fn post_drafts(&mut self, stream_id: i64) {
        let draft = self.drafts.get_mut(&stream_id);
        if let Some(draft) = draft.filter(|draft| draft.is_thread) {
            draft.is_thread = false;
            draft.is_open = !draft.title.trim().is_empty() || draft.has_words();
        }
    }

    /// Have what was started as a post be a new thread, as the channel is a
    /// chat now. Returns whether that is open. What was only searched is gone.
    pub fn thread_drafts(&mut self, stream_id: i64) -> bool {
        let draft = self.drafts.get(&stream_id);
        let Some(draft) = draft.filter(|draft| !draft.is_thread) else {
            return false;
        };
        let is_open = draft.is_open;
        if is_open {
            self.begin(stream_id);
        } else {
            self.drafts.remove(&stream_id);
        }
        is_open
    }

    /// Load where these topics of a channel start.
    pub fn seek<'a>(
        &mut self,
        stream_id: i64,
        topics: impl IntoIterator<Item = &'a Topic>,
        client: &Client,
    ) -> Task<Message> {
        let starts = self.cards.seek(stream_id, topics, client);
        starts.map(Message::Loaded)
    }

    /// React to a message.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
        stream_id: Option<i64>,
    ) -> Action<Instruction, Message> {
        // Answers of the server arrive whatever is open.
        let message = match message {
            Message::Loaded(loaded) => {
                let first = loaded.result.as_ref().ok().and_then(|it| it.first.as_ref());
                let linked = first.filter(|first| content::has_previews(first));
                let loads = Instruction::Loaded {
                    stream_id: loaded.stream_id,
                    linked: linked.map(|first| first.id),
                };
                let next = self.cards.settle(loaded, client).map(Message::Loaded);
                return Action::task(next).with_instruction(loads);
            }
            Message::Arrange { stream_id, view } => {
                return Action::instruction(Instruction::Arrange { stream_id, view });
            }
            Message::Published {
                id,
                stream_id,
                result,
            } => return self.settle(id, stream_id, result),
            message => message,
        };

        let Some(stream_id) = stream_id else {
            return Action::none();
        };
        let draft = self.drafts.entry(stream_id).or_default();
        match message {
            Message::Title(title) => {
                if draft.sending.is_none() {
                    draft.title = title.chars().take(MAX_TITLE).collect();
                    draft.error = None;
                    self.shown = PAGE;
                }
                Action::none()
            }
            Message::Write(action) => {
                if draft.sending.is_none() {
                    draft.content.perform(action);
                }
                Action::none()
            }
            Message::Compose => {
                draft.is_open = true;
                let field = if draft.title.trim().is_empty() {
                    forum::Field::Title
                } else {
                    forum::Field::Text
                };
                Action::task(forum::focus(field))
            }
            Message::Discard => {
                *draft = Draft::default();
                Action::none()
            }
            Message::Publish => {
                let title = draft.title.trim().to_owned();
                let content = draft.content.text().trim().to_owned();
                let Some(client) = client else {
                    draft.error = Some("No connection.".into());
                    return Action::none();
                };
                if content.is_empty() || draft.sending.is_some() {
                    return Action::none();
                }
                if title.is_empty() {
                    draft.error = Some("Enter a name for the thread.".into());
                    return Action::none();
                }
                if api::message::is_unnamed(&title) {
                    // It would go to the chat of the channel.
                    draft.error = Some("This name can't be used. Choose another.".into());
                    return Action::none();
                }
                let id = self.next_id;
                self.next_id += 1;
                draft.sending = Some(id);
                draft.error = None;
                // An attempt with the same words may have arrived.
                let to = To::Topic(relocation::Topic::new(stream_id, title));
                let uncertain = draft
                    .uncertain
                    .take()
                    .filter(|letter| letter.to == to && letter.content == content);
                let letter = uncertain.unwrap_or_else(|| Letter::new(to, content));
                let sent = letter.deliver(client.clone(), HashSet::new());
                Action::task(Task::perform(sent, move |result| Message::Published {
                    id,
                    stream_id,
                    result,
                }))
            }
            Message::Open(topic) => Action::instruction(Instruction::Open(topic)),
            Message::Show(shown) => {
                let cards = self.cards.show(stream_id, shown, client);
                Action::task(cards.map(Message::Loaded))
            }
            Message::Hide(name) => {
                self.cards.hide(stream_id, &name);
                Action::none()
            }
            Message::More => {
                self.shown += PAGE;
                Action::none()
            }
            Message::Reload => Action::instruction(Instruction::Reload),
            Message::Pictures(msg) => Action::instruction(Instruction::Pictures(msg)),
            Message::Reactions { message_id, emoji } => {
                Action::instruction(Instruction::Reactions { message_id, emoji })
            }
            Message::Context(target) => Action::instruction(Instruction::Context(target)),
            Message::Loaded(_) | Message::Published { .. } | Message::Arrange { .. } => {
                Action::none()
            }
        }
    }

    /// Take in how an attempt to send a post went. A draft that was started
    /// since then is left alone.
    fn settle(
        &mut self,
        id: u64,
        stream_id: i64,
        result: Result<i64, Box<Failure>>,
    ) -> Action<Instruction, Message> {
        let draft = self.drafts.get_mut(&stream_id);
        let Some(draft) = draft.filter(|draft| draft.sending == Some(id)) else {
            return Action::none();
        };
        match result {
            Ok(_) => {
                let title = draft.title.trim().to_owned();
                self.drafts.remove(&stream_id);
                Action::instruction(Instruction::Published { stream_id, title })
            }
            Err(failure) => {
                tracing::error!("Failed to send a post: {}", failure.error);
                draft.sending = None;
                draft.error = Some(failure.reason());
                draft.uncertain = failure.letter.is_uncertain.then_some(failure.letter);
                Action::none()
            }
        }
    }

    /// Learn from messages when their topics were last active.
    pub fn record<'a>(&mut self, messages: impl IntoIterator<Item = &'a message::Message>) {
        self.cards.record(messages);
    }

    /// A message was edited.
    pub fn edit_message(&mut self, id: i64, content: &str) {
        self.cards.edit(id, content);
    }

    /// Follow messages to their new topic.
    /// It `joins` another one that was there.
    pub fn relocate(
        &mut self,
        relocation: &Relocation,
        joins: bool,
        client: &Client,
    ) -> Task<Message> {
        let cards = self.cards.relocate(relocation, joins, client);
        cards.map(Message::Loaded)
    }

    /// Someone reacted to a message, or took that back.
    pub fn handle_reaction(&mut self, id: i64, reaction: Reaction, op: event_queue::reaction::Op) {
        self.cards.react(id, reaction, op);
    }

    /// Messages were deleted. Returns the channels of the cards that showed
    /// them.
    pub fn delete_messages(&mut self, ids: &[i64], client: &Client) -> (Vec<i64>, Task<Message>) {
        let (channels, cards) = self.cards.delete(ids, client);
        (channels, cards.map(Message::Loaded))
    }
}

/// The posts of a forum.
pub fn view<'a>(
    state: &'a State,
    list: List<'a>,
    org: &'a org::Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let stream = list.stream;
    let draft = state.drafts.get(&stream.id);
    let title = draft.map_or("", |draft| draft.title.as_str());
    let can_post = !stream.is_archived && !stream.is_closed;
    let hint = if can_post {
        "Search or create a post..."
    } else {
        "Search posts..."
    };
    let on_new = can_post.then_some(Message::Compose);
    let finder = forum::finder(hint, title, Message::Title, on_new);
    let finder = match draft.filter(|draft| draft.is_open && can_post) {
        Some(draft) => {
            let is_taken = draft.is_taken(list.topics.topics());
            let is_sending = draft.sending.is_some();
            let error = if is_taken {
                Some("A post with this title already exists.".into())
            } else {
                draft.error.as_deref().map(Into::into)
            };
            // Before the titles are known, this one may be taken.
            let can_post = matches!(list.topics, Listing::Known(_))
                && !is_taken
                && !is_sending
                && !title.trim().is_empty()
                && !draft.content.text().trim().is_empty();
            finder.draft(
                &draft.content,
                Message::Write,
                Message::Discard,
                can_post.then_some(Message::Publish),
                error,
            )
        }
        None => finder,
    };
    let layout = list.layout;
    let cards = cards(state, list, title, org, look);
    let others = [
        (View::Chat, forum::Layout::Chat),
        (View::Posts(Layout::List), forum::Layout::List),
        (View::Posts(Layout::Gallery), forum::Layout::Gallery),
    ];
    let others = others.into_iter().filter(|(view, _)| match view {
        View::Chat => list.allows_chat,
        View::Unrolled => false,
        View::Posts(other) => *other != layout,
    });
    let finder = others.fold(finder, |finder, (view, to)| {
        let arrange = Message::Arrange {
            stream_id: stream.id,
            view: Some(view),
        };
        finder.switch(to, arrange)
    });
    match cards {
        // A notice is as wide as the forum.
        Ok(covers) if layout == Layout::Gallery => forum::gallery(finder, covers),
        Ok(cards) => forum::list(finder, cards),
        Err(notice) => forum::list(finder, vec![notice]),
    }
}

/// The posts, or why there are none.
type Posts<'a> = Result<Vec<Element<'a, Message>>, Element<'a, Message>>;

fn cards<'a>(
    state: &'a State,
    list: List<'a>,
    title: &str,
    org: &'a org::Org,
    look: Look<'_>,
) -> Posts<'a> {
    let stream = list.stream;
    let topics = match list.topics {
        Listing::Known(topics) => topics,
        Listing::Loading => {
            return Ok(match list.layout {
                Layout::List => forum::loading(),
                Layout::Gallery => forum::loading_covers(),
            });
        }
        Listing::Failed => {
            return Err(notice::problem("Couldn't load posts.", Message::Reload));
        }
    };
    let sought = title.trim().to_lowercase();
    let mut topics: Vec<&Topic> = topics
        .iter()
        .filter(|topic| {
            stream::topic_name(&topic.name)
                .to_lowercase()
                .contains(&sought)
        })
        .collect();
    if topics.is_empty() {
        let words = if sought.is_empty() {
            "No posts yet."
        } else {
            "No posts found."
        };
        return Err(forum::nothing(words));
    }
    // Ids grow with time.
    topics.sort_by_key(|topic| std::cmp::Reverse(topic.max_id));

    let activity = |topic: &Topic| state.cards.activity(stream.id, &topic.name);
    // The newest post known to be old, after which all are.
    let first_old = topics
        .iter()
        .position(|topic| activity(topic).is_some_and(|time| look.now.saturating_sub(time) > OLD));
    let mut cards = Vec::new();
    let count = topics.len();
    let shown = topics.into_iter().take(state.shown).enumerate();
    for (index, topic) in shown {
        let card = match list.layout {
            Layout::List => {
                if first_old == Some(index) {
                    cards.push(forum::older());
                }
                let ago = activity(topic).map(|time| time::ago(time, look.now));
                card(state, list, topic, ago, org, look)
            }
            Layout::Gallery => cover(state, list, topic, org, look),
        };
        let card = attached(card, list, topic);
        cards.push(if index + 1 == state.shown && index + 1 < count {
            sensor(card)
                .key(state.shown)
                .on_show(|_| Message::More)
                .boxed()
        } else {
            card
        });
    }
    Ok(cards)
}

/// Load what a post shows while it is in sight or close to it, and give it
/// its menu.
fn attached<'a>(
    post: Element<'a, Message>,
    list: List<'a>,
    topic: &'a Topic,
) -> Element<'a, Message> {
    let target = Target::Topic(Place::topic(list.stream.id, &topic.name));
    let post = context::target(post, Message::Context(target));
    let shown = topic.clone();
    sensor(Element::from(post))
        .key(topic.name.clone())
        .anticipate(AHEAD)
        .on_show(move |_| Message::Show(shown.clone()))
        .on_hide(Message::Hide(topic.name.clone()))
        .boxed()
}

/// The pictures of a post that can be shown: its own, or else the one of the
/// first page it links to that has any.
fn pictures(gallery: &Gallery, first: &message::Message, own: &[content::Picture]) -> Vec<Source> {
    let own: Vec<Source> = own
        .iter()
        .map(|picture| Source::Upload(picture.path.clone()))
        .filter(|source| !gallery.is_missing(source))
        .collect();
    if !own.is_empty() {
        return own;
    }
    linked(gallery, first)
        .into_iter()
        .filter_map(|preview| preview.picture.clone().map(Source::Link))
        .find(|source| !gallery.is_missing(source))
        .into_iter()
        .collect()
}

/// What the server shows of the links of a post, but for those whose author
/// did not want that.
fn linked<'a>(gallery: &'a Gallery, first: &message::Message) -> Vec<&'a Preview> {
    let previews = gallery.links.of(first.id);
    if previews.is_empty() || !content::has_previews(first) {
        return Vec::new();
    }
    let mut links = links::parse(&first.content, "");
    links.retain(Link::is_refused);
    let is_refused = |it: &&Preview| links.iter().any(|link| link.is_to(&it.url));
    previews.iter().filter(|it| !is_refused(it)).collect()
}

fn show_reactions(message_id: i64, emoji: Emoji) -> Message {
    Message::Reactions { message_id, emoji }
}

/// A post of a gallery.
fn cover<'a>(
    state: &'a State,
    list: List<'a>,
    topic: &'a Topic,
    org: &'a org::Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let stream_id = list.stream.id;
    let open = Message::Open(topic.name.clone());
    let answers = state.cards.answers(stream_id, &topic.name);
    let tally = org.tally(&Place::topic(stream_id, &topic.name));
    let cover = forum::cover(stream::topic_name(&topic.name), open)
        .unread(tally.is_unread)
        .mentions(tally.mentions)
        .answers(answers.map(cards::Answers::label))
        .open(list.open == Some(&*topic.name));
    let first = match state.cards.post(stream_id, &topic.name) {
        Some(Post::Ready(Some(first))) => first,
        Some(Post::Failed | Post::Ready(None)) => {
            return cover.words("Couldn't load message.").into();
        }
        Some(Post::Loading) | None => return cover.into(),
    };
    let user = org.person(first.sender_id);
    let name = user.map_or(&first.sender_full_name, |user| &user.full_name);
    let server = &org.account.server_url;
    let (text, uploads) = content::split(&first.content, server);
    let sources = pictures(list.gallery, first, &uploads);
    let links = &list.gallery.links;
    let has_gif = uploads.iter().any(|picture| picture.path.is_gif());
    let has_video = content::has_video(&first.content, server)
        || linked(list.gallery, first).iter().any(|it| it.is_video);
    let reaction = reactions::counts(first, org, look.theme, show_reactions)
        .into_iter()
        .next();
    let cover = cover
        .author(
            name,
            look.names.tone(first.sender_id, user),
            time::ago(first.timestamp, look.now),
        )
        .moving(has_gif, has_video)
        .reaction(reaction);
    if sources.is_empty() {
        if links.is_loading(first.id) {
            return cover.into();
        }
        let words = content::snippet(&text, &org.emoji.catalog.standard);
        return cover.words(words).into();
    }
    let count = sources.len().min(forum::MOST);
    let tiles = sources.iter().take(count).enumerate();
    let tiles = tiles
        .map(|(index, source)| {
            let tile = list.gallery.tile(source, forum::corners(index, count));
            tile.map(Message::Pictures).boxed()
        })
        .collect();
    cover.pictures(tiles, sources.len() - count).into()
}

fn card<'a>(
    state: &'a State,
    list: List<'a>,
    topic: &'a Topic,
    ago: Option<String>,
    org: &'a org::Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let tally = org.tally(&Place::topic(list.stream.id, &topic.name));
    let card = forum::card(
        stream::topic_name(&topic.name),
        Message::Open(topic.name.clone()),
    )
    .activity(ago)
    .unread(tally.is_unread)
    .mentions(tally.mentions)
    .answers(
        state
            .cards
            .answers(list.stream.id, &topic.name)
            .map(cards::Answers::label),
    )
    .open(list.open == Some(&*topic.name));
    let card = match state.cards.post(list.stream.id, &topic.name) {
        Some(Post::Ready(Some(first))) => {
            let user = org.person(first.sender_id);
            let name = user.map_or(&first.sender_full_name, |user| &user.full_name);
            let server = &org.account.server_url;
            let words = content::gist(&first.content, server, &org.emoji.catalog.standard);
            let (_, uploads) = content::split(&first.content, server);
            let picture = pictures(list.gallery, first, &uploads)
                .first()
                .and_then(|picture| list.gallery.card(picture, forum::PICTURE))
                .map(|picture| picture.map(Message::Pictures).boxed());
            card.preview(name, look.names.tone(first.sender_id, user), words)
                .picture(picture)
                // They only tell: a press opens the post like the rest of its card.
                .reactions(reactions::counts(first, org, look.theme, show_reactions))
        }
        Some(Post::Failed | Post::Ready(None)) => card.missing(),
        Some(Post::Loading) | None => card,
    };
    card.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::name;
    use crate::fixture;
    use ui::content::text_editor::Edit;
    use ui::testing;

    const FORUM: i64 = 2;

    /// A client of a server that does not answer.
    fn nowhere() -> Client {
        Client::new("http://127.0.0.1:1", "a@b.example", "none")
    }

    fn write(forum: &mut State, title: &str, text: &str) {
        let paste = Edit::Paste(std::sync::Arc::new(text.to_owned()));
        for message in [
            Message::Title(title.into()),
            Message::Compose,
            Message::Write(text_editor::Action::Edit(paste)),
        ] {
            let _ = forum.update(message, None, Some(FORUM));
        }
    }

    #[test]
    fn a_post_waits_for_the_titles_that_are_taken() {
        let org = fixture::org();
        let forum_channel = fixture::channel(FORUM, "help", "");
        let mut forum = State::new();
        write(&mut forum, "Rust", "It is back.");
        let gallery = Gallery::default();
        let sent = |topics| {
            let list = List {
                stream: &forum_channel,
                topics,
                layout: Layout::List,
                allows_chat: false,
                gallery: &gallery,
                open: None,
            };
            let look = Look {
                theme: &testing::theme(),
                inks: &testing::inks(),
                names: name::Style::Plain,
                now: fixture::NOW,
                several: false,
                previews: true,
            };
            let list = view(&forum, list, &org, look);
            let mut ui = testing::view(list, (900.0, 700.0));
            ui.click("Post").unwrap();
            ui.into_messages()
                .any(|message| matches!(message, Message::Publish))
        };
        assert!(!sent(Listing::Loading));
        assert!(!sent(Listing::Failed));
        assert!(sent(Listing::Known(&[])));
    }

    #[test]
    fn a_post_that_was_not_sent_keeps_its_text() {
        let mut forum = State::new();
        write(&mut forum, "Rust", "It is back.");
        let _ = forum.update(Message::Publish, Some(&nowhere()), Some(FORUM));
        let failed = Message::Published {
            id: 0,
            stream_id: FORUM,
            result: Err(Box::new(Failure {
                letter: Letter::new(
                    To::Topic(relocation::Topic::new(FORUM, "Rust")),
                    "It is back.".into(),
                ),
                error: fixture::lost(),
            })),
        };
        assert!(
            forum
                .update(failed, None, Some(FORUM))
                .instruction
                .is_none()
        );
        let draft = &forum.drafts[&FORUM];
        assert_eq!(draft.content.text().trim(), "It is back.");
        assert!(draft.error.is_some());
    }

    #[tokio::test]
    async fn a_new_post_reaches_the_topic_that_was_typed() {
        let (_server, client) = fixture::server().await;
        const HELP: i64 = 6;
        let mut forum = State::new();
        for message in [
            Message::Title("  A gull took my lunch ".into()),
            Message::Compose,
            Message::Write(text_editor::Action::Edit(Edit::Insert('?'))),
        ] {
            let _ = forum.update(message, Some(&client), Some(HELP));
        }
        let task = forum
            .update(Message::Publish, Some(&client), Some(HELP))
            .task;
        let mut opened = None;
        for message in testing::finish(task).await {
            opened = forum.update(message, Some(&client), Some(HELP)).instruction;
        }
        let Some(Instruction::Published { title, .. }) = opened else {
            panic!("the new post opens");
        };
        assert_eq!(title, "A gull took my lunch");
        let first = api::message::first_of_topic(&client, HELP, &title)
            .await
            .unwrap();
        assert_eq!(first.unwrap().content, "?");
    }

    #[test]
    fn a_draft_started_after_cancelling_outlives_the_post_before_it() {
        let mut forum = State::new();
        write(&mut forum, "Rust", "It is back.");
        let _ = forum.update(Message::Publish, Some(&nowhere()), Some(FORUM));
        let _ = forum.update(Message::Discard, None, Some(FORUM));
        write(&mut forum, "Paint", "Which one?");
        let published = Message::Published {
            id: 0,
            stream_id: FORUM,
            result: Ok(7),
        };
        let action = forum.update(published, None, Some(FORUM));
        assert!(action.instruction.is_none());
        assert_eq!(forum.drafts[&FORUM].title, "Paint");
    }
}
