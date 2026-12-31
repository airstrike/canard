//! The header above the conversation, with buttons for the open place.

use canard_model::topic::Name;
use ui::component::{self, Header, menu, window};
use ui::content::markdown;
use ui::{Element, Widget, icon};

use super::chat::content;
use super::direct::avatar;
use super::{Panes, activity, alerts, chat, context, search, thread};
use crate::org::Org;

/// The messages of the header.
#[derive(Debug, Clone)]
pub enum Message {
    /// Go up from a thread or a post to its channel.
    Leave,
    /// Close the topic beside the channel.
    LeaveBeside,
    /// Show or hide the member list, or the user profile, in this room.
    ToggleMembers(window::Room),
    LinkClicked(markdown::Uri),
    Search(search::Message),
    /// The filter field of Recent or Feed.
    Filter(activity::Message),
    Threads(thread::Message),
    /// Open the menu of a channel, a thread or a post.
    Context(context::Target),
    /// An item was chosen in one of the menus of the header.
    Menu(context::Message),
}

/// The header of the open place. `room` is where the member list is shown. The
/// thread list that opens below the header is at most `most` pixels high.
pub fn view<'a>(
    panes: &'a Panes,
    channel: Option<chat::Open<'a>>,
    org: &'a Org,
    settings: chat::Settings<'_>,
    room: window::Room,
    most: f32,
) -> Element<'a, Message> {
    let open = match channel {
        Some(chat::Open::Channel(open)) => open,
        Some(chat::Open::Direct(open)) => return direct(panes, open, room, settings.several),
        None => return component::header::blank(),
    };
    let chat::open::Channel { stream, kind, .. } = open;
    let topic = panes.chat.topic(chat::Pane::Main);
    let mut header = component::header(kind, &stream.name)
        .color(settings.channels.color(stream))
        .description(
            &content::prepare(&stream.description, &org.emoji.catalog.standard),
            settings.theme,
            Message::LinkClicked,
        );
    if let Some(topic) = topic {
        let title = open.title(topic).to_owned();
        header = if open.shape.is_threaded() {
            header.thread(title, Message::Leave)
        } else {
            header.topic(title, Message::Leave)
        };
    }
    if open.shape.is_threaded() && open.shape.has_topics() {
        let (names, now) = (settings.names, settings.now);
        header = header.threads(
            panes.threads.is_listed(),
            |is_open| Message::Threads(thread::Message::List(is_open)),
            move || {
                let list = thread::list(panes, open, org, names, now, most);
                list.map(Message::Threads).boxed()
            },
        );
    }
    if !stream.is_archived {
        let place = chat::Base::Channel(stream.id).narrowed(topic);
        let bell = if org.is_muted(&place) {
            icon::bell_off
        } else {
            icon::bell
        };
        let groups = match topic {
            Some(_) => vec![alerts::topic(org, &place, stream, open.shape)],
            None => alerts::channel_groups(org, stream),
        };
        header = header.choices(bell, "Notification Settings", in_menu(groups));
    }
    if let Some(topic) = topic {
        let place = chat::Place::topic(stream.id, topic);
        let groups = context::topic(panes, org, &place, settings.now);
        header = header.menu(in_menu(groups.unwrap_or_default()));
    }
    let header = with_members(header, panes, room);
    let header = with_search(header, panes, org, room);
    let target = match topic {
        Some(topic) => context::Target::Topic(chat::Place::topic(stream.id, topic)),
        None => context::Target::Channel(stream.id),
    };
    component::context::target(header, Message::Context(target)).into()
}

/// The header of Recent or Feed. `room` is where the member list is shown.
pub fn activity<'a>(
    panes: &'a Panes,
    view: activity::View,
    room: window::Room,
) -> Element<'a, Message> {
    let (mark, title) = match view {
        activity::View::Recent => (icon::history(), "Recent"),
        activity::View::Feed => (icon::rss(), "Feed"),
    };
    let field = activity::field(&panes.activity, view).map(Message::Filter);
    let header = component::header::activity(mark, title);
    with_members(header, panes, room)
        .search(field.boxed())
        .into()
}

/// Map menu items to messages of the header.
fn in_menu<'a>(
    groups: Vec<Vec<menu::Item<'a, context::Message>>>,
) -> Vec<Vec<menu::Item<'a, Message>>> {
    let groups = groups.into_iter().map(|group| {
        let items = group.into_iter();
        items.map(|item| item.map(Message::Menu)).collect()
    });
    groups.collect()
}

/// The header of a direct conversation. It includes the name of the
/// organization if there are `several`, and has a button for the user profile
/// or the member list.
fn direct<'a>(
    panes: &'a Panes,
    open: chat::open::Direct<'a>,
    room: window::Room,
    several: bool,
) -> Element<'a, Message> {
    let chat::open::Direct { people, org } = open;
    let header = component::header::direct(avatar(org, people), org.title(people))
        .detail(org.distinction(people, several));
    let header = if people.is_group() {
        with_members(header, panes, room)
    } else {
        let is_shown = panes.shows_members(room);
        let name = if is_shown {
            "Hide User Profile"
        } else {
            "Show User Profile"
        };
        let toggle = Message::ToggleMembers(room);
        header.action(icon::circle_user(), name, is_shown, toggle)
    };
    let header = with_search(header, panes, org, room);
    let target = Message::Context(context::Target::Direct(people.clone()));
    component::context::target(header, target).into()
}

/// Add the button that shows or hides the member list.
fn with_members<'a>(
    header: Header<'a, Message>,
    panes: &Panes,
    room: window::Room,
) -> Header<'a, Message> {
    let shows_members = panes.shows_members(room);
    let name = if shows_members {
        "Hide Member List"
    } else {
        "Show Member List"
    };
    let toggle = Message::ToggleMembers(room);
    header.action(icon::users(), name, shows_members, toggle)
}

/// Add the search field, or a search button if there is no room for the field.
fn with_search<'a>(
    header: Header<'a, Message>,
    panes: &'a Panes,
    org: &'a Org,
    room: window::Room,
) -> Header<'a, Message> {
    let has_room = room == window::Room::Beside && !panes.has_beside();
    if has_room {
        header.search(
            search::field(&panes.search, org)
                .map(Message::Search)
                .boxed(),
        )
    } else {
        let open = Message::Search(search::Message::Open(room));
        header.action(icon::search(), "Search", panes.search.is_shown(room), open)
    }
}

/// The header of the topic beside the channel. If the topic fills the window,
/// `is_alone`, it has a button that goes back to the channel.
pub fn beside<'a>(
    panes: &Panes,
    open: chat::open::Channel<'a>,
    org: &Org,
    is_alone: bool,
    settings: chat::Settings<'_>,
) -> Element<'a, Message> {
    let stream = open.stream;
    let name = panes.chat.topic(chat::Pane::Beside);
    let name = name.unwrap_or(Name::UNNAMED);
    let title = open.title(name).to_owned();
    let place = chat::Place::topic(stream.id, name);
    let is_thread = open.shape.is_threaded();
    let header = if is_alone {
        let color = settings.channels.color(stream);
        let header = component::header(open.kind, &stream.name).color(color);
        if is_thread {
            header.thread(title, Message::LeaveBeside)
        } else {
            header.topic(title, Message::LeaveBeside)
        }
    } else {
        component::header::beside(title, is_thread)
    };
    let header = if is_thread && !stream.is_archived {
        let bell = if org.is_muted(&place) {
            icon::bell_off
        } else {
            icon::bell
        };
        let groups = vec![alerts::topic(org, &place, stream, open.shape)];
        header.choices(bell, "Notification Settings", in_menu(groups))
    } else {
        header
    };
    let groups = context::topic(panes, org, &place, settings.now);
    let header = header.menu(in_menu(groups.unwrap_or_default()));
    let header = if is_alone {
        header
    } else {
        header.on_close("Close", Message::LeaveBeside)
    };
    let target = Message::Context(context::Target::Topic(place));
    component::context::target(header, target).into()
}
