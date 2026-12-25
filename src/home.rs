//! The Direct Messages page, with the conversations of all organizations.

pub mod people;
pub mod picker;

use std::cmp::Reverse;
use std::collections::HashSet;

use canard_model::people::People;
use ui::component::switcher::Step;
use ui::component::{context, direct, lines, organization, window};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget, icon};

use crate::org::{self, Org};
use crate::panes::context::Target;
use crate::panes::direct::avatar;
use crate::shortcut;

/// The name of the page.
pub const NAME: &str = "Direct Messages";

/// A direct conversation and its organization. The same person can be in two
/// organizations, and has a conversation in each.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Conversation {
    pub org: org::Id,
    pub people: People,
}

/// A message of the page.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show the page with what was last open on it.
    Enter,
    /// Open the People page.
    People,
    Open(Conversation),
    /// Open the quick switcher.
    Find,
    /// Open the dialog to start a new conversation.
    Compose,
    /// The list of conversations was scrolled.
    Scrolled(f32),
    Picker(picker::Message),
    Page(people::Message),
    /// Open the context menu of something in an organization.
    Menu(org::Id, Target),
    /// This user scrolled into view, so load the avatar.
    Seen(org::Id, i64),
}

/// An instruction for the parent.
pub enum Instruction {
    /// Open the quick switcher.
    Find,
    /// Focus the composer of the open conversation.
    Write,
    Menu(org::Id, Target),
    /// Load the avatar of a user.
    RequestAvatar(org::Id, i64),
}

/// The state of the page.
#[derive(Debug, Default)]
pub struct State {
    /// Whether this page is shown instead of an organization.
    is_shown: bool,
    /// The open conversation. `None` for the People page.
    open: Option<Conversation>,
    page: people::State,
    picker: Option<picker::State>,
    /// The scroll position of the list of conversations.
    scrolled: f32,
}

impl State {
    /// Create the state with what was open before a restart.
    pub fn new(is_shown: bool, open: Option<Conversation>) -> Self {
        Self {
            is_shown,
            open,
            ..Self::default()
        }
    }

    /// Whether this page is shown instead of an organization.
    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// Whether the People page is shown.
    pub fn is_people(&self) -> bool {
        self.is_shown && self.open.is_none()
    }

    /// The open conversation, even if an organization is shown instead of this
    /// page.
    pub fn open(&self) -> Option<&Conversation> {
        self.open.as_ref()
    }

    /// The open conversation, if this page is shown.
    pub fn shown(&self) -> Option<&Conversation> {
        self.open.as_ref().filter(|_| self.is_shown)
    }

    /// The dialog to start a new conversation, while it is open.
    pub fn picker(&self) -> Option<&picker::State> {
        self.picker.as_ref()
    }

    /// Show this page with a conversation.
    pub fn go_to(&mut self, conversation: Conversation) {
        self.is_shown = true;
        self.open = Some(conversation);
    }

    /// Hide this page, because an organization is shown instead.
    pub fn leave(&mut self) {
        self.is_shown = false;
        self.picker = None;
    }

    /// Close the dialog to start a new conversation.
    pub fn close_picker(&mut self) {
        self.picker = None;
    }

    /// Close what belongs to an organization that was removed.
    pub fn forget(&mut self, id: org::Id) {
        self.open.take_if(|open| open.org == id);
        if let Some(picker) = &mut self.picker {
            picker.forget(id);
        }
    }

    /// Close the open conversation if the signed-in user turns out not to be
    /// part of it. Otherwise, they could send a message to people they didn't
    /// mean to write to.
    pub fn check(&mut self, orgs: &[Org]) {
        self.open.take_if(|open| {
            let org = orgs.iter().find(|org| org.id == open.org);
            org.is_some_and(|org| org.self_user.is_some() && !org.is_in(&open.people))
        });
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Enter => {
                self.is_shown = true;
                Action::none()
            }
            Message::People => {
                self.is_shown = true;
                self.open = None;
                Action::none()
            }
            Message::Open(conversation) => {
                self.go_to(conversation);
                Action::instruction(Instruction::Write)
            }
            Message::Find => Action::instruction(Instruction::Find),
            Message::Compose => {
                let (picker, focused) = picker::State::new();
                self.picker = Some(picker);
                Action::task(focused.map(Message::Picker))
            }
            Message::Scrolled(scrolled) => {
                self.scrolled = scrolled;
                Action::none()
            }
            Message::Picker(message) => {
                let Some(picker) = &mut self.picker else {
                    return Action::none();
                };
                let action = picker.update(message);
                let task = action.task.map(Message::Picker);
                match action.instruction {
                    Some(picker::Instruction::Open(conversation)) => {
                        self.picker = None;
                        self.go_to(conversation);
                        Action::task(task).with_instruction(Instruction::Write)
                    }
                    Some(picker::Instruction::Close) => {
                        self.picker = None;
                        Action::task(task)
                    }
                    Some(picker::Instruction::RequestAvatar(org, id)) => {
                        Action::task(task).with_instruction(Instruction::RequestAvatar(org, id))
                    }
                    None => Action::task(task),
                }
            }
            Message::Page(message) => match self.page.update(message) {
                Some(people::Instruction::Open(conversation)) => {
                    self.go_to(conversation);
                    Action::instruction(Instruction::Write)
                }
                Some(people::Instruction::Menu(org, target)) => {
                    Action::instruction(Instruction::Menu(org, target))
                }
                Some(people::Instruction::RequestAvatar(org, id)) => {
                    Action::instruction(Instruction::RequestAvatar(org, id))
                }
                Some(people::Instruction::Scroll) => {
                    Action::task(ui::component::lines::to_top(people::LIST))
                }
                None => Action::none(),
            },
            Message::Menu(org, target) => Action::instruction(Instruction::Menu(org, target)),
            Message::Seen(org, id) => Action::instruction(Instruction::RequestAvatar(org, id)),
        }
    }
}

/// A conversation in the list.
struct Listed<'a> {
    org: &'a Org,
    people: People,
}

impl Listed<'_> {
    fn conversation(&self) -> Conversation {
        Conversation {
            org: self.org.id,
            people: self.people.clone(),
        }
    }

    fn menu(&self) -> Message {
        Message::Menu(self.org.id, Target::Direct(self.people.clone()))
    }
}

/// The conversations of all organizations, sorted by newest message. Those
/// without a message come first: they are open or have a draft. Conversations
/// of a user id that the signed-in user no longer has are left out.
fn conversations<'a>(state: &State, orgs: &'a [Org]) -> Vec<Listed<'a>> {
    let mut started = Vec::new();
    let mut recent = Vec::new();
    for org in orgs {
        let dated = org.direct.dated();
        let known: HashSet<&People> = dated.iter().map(|(people, _)| people).collect();
        let open = state.open.iter().filter(|open| open.org == org.id);
        let written = org.panes.iter().flat_map(|panes| panes.chat.people());
        let mut new: Vec<&People> = Vec::new();
        let begun = open.map(|open| &open.people).chain(written);
        for people in begun.filter(|people| org.is_in(people)) {
            if !known.contains(people) && !new.contains(&people) {
                new.push(people);
            }
        }
        let new = new.into_iter().cloned();
        started.extend(new.map(|people| Listed { org, people }));
        let dated = dated.into_iter();
        recent.extend(dated.map(|(people, time)| (time, Listed { org, people })));
    }
    // The sort is stable, so conversations of one organization with the same
    // time keep their order.
    recent.sort_by_key(|(time, _)| Reverse(*time));
    let recent = recent.into_iter().map(|(_, listed)| listed);
    started.into_iter().chain(recent).collect()
}

/// The conversation above or below the open one in the list. With
/// `only_unread`, the next one with unread messages.
pub fn next(state: &State, orgs: &[Org], step: Step, only_unread: bool) -> Option<Conversation> {
    let mut listed = conversations(state, orgs);
    let open = state.open.as_ref();
    let at = listed
        .iter()
        .position(|it| Some(&it.conversation()) == open);
    let is_wanted = |it: &Listed<'_>| !only_unread || it.org.unread.count(&it.people) > 0;
    let wanted: Vec<bool> = listed.iter().map(is_wanted).collect();
    let next = shortcut::next(&wanted, at, step)?;
    Some(listed.swap_remove(next).conversation())
}

/// Scroll the list so that the open conversation is visible.
pub fn reveal(state: &State, orgs: &[Org]) -> Task<Message> {
    let mut listed = conversations(state, orgs).into_iter();
    let position = listed.position(|it| Some(&it.conversation()) == state.open.as_ref());
    position.map_or_else(Task::none, direct::reveal)
}

/// The tiles at the top of the rail: the one for this page, and one for each
/// conversation with unread messages.
pub fn tiles<'a>(state: &State, orgs: &'a [Org]) -> Vec<Element<'a, Message>> {
    /// The most conversations to show, to leave room for the organizations.
    const MAX: usize = 8;

    let count = orgs.iter().map(|org| org.unread.direct()).sum::<usize>();
    let place = organization::icon(icon::messages_square(), NAME)
        .active(state.is_shown)
        .unread(count > 0)
        .mentions(count)
        .on_press(Message::Enter);
    let mut tiles = vec![place.into()];
    if count == 0 {
        return tiles;
    }
    let unread = conversations(state, orgs).into_iter().filter_map(|it| {
        let count = it.org.unread.count(&it.people);
        (count > 0).then_some((it, count))
    });
    for (listed, count) in unread.take(MAX) {
        let Listed { org, people } = &listed;
        let title = org.title(people);
        let name = match org.distinction(people, orgs.len() > 1) {
            Some(distinction) => format!("{title} \u{b7} {distinction}"),
            None => title,
        };
        let tile = organization::conversation(avatar(org, people).alone(), name)
            .unread(true)
            .mentions(count)
            .on_press(Message::Open(listed.conversation()));
        let tile = context::target(tile, listed.menu());
        tiles.push(seen(org, people, tile.into()));
    }
    tiles
}

/// Load the avatar for a conversation as soon as `content` is visible.
fn seen<'a>(org: &Org, people: &People, content: Element<'a, Message>) -> Element<'a, Message> {
    let unknown = org.partner(people);
    match unknown.filter(|id| !org.avatar_cache.contains_key(id)) {
        Some(id) => {
            let org = org.id;
            sensor(content)
                .key((org, id))
                .on_show(move |_| Message::Seen(org, id))
                .boxed()
        }
        None => content,
    }
}

/// The sidebar with the People page and the conversations.
pub fn sidebar<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    let conversations = conversations(state, orgs);
    let list = lines(
        conversations.len(),
        direct::HEIGHT,
        move |index| row(state, &conversations[index], orgs.len() > 1),
        state.scrolled,
        Message::Scrolled,
    );
    let is_page = state.open.is_none();
    let list = list.id(direct::LIST).above(direct::ABOVE, move || {
        direct::above([
            direct::page(icon::users(), "People", is_page, Message::People),
            direct::heading(NAME, Message::Compose),
        ])
    });
    let find = direct::finder("Find or start a conversation", Message::Find);
    window::directory(find, list.into())
}

/// A row in the list of conversations. It shows the organization if there are
/// `several`, and the email address if another user has the same name.
fn row<'a>(state: &State, listed: &Listed<'a>, several: bool) -> Element<'a, Message> {
    let Listed { org, people } = listed;
    let title = org.title(people);
    let title = if org.is_alone(people) {
        format!("{title} (you)")
    } else {
        title
    };
    let members = people.ids().len();
    let members = people.is_group().then(|| format!("{members} Members"));
    let distinction = org.distinction(people, several);
    let detail: Vec<String> = members.into_iter().chain(distinction).collect();
    let detail = (!detail.is_empty()).then(|| detail.join(" \u{b7} "));
    let conversation = listed.conversation();
    let row = direct::conversation(
        avatar(org, people),
        title,
        Message::Open(conversation.clone()),
    )
    .detail(detail)
    .active(state.open.as_ref() == Some(&conversation))
    .unread(org.unread.count(people));
    let row = context::target(row, listed.menu());
    seen(org, people, row.into())
}

/// The People page.
pub fn page<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    window::page(people::view(&state.page, orgs).map(Message::Page).boxed())
}
