//! The context menus that a right click opens, and the dialogs that some of
//! their items open.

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
use super::sidebar::group;
use super::sidebar::layouts::{Layout, View};
use super::{Panes, activity, alerts, forum, gallery, sidebar};
use crate::org::Org;
use crate::org::alerts::Change;

use self::dialog::Dialog;

pub use request::Request;

/// The messages of the context menus.
#[derive(Debug, Clone)]
pub enum Message {
    Open(Target),
    Close,
    /// Pass a message to a conversation.
    Chat(Pane, chat::Message),
    Sidebar(sidebar::Message),
    Gallery(gallery::Message),
    Forum(forum::Message),
    Organization(super::menu::Message),
    Copy(String),
    /// Mute, unmute or follow a channel or topic.
    Mute(Place, Visibility),
    /// Change a notification setting.
    Notify(Change),
    /// Edit a message.
    Edit {
        id: i64,
        pane: Pane,
    },
    /// Insert this text into the text field of the open conversation.
    Write(String),
    /// Open a dialog that confirms the request, or asks for a new name.
    Ask(Request),
    /// A message of the dialog.
    Dialog(dialog::Message),
    Send(Request),
    Done {
        request: Request,
        result: Result<Option<clipboard::Image>, request::Failure>,
    },
}

/// What the parent has to do.
pub enum Instruction {
    /// Pass a message to a conversation.
    Chat(Pane, chat::Message),
    Sidebar(sidebar::Message),
    Gallery(gallery::Message),
    Forum(forum::Message),
    Organization(super::menu::Message),
    Mute(Place, Visibility),
    Notify(Change),
    Edit {
        id: i64,
        pane: Pane,
    },
    Write(String),
}

/// The element that a context menu is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Organization,
    /// Empty space in the channel list.
    Sidebar,
    /// One of the organization-wide views.
    Activity(activity::View),
    /// A group of channels.
    Group(group::Key),
    Channel(i64),
    Topic(Place),
    /// A direct conversation.
    Direct(People),
    /// A message, with the part of it that was clicked.
    Post {
        id: i64,
        pane: Pane,
        part: Part,
    },
    Person(i64),
    /// A user in the list of all people, where there is no text field to
    /// mention them in.
    Listed(i64),
    /// A picture that is attached to a draft.
    Attachment {
        id: u64,
        pane: Pane,
    },
    /// A message that is being sent, or that failed to send.
    Outgoing {
        id: u64,
        pane: Pane,
    },
    /// The text field of a conversation.
    Text(Pane),
}

/// The open menu and the open dialog.
#[derive(Default)]
pub struct State {
    open: Option<Target>,
    dialog: Option<Dialog>,
}

impl State {
    /// Open the menu of an element.
    pub fn open(&mut self, target: Target) {
        self.open = Some(target);
    }

    /// Close the menu.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// The open dialog, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// Apply moves of topics to the open menu and dialog.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        if let Some(Target::Topic(place)) = &mut self.open {
            place.relocate(moves);
        }
        if let Some(dialog) = &mut self.dialog {
            dialog.relocate(moves);
        }
    }

    /// Apply the new name of a channel to the open dialog.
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
    pub fn update(&mut self, message: Message, client: &Client) -> Action<Instruction, Message> {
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
            Message::Sidebar(message) => Action::instruction(Instruction::Sidebar(message)),
            Message::Gallery(message) => Action::instruction(Instruction::Gallery(message)),
            Message::Forum(message) => Action::instruction(Instruction::Forum(message)),
            Message::Organization(message) => {
                Action::instruction(Instruction::Organization(message))
            }
            Message::Mute(place, value) => Action::instruction(Instruction::Mute(place, value)),
            Message::Notify(change) => Action::instruction(Instruction::Notify(change)),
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
                let is_open = self.dialog.as_ref().is_some_and(|it| it.is_for(&request));
                match result {
                    Ok(picture) => {
                        if is_open {
                            self.dialog = None;
                        }
                        Action::task(match picture {
                            Some(picture) => clipboard::write(picture).discard(),
                            None => Task::none(),
                        })
                    }
                    Err(failure) => {
                        tracing::warn!("{}: {failure}", request.failure());
                        // Don't replace a dialog that was opened in the
                        // meantime.
                        if is_open || self.dialog.is_none() {
                            self.dialog = Some(Dialog::failed(request, failure.reason()));
                        }
                        Action::none()
                    }
                }
            }
        }
    }
}

/// Whether the signed-in user may still edit a message at the time `now`.
pub fn can_edit(org: &Org, message: &message::Message, now: i64) -> bool {
    let is_own = org
        .self_user
        .as_ref()
        .is_some_and(|user| user.id == message.sender_id);
    is_own && org.rights.edit.covers(now - message.timestamp)
}

fn send(request: Request, client: &Client) -> Task<Message> {
    let sent = request.clone().perform(client.clone());
    Task::perform(sent, move |result| Message::Done {
        request: request.clone(),
        result,
    })
}

/// The items of the open menu at the time `now`. `None` if no menu is open, or
/// if its element no longer exists.
pub fn groups<'a>(panes: &'a Panes, org: &'a Org, now: i64) -> Option<Groups<'a>> {
    let groups = match panes.context.open.as_ref()? {
        Target::Organization => super::menu::groups(panes, org)
            .into_iter()
            .map(|group| {
                let items = group.into_iter();
                items.map(|item| item.map(Message::Organization)).collect()
            })
            .collect(),
        Target::Sidebar => visibility(&panes.sidebar),
        Target::Activity(view) => {
            let hide = Message::Sidebar(sidebar::Message::Hide(*view, true));
            vec![vec![menu::item(icon::eye_off, hide_label(*view), hide)]]
        }
        Target::Group(key) => group(panes, *key),
        Target::Channel(id) => channel(panes, org, org.streams.iter().find(|it| it.id == *id)?),
        Target::Topic(place) => topic(panes, org, place, now)?,
        Target::Direct(people) => direct(org, people),
        Target::Post { id, pane, part } => {
            let message = panes.chat.message(*id)?;
            post(panes, org, message, *pane, part, now)?
        }
        Target::Person(id) => person(panes, org, *id, can_write(panes, org))?,
        Target::Listed(id) => person(panes, org, *id, false)?,
        Target::Attachment { id, pane } => {
            let remove = composer::Message::RemoveAttachment(*id);
            let remove = Message::Chat(*pane, chat::Message::Composer(remove));
            vec![vec![menu::item(icon::x, "Remove", remove)]]
        }
        Target::Outgoing { id, pane } => outgoing(panes, *id, *pane)?,
        Target::Text(pane) => text(panes, *pane)?,
    };
    groups
        .iter()
        .any(|group| !group.is_empty())
        .then_some(groups)
}

fn hide_label(view: activity::View) -> &'static str {
    match view {
        activity::View::Recent => "Hide Recent",
        activity::View::Feed => "Hide Feed",
    }
}

fn visibility<'a>(state: &sidebar::State) -> Groups<'a> {
    let muted = super::menu::muted(state.hides_muted).map(Message::Organization);
    let toggle = |view| {
        let hidden = state.hides(view);
        let hide = Message::Sidebar(sidebar::Message::Hide(view, !hidden));
        let icon = match view {
            activity::View::Recent => icon::history,
            activity::View::Feed => icon::rss,
        };
        menu::item(icon, hide_label(view), hide).checked(hidden)
    };
    let recent = toggle(activity::View::Recent);
    let feed = toggle(activity::View::Feed);
    vec![vec![muted, recent, feed]]
}

fn group<'a>(panes: &Panes, key: group::Key) -> Groups<'a> {
    let toggle = Message::Sidebar(sidebar::Message::Toggle(key));
    let toggle = if panes.sidebar.collapsed.contains(key) {
        menu::item(icon::chevron_down, "Expand", toggle)
    } else {
        menu::item(icon::chevron_up, "Collapse", toggle)
    };
    let all = Message::Organization(super::menu::Message::CollapseGroups);
    let all = menu::item(icon::chevrons_down_up, "Collapse All Groups", all);
    vec![vec![toggle, all]]
}

fn channel<'a>(panes: &Panes, org: &Org, stream: &Stream) -> Groups<'a> {
    let place = Place::channel(stream.id);
    let read = Message::Send(Request::Read(place.clone()));
    let mut choices = Vec::new();
    if !stream.is_archived {
        choices.extend(alerts::channel(org, stream));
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
    let view = view(panes, org, stream);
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

/// The submenu to show a channel as a chat, unrolled or as posts, with the
/// current view beside it. `None` if the channel can't have topics.
fn view<'a>(panes: &Panes, org: &Org, stream: &Stream) -> Option<Item<'a>> {
    use sidebar::Shape;

    if !sidebar::allows_topics(org, stream) {
        return None;
    }
    let (sidebar, layouts) = (&panes.sidebar, &panes.sidebar.layouts);
    let stream_id = stream.id;
    let allows_chat = sidebar::allows_chat(org, stream);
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
    let default = match Shape::fallback(sidebar, org, stream) {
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
    let now = match Shape::of(sidebar, org, stream) {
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

/// The menu items of a topic at the time `now`. `None` if the signed-in user is
/// no longer subscribed to its channel.
pub fn topic<'a>(panes: &Panes, org: &Org, place: &Place, now: i64) -> Option<Groups<'a>> {
    let Topic {
        stream_id: id,
        ref name,
    } = *place.as_topic()?;
    // Requests and links use the name as it is now.
    let name = panes.sidebar.listing(id).spelled(name);
    let stream = org.streams.iter().find(|stream| stream.id == id)?;
    let shape = sidebar::Shape::of(&panes.sidebar, org, stream);
    let is_beside =
        panes.sidebar.channel() == Some(id) && panes.chat.topic(Pane::Beside) == Some(name);
    let (stream_id, topic) = (id, name.clone());
    let view = if is_beside {
        let full = sidebar::Message::SelectTopic { stream_id, topic };
        menu::item(icon::maximize, "Open in Full View", Message::Sidebar(full))
    } else {
        let split = sidebar::Message::Split { stream_id, topic };
        menu::item(icon::columns, "Open in Split View", Message::Sidebar(split))
    };
    let read = Message::Send(Request::Read(place.clone()));

    let mut alerts = Vec::new();
    let mut changes = Vec::new();
    if !stream.is_archived {
        alerts = alerts::topic(org, place, stream, shape);
        let rename = |name: String| Request::Rename {
            place: place.clone(),
            name,
            is_post: shape == sidebar::Shape::Posts,
        };
        // The app only knows the loaded messages, so the server can still
        // refuse.
        let mut known = panes.chat.messages(&Base::Channel(id)).iter().rev();
        let newest = known.find(|message| message.topic == *name);
        let age = newest.map_or(0, |message| now.saturating_sub(message.timestamp));
        if org.rights.rename.covers(age) && !name.is_empty() {
            let ask = Message::Ask(rename(name.to_string()));
            changes.push(menu::item(
                icon::pencil,
                shape.word("Edit Thread", "Edit Post"),
                ask,
            ));
        }
        if org.rights.resolve.covers(age) && !name.is_empty() {
            let written = name.as_str();
            let open = written.trim_start_matches(RESOLVED).trim_start();
            changes.push(if open.len() < written.len() {
                let resolve = Message::Send(rename(open.to_owned()));
                menu::item(icon::rotate_ccw, "Mark as Unresolved", resolve)
            } else {
                let resolve = Message::Send(rename(format!("{RESOLVED} {name}")));
                menu::item(icon::circle_check, "Mark as Resolved", resolve)
            });
        }
    }
    let address = link::topic(org.client.base_url(), id, &stream.name, name.as_str());
    Some(vec![
        vec![view],
        vec![menu::item(icon::check_check, "Mark as Read", read)],
        alerts,
        changes,
        vec![menu::item(icon::link, "Copy Link", Message::Copy(address))],
    ])
}

/// The character that Zulip puts before the name of a resolved topic.
pub const RESOLVED: char = '\u{2714}';

fn post<'a>(
    panes: &'a Panes,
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
    let address = org.address_of(message)?;
    let (is_archived, can_write) = match &place {
        Place::Direct(people) => (false, org.refusal(people).is_none()),
        Place::Channel(stream_id) | Place::Topic(Topic { stream_id, .. }) => {
            let stream = org.streams.iter().find(|stream| stream.id == *stream_id)?;
            (stream.is_archived, !stream.is_closed)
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
        Part::Picture(selected) => groups.push(picture(org, selected)),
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
        let offers = panes.chat.reactions.offers(message, own, &org.emoji);
        let offers = offers
            .into_iter()
            .map(|(symbol, _, message)| (symbol, react(message)));
        groups.push(vec![menu::emoji(offers)]);
        let pick = react(reactions::Message::TogglePicker(id));
        answers.push(menu::item(icon::smile_plus, "Add Reaction", pick));
        if can_write {
            let reply = composer::Reply::to(message, org);
            let reply = Message::Chat(pane, chat::Message::StartReply(reply));
            answers.push(menu::item(icon::reply, "Reply", reply));
        }
        if can_edit(org, message, now) {
            let edit = Message::Edit { id, pane };
            answers.push(menu::item(icon::pencil, "Edit Message", edit));
        }
    }
    groups.push(answers);
    if pane == Pane::Main && panes.chat.is_unrolled() {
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

fn picture<'a>(org: &Org, selected: &gallery::Selection<upload::Path>) -> Vec<Item<'a>> {
    let path = selected.current();
    let open = Message::Gallery(gallery::Message::Open(selected.clone()));
    let browse = Message::Gallery(gallery::Message::Browse(selected.clone()));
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

/// The menu items of a direct conversation.
fn direct<'a>(org: &Org, people: &People) -> Groups<'a> {
    let place = Place::Direct(people.clone());
    let read = Message::Send(Request::Read(place));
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

/// Up to four names. If there are more, three names and the number of the
/// others.
fn names(people: &[&str]) -> String {
    const MAX: usize = 4;

    match people {
        [] => String::new(),
        [only] => (*only).to_owned(),
        _ if people.len() > MAX => {
            let more = people.len() - (MAX - 1);
            format!("{} and {more} others", people[..MAX - 1].join(", "))
        }
        [others @ .., last] => format!("{} and {last}", others.join(", ")),
    }
}

/// Whether the user can write in the open conversation.
fn can_write(panes: &Panes, org: &Org) -> bool {
    match &panes.sidebar.selected {
        None => false,
        Some(Base::Direct(open)) => org.refusal(open).is_none(),
        Some(Base::Channel(open)) => {
            let stream = org.streams.iter().find(|stream| stream.id == *open);
            stream.is_some_and(|stream| {
                let is_listed = panes.chat.pane() == Pane::Main && panes.lists(org, stream);
                !stream.is_archived && !stream.is_closed && !is_listed
            })
        }
    }
}

/// The menu items of a user, for the profile card. "Mention" is included if the
/// user can write in the open conversation.
pub fn about<'a>(panes: &Panes, org: &Org, id: i64) -> Option<Groups<'a>> {
    person(panes, org, id, can_write(panes, org))
}

fn person<'a>(panes: &Panes, org: &Org, id: i64, can_write: bool) -> Option<Groups<'a>> {
    let user = org.person(id)?;
    let direct = People::new([org.me(), id]);
    let is_open = panes.sidebar.people() == Some(&direct);
    let can_open = org.refusal(&direct).is_none() || org.direct.has(&direct);
    let write = Message::Sidebar(sidebar::Message::Direct(direct));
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

fn outgoing<'a>(panes: &Panes, id: u64, pane: Pane) -> Option<Groups<'a>> {
    let outgoing = panes.chat.outgoing(id)?;
    let words = Message::Copy(outgoing.request.content.clone());
    let copy = vec![menu::item(icon::copy, "Copy Text", words)];
    if !outgoing.is_failed() {
        return Some(vec![copy]);
    }
    let act = |message| Message::Chat(pane, message);
    let retry = menu::item(icon::rotate_ccw, "Retry", act(chat::Message::Retry(id)));
    let edit = menu::item(icon::pencil, "Edit", act(chat::Message::Edit(id)));
    let discard = menu::item(icon::trash, "Discard", act(chat::Message::Discard(id)));
    let open = panes.sidebar.selected.as_ref();
    let place = open.map(|it| panes.chat.place_in(pane, it));
    let is_writing = place.is_some_and(|place| panes.chat.is_writing(&place));
    let change = [retry].into_iter().chain((!is_writing).then_some(edit));
    Some(vec![change.collect(), copy, vec![discard.danger()]])
}

fn text<'a>(panes: &Panes, pane: Pane) -> Option<Groups<'a>> {
    use composer::Command;

    if pane == Pane::Beside {
        panes.chat.topic(pane)?;
    }
    let place = panes.chat.place_in(pane, panes.sidebar.selected.as_ref()?);
    let act = |command| {
        let place = place.clone();
        let command = composer::Message::Command { place, command };
        Message::Chat(pane, chat::Message::Composer(command))
    };
    let content = panes.chat.composer.text(&place);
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

/// The part of a message that was clicked.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// No particular part.
    Whole,
    /// The selected text.
    Selection(String),
    Link(String),
    Picture(gallery::Selection<upload::Path>),
    Reaction(Emoji),
}

type Item<'a> = menu::Item<'a, Message>;
type Groups<'a> = Vec<Vec<Item<'a>>>;
