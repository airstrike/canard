//! The menus that a right press opens, and the questions that some of their
//! items ask first.

pub mod dialog;
mod request;

use canard_client::{Client, api, link, upload};
use canard_model::emoji::Emoji;
use canard_model::message;
use canard_model::people::People;
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use ui::component::menu;
use ui::runtime::{Task, clipboard};
use ui::{Action, icon};

use super::chat::{self, Base, Pane, Place, composer, reactions};
use super::relocation::{Relocation, Topic};
use super::stream::group;
use super::stream::layouts::{Layout, View};
use super::{App, forum, gallery, hearing, stream};
use crate::org::Org;
use crate::org::hearing::Wish;

use self::dialog::Dialog;

pub use request::Request;

type Item<'a> = menu::Item<'a, Message>;
type Groups<'a> = Vec<Vec<Item<'a>>>;

/// What was pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Organization,
    /// A group of channels.
    Group(group::Key),
    Channel(i64),
    Topic(Place),
    /// A direct conversation.
    Direct(People),
    /// A message, and what of it.
    Post {
        id: i64,
        pane: Pane,
        part: Part,
    },
    Person(i64),
    /// Someone in the list of all people, where nothing can be written.
    Listed(i64),
    /// A picture that is to be sent.
    Attachment {
        id: u64,
        pane: Pane,
    },
    /// A message that is on its way.
    Outgoing {
        id: u64,
        pane: Pane,
    },
    /// The text that is being written.
    Text(Pane),
}

/// A part of a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// None in particular.
    Whole,
    /// Words that are selected.
    Selection(String),
    Link(String),
    Picture(upload::Path),
    Reaction(Emoji),
}

/// What happens in the menus.
#[derive(Debug, Clone)]
pub enum Message {
    Open(Target),
    Close,
    /// Do what a button in a conversation does.
    Chat(Pane, chat::Message),
    Stream(stream::Message),
    Gallery(gallery::Message),
    Forum(forum::Message),
    Organization(super::menu::Message),
    Copy(String),
    /// Choose how much to hear of a place.
    Hear(Place, Visibility),
    /// Choose what to be notified of.
    Wish(Wish),
    /// Change the words of a message.
    Edit {
        id: i64,
        pane: Pane,
    },
    /// Write this where the person is.
    Write(String),
    /// Ask before something is done.
    Ask(Request),
    /// Something happened in what is asked.
    Dialog(dialog::Message),
    Send(Request),
    Done {
        request: Request,
        result: Result<Option<clipboard::Image>, request::Failure>,
    },
}

/// What the parent has to do.
pub enum Instruction {
    /// Do what a button in a conversation does.
    Chat(Pane, chat::Message),
    Stream(stream::Message),
    Gallery(gallery::Message),
    Forum(forum::Message),
    Organization(super::menu::Message),
    Hear(Place, Visibility),
    Wish(Wish),
    Edit {
        id: i64,
        pane: Pane,
    },
    Write(String),
}

/// The menu that is open, and what is asked.
#[derive(Default)]
pub struct State {
    open: Option<Target>,
    dialog: Option<Dialog>,
}

impl State {
    /// Open the menu of something.
    pub fn open(&mut self, target: Target) {
        self.open = Some(target);
    }

    /// Close the menu.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// What is asked, if anything is.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// Follow a topic to where it is now.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        if let Some(Target::Topic(place)) = &mut self.open {
            place.relocate(moves);
        }
        if let Some(dialog) = &mut self.dialog {
            dialog.relocate(moves);
        }
    }

    /// Follow a channel to its new name.
    pub fn rename_channel(&mut self, stream_id: i64, name: &str) {
        if let Some(dialog) = &mut self.dialog {
            dialog.rename_channel(stream_id, name);
        }
    }

    /// Whether a menu is open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// React to a message.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        if !matches!(message, Message::Done { .. }) {
            self.open = None;
        }
        match message {
            Message::Open(target) => {
                self.open = Some(target);
                Action::none()
            }
            Message::Close => Action::none(),
            Message::Chat(pane, message) => Action::instruction(Instruction::Chat(pane, message)),
            Message::Stream(message) => Action::instruction(Instruction::Stream(message)),
            Message::Gallery(message) => Action::instruction(Instruction::Gallery(message)),
            Message::Forum(message) => Action::instruction(Instruction::Forum(message)),
            Message::Organization(message) => {
                Action::instruction(Instruction::Organization(message))
            }
            Message::Hear(place, value) => Action::instruction(Instruction::Hear(place, value)),
            Message::Wish(wish) => Action::instruction(Instruction::Wish(wish)),
            Message::Edit { id, pane } => Action::instruction(Instruction::Edit { id, pane }),
            Message::Write(words) => Action::instruction(Instruction::Write(words)),
            Message::Copy(text) => Action::task(clipboard::write(text).discard()),
            Message::Ask(request) => {
                self.dialog = Some(Dialog::new(request));
                Action::task(dialog::focus().map(Message::Dialog))
            }
            Message::Dialog(dialog::Message::Rename(name)) => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.rename(name);
                }
                Action::none()
            }
            Message::Dialog(dialog::Message::Confirm) => {
                match self.dialog.as_mut().and_then(Dialog::confirm) {
                    Some(request) => Action::task(send(request, client)),
                    None => Action::none(),
                }
            }
            Message::Dialog(dialog::Message::Dismiss) => {
                self.dialog = None;
                Action::none()
            }
            Message::Send(request) => Action::task(send(request, client)),
            Message::Done { request, result } => {
                let asked = self.dialog.as_ref().is_some_and(|it| it.is_for(&request));
                match result {
                    Ok(picture) => {
                        if asked {
                            self.dialog = None;
                        }
                        Action::task(match picture {
                            Some(picture) => clipboard::write(picture).discard(),
                            None => Task::none(),
                        })
                    }
                    Err(failure) => {
                        tracing::warn!("{}: {failure}", request.failure());
                        // A question that was asked since then stays.
                        if asked || self.dialog.is_none() {
                            self.dialog = Some(Dialog::failed(request, failure.reason()));
                        }
                        Action::none()
                    }
                }
            }
        }
    }
}

/// Whether the words of a message can still be changed by the person.
pub fn can_edit(org: &Org, message: &message::Message, now: i64) -> bool {
    let is_own = org
        .self_user
        .as_ref()
        .is_some_and(|user| user.id == message.sender_id);
    is_own && org.rights.edit.covers(now - message.timestamp)
}

fn send(request: Request, client: Option<&Client>) -> Task<Message> {
    let Some(client) = client else {
        return Task::none();
    };
    let sent = request.clone().perform(client.clone());
    Task::perform(sent, move |result| Message::Done {
        request: request.clone(),
        result,
    })
}

/// The items of the open menu at the time `now`, if one is open and what it is
/// for is still there.
pub fn groups<'a>(app: &'a App, org: &'a Org, now: i64) -> Option<Groups<'a>> {
    let groups = match app.context.open.as_ref()? {
        Target::Organization => super::menu::groups(app, org)
            .into_iter()
            .map(|group| {
                let items = group.into_iter();
                items.map(|item| item.map(Message::Organization)).collect()
            })
            .collect(),
        Target::Group(key) => group(app, *key),
        Target::Channel(id) => channel(app, org, org.streams.iter().find(|it| it.id == *id)?),
        Target::Topic(place) => topic(app, org, place, now)?,
        Target::Direct(people) => direct(org, people),
        Target::Post { id, pane, part } => {
            let message = app.chat.message(*id)?;
            post(app, org, message, *pane, part, now)?
        }
        Target::Person(id) => person(app, org, *id, can_write(app, org))?,
        Target::Listed(id) => person(app, org, *id, false)?,
        Target::Attachment { id, pane } => {
            let remove = composer::Message::RemoveAttachment(*id);
            let remove = Message::Chat(*pane, chat::Message::Composer(remove));
            vec![vec![menu::item(icon::x, "Remove", remove)]]
        }
        Target::Outgoing { id, pane } => outgoing(app, *id, *pane)?,
        Target::Text(pane) => text(app, *pane)?,
    };
    groups
        .iter()
        .any(|group| !group.is_empty())
        .then_some(groups)
}

fn group<'a>(app: &App, key: group::Key) -> Groups<'a> {
    let toggle = Message::Stream(stream::Message::Toggle(key));
    let toggle = if app.streams.collapsed.contains(key) {
        menu::item(icon::chevron_down, "Expand", toggle)
    } else {
        menu::item(icon::chevron_up, "Collapse", toggle)
    };
    let all = Message::Organization(super::menu::Message::CollapseGroups);
    let all = menu::item(icon::chevrons_down_up, "Collapse All Groups", all);
    vec![vec![toggle, all]]
}

fn channel<'a>(app: &App, org: &Org, stream: &Stream) -> Groups<'a> {
    let place = Place::channel(stream.id);
    let read = Message::Send(Request::Read(Some(place.clone())));
    let mut choices = Vec::new();
    if !stream.is_archived {
        choices.extend(hearing::channel(org, stream));
        let pin = Message::Send(Request::Pin {
            id: stream.id,
            is_pinned: !stream.is_pinned,
        });
        choices.push(if stream.is_pinned {
            menu::item(icon::pin_off, "Unpin Channel", pin)
        } else {
            menu::item(icon::pin, "Pin Channel", pin)
        });
    }
    let view = view(app, org, stream);
    let address = link::channel(org.client.base_url(), stream.id, &stream.name);
    let leave = Message::Ask(Request::Leave {
        id: stream.id,
        name: stream.name.clone(),
        is_private: stream.invite_only,
    });
    vec![
        vec![menu::item(icon::check_check, "Mark as Read", read)],
        choices,
        view.into_iter().collect(),
        vec![
            menu::item(icon::link, "Copy Link", Message::Copy(address)),
            copy_id("Copy Channel ID", stream.id),
        ],
        vec![menu::item(icon::log_out, "Leave Channel", leave).danger()],
    ]
}

/// Whether a channel is a chat, unrolled or posts, to choose from, with what it is now.
/// There is nothing to choose where it can have no topics.
fn view<'a>(app: &App, org: &Org, stream: &Stream) -> Option<Item<'a>> {
    use stream::Shape;

    if !stream::allows_topics(org, stream) {
        return None;
    }
    let (streams, layouts) = (&app.streams, &app.streams.layouts);
    let stream_id = stream.id;
    let allows_chat = stream::allows_chat(org, stream);
    let chosen = layouts.chosen(stream_id);
    let chosen = chosen.filter(|view| allows_chat || *view != View::Chat);
    let words = |view| match view {
        View::Chat => "Chat",
        View::Unrolled => "Unrolled",
        View::Posts(Layout::List) => "List",
        View::Posts(Layout::Gallery) => "Gallery",
    };
    let item = |name, view| {
        let arrange = forum::Message::Arrange { stream_id, view };
        menu::plain(name, Message::Forum(arrange)).chosen(view == chosen)
    };
    let default = match Shape::by_default(streams, org, stream) {
        Shape::Chat { .. } => Some("Chat"),
        Shape::Unrolled { .. } => Some("Unrolled"),
        Shape::Posts => Some("Posts"),
        Shape::Unknown => None,
    };
    let views = [
        View::Chat,
        View::Unrolled,
        View::Posts(Layout::List),
        View::Posts(Layout::Gallery),
    ];
    let views = views
        .into_iter()
        .filter(|view| allows_chat || *view != View::Chat)
        .map(|view| item(words(view), Some(view)));
    let default = item("Use Organization Default", None).detail(default);
    let now = match Shape::of(streams, org, stream) {
        Shape::Chat { .. } => Some(View::Chat),
        Shape::Unrolled { .. } => Some(View::Unrolled),
        Shape::Posts => Some(View::Posts(layouts.of(stream_id))),
        Shape::Unknown => None,
    };
    let groups = vec![[default].into_iter().chain(views).collect()];
    Some(menu::submenu(icon::layout_list, "View As", groups).detail(now.map(words)))
}

fn copy_id<'a>(label: &'static str, id: i64) -> Item<'a> {
    menu::item(icon::id_card, label, Message::Copy(id.to_string()))
}

/// What can be done with a topic at the time `now`, or `None` if its channel is gone.
pub fn topic<'a>(app: &App, org: &Org, place: &Place, now: i64) -> Option<Groups<'a>> {
    let Topic {
        stream_id: id,
        ref name,
    } = *place.as_topic()?;
    let name = name.as_str();
    let stream = org.streams.iter().find(|stream| stream.id == id)?;
    let shape = stream::Shape::of(&app.streams, org, stream);
    let is_in_full = app.streams.channel() == Some(id) && app.chat.topic(Pane::Main) == Some(name);
    let (stream_id, topic) = (id, name.to_owned());
    let view = if is_in_full {
        let split = stream::Message::Split { stream_id, topic };
        menu::item(icon::columns, "Open in Split View", Message::Stream(split))
    } else {
        let full = stream::Message::SelectTopic { stream_id, topic };
        menu::item(icon::maximize, "Open in Full View", Message::Stream(full))
    };
    let read = Message::Send(Request::Read(Some(place.clone())));

    let mut heard = Vec::new();
    let mut changes = Vec::new();
    if !stream.is_archived {
        heard = hearing::topic(org, place, stream, shape);
        let rename = |name: String| Request::Rename {
            place: place.clone(),
            name,
            is_post: shape == stream::Shape::Posts,
        };
        // The server decides in the end, as it knows all of the messages.
        let mut known = app.chat.messages(&Base::Channel(id)).iter().rev();
        let newest = known.find(|message| message.topic == name);
        let age = newest.map_or(0, |message| now.saturating_sub(message.timestamp));
        if org.rights.rename.covers(age) && !name.is_empty() {
            let ask = Message::Ask(rename(name.to_owned()));
            changes.push(menu::item(
                icon::pencil,
                shape.word("Edit Thread", "Edit Post"),
                ask,
            ));
        }
        if org.rights.resolve.covers(age) && !name.is_empty() {
            let open = name.trim_start_matches(RESOLVED).trim_start();
            changes.push(if open.len() < name.len() {
                let resolve = Message::Send(rename(open.to_owned()));
                menu::item(icon::rotate_ccw, "Mark as Unresolved", resolve)
            } else {
                let resolve = Message::Send(rename(format!("{RESOLVED} {name}")));
                menu::item(icon::circle_check, "Mark as Resolved", resolve)
            });
        }
    }
    let address = link::topic(org.client.base_url(), id, &stream.name, name);
    Some(vec![
        vec![view],
        vec![menu::item(icon::check_check, "Mark as Read", read)],
        heard,
        changes,
        vec![menu::item(icon::link, "Copy Link", Message::Copy(address))],
    ])
}

/// What Zulip puts before the name of a topic that is resolved.
pub const RESOLVED: char = '\u{2714}';

fn post<'a>(
    app: &'a App,
    org: &'a Org,
    message: &'a message::Message,
    pane: Pane,
    part: &Part,
    now: i64,
) -> Option<Groups<'a>> {
    let id = message.id;
    let place = match Base::of(message)? {
        Base::Channel(id) => Place::topic(id, &message.topic),
        Base::Direct(people) => Place::Direct(people),
    };
    let server = org.client.base_url();
    let (is_archived, can_write, address) = match &place {
        Place::Direct(people) => {
            let can_write = org.refusal(people).is_none();
            (false, can_write, link::direct(server, people, id))
        }
        Place::Channel(stream_id) | Place::Topic(Topic { stream_id, .. }) => {
            let stream = org.streams.iter().find(|stream| stream.id == *stream_id)?;
            let topic = &message.topic;
            let address = link::message(server, *stream_id, &stream.name, topic, id);
            (stream.is_archived, !stream.is_closed, address)
        }
    };
    let own = org.self_user.as_ref().map(|user| user.id);
    let react = |message| Message::Chat(pane, chat::Message::Reactions(message));

    let mut groups: Groups<'a> = Vec::new();
    match part {
        Part::Whole => {}
        Part::Selection(words) => {
            groups.push(vec![menu::item(
                icon::copy,
                "Copy",
                Message::Copy(words.clone()),
            )]);
        }
        Part::Link(address) => groups.push(link(org, pane, address)),
        Part::Picture(path) => groups.push(picture(org, path)),
        Part::Reaction(emoji) => {
            let of_it = message.reactions.iter();
            let people: Vec<&str> = of_it
                .filter(|reaction| reaction.emoji().is_same(emoji))
                .map(|reaction| org.name_of(reaction.user_id).unwrap_or("Someone"))
                .collect();
            if people.is_empty() {
                return None;
            }
            groups.push(vec![menu::note(names(&people))]);
            if !is_archived {
                let toggle = reactions::toggle(message, emoji.clone(), own);
                let toggle = match toggle {
                    reactions::Message::Remove { .. } => {
                        menu::item(icon::x, "Remove Reaction", react(toggle))
                    }
                    _ => menu::item(icon::plus, "Add Reaction", react(toggle)),
                };
                groups.push(vec![toggle]);
            }
            return Some(groups);
        }
    }

    let is_own = own == Some(message.sender_id);
    let age = now.saturating_sub(message.timestamp);
    let mut answers = Vec::new();
    if !is_archived {
        let offers = app.chat.reactions.offers(message, own, &org.emoji);
        let offers = offers
            .into_iter()
            .map(|(symbol, _, message)| (symbol, react(message)));
        groups.push(vec![menu::emoji(offers)]);
        let pick = react(reactions::Message::TogglePicker(id));
        answers.push(menu::item(icon::smile_plus, "Add Reaction", pick));
        if can_write {
            let reply = composer::Reply {
                message_id: id,
                sender: org
                    .name_of(message.sender_id)
                    .unwrap_or(&message.sender_full_name)
                    .to_owned(),
                content: message.content.clone(),
            };
            let reply = Message::Chat(pane, chat::Message::StartReply(reply));
            answers.push(menu::item(icon::reply, "Reply", reply));
        }
        if can_edit(org, message, now) {
            let edit = Message::Edit { id, pane };
            answers.push(menu::item(icon::pencil, "Edit Message", edit));
        }
    }
    groups.push(answers);
    if pane == Pane::Main && app.chat.is_unrolled() {
        let open = chat::Message::SelectTopic(message.topic.clone());
        let open = Message::Chat(pane, open);
        groups.push(vec![menu::item(icon::spool, "Open Thread", open)]);
    }

    let content = Message::Copy(message.content.clone());
    groups.push(vec![
        menu::item(icon::copy, "Copy Text", content),
        menu::item(icon::link, "Copy Message Link", Message::Copy(address)),
        copy_id("Copy Message ID", id),
    ]);

    let is_starred = message.flags.iter().any(|flag| flag == "starred");
    let star = Message::Send(Request::Star {
        id,
        is_starred: !is_starred,
    });
    let mut marks = vec![if is_starred {
        menu::item(icon::star_off, "Unstar Message", star)
    } else {
        menu::item(icon::star, "Star Message", star)
    }];
    if api::flag::can_unread(&org.client) {
        let unread = Message::Send(Request::Unread { place, id });
        marks.push(menu::item(icon::mail, "Mark as Unread", unread));
    }
    groups.push(marks);

    let can_delete = org.rights.delete_any || is_own && org.rights.delete.covers(age);
    if can_delete && !is_archived {
        let delete = Message::Ask(Request::Delete(id));
        groups.push(vec![
            menu::item(icon::trash, "Delete Message", delete).danger(),
        ]);
    }
    Some(groups)
}

fn link<'a>(org: &Org, pane: Pane, address: &str) -> Vec<Item<'a>> {
    let open = Message::Chat(pane, chat::Message::LinkClicked(address.to_owned()));
    let whole = org.client.resolve(address);
    let whole = whole.map_or_else(|| address.to_owned(), |url| url.to_string());
    vec![
        menu::item(icon::external_link, "Open Link", open),
        menu::item(icon::link, "Copy Link", Message::Copy(whole)),
    ]
}

fn picture<'a>(org: &Org, path: &upload::Path) -> Vec<Item<'a>> {
    let open = Message::Gallery(gallery::Message::Open(path.clone()));
    let browse = Message::Gallery(gallery::Message::Browse(path.clone()));
    let copy = Message::Send(Request::CopyPicture(path.clone()));
    let save = Message::Send(Request::SavePicture(path.clone()));
    let mut items = vec![
        menu::item(icon::maximize, "Open Image", open),
        menu::item(icon::image, "Copy Image", copy),
        menu::item(icon::download, "Save Image", save),
    ];
    if let Some(url) = org.client.resolve(&path.link()) {
        let copy = Message::Copy(url.to_string());
        items.push(menu::item(icon::link, "Copy Image Link", copy));
    }
    items.push(menu::item(icon::external_link, "Open in Browser", browse));
    items
}

/// What can be done with a direct conversation.
fn direct<'a>(org: &Org, people: &People) -> Groups<'a> {
    let place = Place::Direct(people.clone());
    let read = Message::Send(Request::Read(Some(place)));
    let mut names = vec![menu::item(
        icon::copy,
        if people.is_group() {
            "Copy Names"
        } else {
            "Copy Name"
        },
        Message::Copy(org.title(people)),
    )];
    names.extend(org.partner(people).map(|id| copy_id("Copy User ID", id)));
    vec![
        vec![menu::item(icon::check_check, "Mark as Read", read)],
        names,
    ]
}

/// Up to four people, and how many more there are.
fn names(people: &[&str]) -> String {
    const MOST: usize = 4;

    match people {
        [] => String::new(),
        [only] => (*only).to_owned(),
        _ if people.len() > MOST => {
            let more = people.len() - (MOST - 1);
            format!("{} and {more} others", people[..MOST - 1].join(", "))
        }
        [others @ .., last] => format!("{} and {last}", others.join(", ")),
    }
}

/// Whether something can be written in what is open.
fn can_write(app: &App, org: &Org) -> bool {
    match &app.streams.selected {
        None => false,
        Some(Base::Direct(open)) => org.refusal(open).is_none(),
        Some(Base::Channel(open)) => {
            let stream = org.streams.iter().find(|stream| stream.id == *open);
            stream.is_some_and(|stream| {
                let is_listed = app.chat.pane() == Pane::Main && app.lists(org, stream);
                !stream.is_archived && !stream.is_closed && !is_listed
            })
        }
    }
}

/// What can be done with someone, who can be mentioned where one `can_write`.
/// The items for a person where they are told of, and not in a menu that is open.
pub fn about<'a>(app: &App, org: &Org, id: i64) -> Option<Groups<'a>> {
    person(app, org, id, can_write(app, org))
}

fn person<'a>(app: &App, org: &Org, id: i64, can_write: bool) -> Option<Groups<'a>> {
    let user = org.person(id)?;
    let direct = People::new([org.me(), id]);
    let is_open = app.streams.people() == Some(&direct);
    let can_open = org.refusal(&direct).is_none() || org.direct.has(&direct);
    let write = Message::Stream(stream::Message::Converse(direct));
    let write = menu::item(icon::message_circle, "Message", write);
    let write = (can_open && !is_open).then_some(write);
    let name = &user.full_name;
    let is_shared = org.users.iter().filter(|it| it.full_name == *name).count() > 1;
    let words = if is_shared {
        format!("@**{name}|{id}**")
    } else {
        format!("@**{name}**")
    };
    let mention = menu::item(icon::at_sign, "Mention", Message::Write(words));
    Some(vec![
        write
            .into_iter()
            .chain(can_write.then_some(mention))
            .collect(),
        vec![
            menu::item(
                icon::copy,
                "Copy Name",
                Message::Copy(user.full_name.clone()),
            ),
            copy_id("Copy User ID", id),
        ],
    ])
}

fn outgoing<'a>(app: &App, id: u64, pane: Pane) -> Option<Groups<'a>> {
    let outgoing = app.chat.outgoing(id)?;
    let words = Message::Copy(outgoing.letter.content.clone());
    let copy = vec![menu::item(icon::copy, "Copy Text", words)];
    if !outgoing.is_failed() {
        return Some(vec![copy]);
    }
    let act = |message| Message::Chat(pane, message);
    let retry = menu::item(icon::rotate_ccw, "Retry", act(chat::Message::Retry(id)));
    let edit = menu::item(icon::pencil, "Edit", act(chat::Message::Edit(id)));
    let discard = menu::item(icon::trash, "Discard", act(chat::Message::Discard(id)));
    let open = app.streams.selected.as_ref();
    let place = open.map(|it| app.chat.place_in(pane, it));
    let is_writing = place.is_some_and(|place| app.chat.is_writing(&place));
    let change = [retry].into_iter().chain((!is_writing).then_some(edit));
    Some(vec![change.collect(), copy, vec![discard.danger()]])
}

fn text<'a>(app: &App, pane: Pane) -> Option<Groups<'a>> {
    use composer::Command;

    if pane == Pane::Beside {
        app.chat.topic(pane)?;
    }
    let place = app.chat.place_in(pane, app.streams.selected.as_ref()?);
    let act = |command| {
        let place = place.clone();
        let command = composer::Message::Command { place, command };
        Message::Chat(pane, chat::Message::Composer(command))
    };
    let content = app.chat.composer.text(&place);
    let mut items = Vec::new();
    if content.selection().is_some() {
        items.push(menu::item(icon::scissors, "Cut", act(Command::Cut)));
        items.push(menu::item(icon::copy, "Copy", act(Command::Copy)));
    }
    items.push(menu::item(
        icon::clipboard_paste,
        "Paste",
        act(Command::Paste),
    ));
    let mut groups = vec![items];
    if !content.is_empty() {
        let all = act(Command::SelectAll);
        groups.push(vec![menu::item(icon::text_select, "Select All", all)]);
    }
    Some(groups)
}
