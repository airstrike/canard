//! The direct conversations of every organization, in a place of their own.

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

use crate::app::context::Target;
use crate::app::direct::portrait;
use crate::org::{self, Org};
use crate::shortcut;

/// The name of the place.
pub const NAME: &str = "Direct Messages";

/// A conversation, with the organization that it is in. Someone who is in two
/// organizations has a conversation in each.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Conversation {
    pub org: org::Id,
    pub people: People,
}

/// What happens here.
#[derive(Debug, Clone)]
pub enum Message {
    /// Come here, to what was open last.
    Enter,
    /// Open the page of all people.
    People,
    Open(Conversation),
    /// Find a place to go to.
    Find,
    /// Choose whom to write to.
    Compose,
    /// The list of conversations was scrolled.
    Scrolled(f32),
    Picker(picker::Message),
    Page(people::Message),
    /// Open the menu of something in an organization.
    Menu(org::Id, Target),
    /// This person came into view.
    Seen(org::Id, i64),
}

/// What the parent has to do.
pub enum Instruction {
    /// Ask where to go.
    Find,
    /// Move the focus to where the open conversation is written.
    Write,
    Menu(org::Id, Target),
    /// Load the picture of a person.
    RequestAvatar(org::Id, i64),
}

/// What is open here.
#[derive(Debug, Default)]
pub struct State {
    /// Whether this is in the window, and no organization.
    is_shown: bool,
    /// The conversation that is open, or else it is the page of all people.
    open: Option<Conversation>,
    page: people::State,
    picker: Option<picker::State>,
    /// How far the list of conversations was scrolled.
    scrolled: f32,
}

impl State {
    /// Start where the person was before a restart.
    pub fn new(is_shown: bool, open: Option<Conversation>) -> Self {
        Self {
            is_shown,
            open,
            ..Self::default()
        }
    }

    /// Whether this is in the window, and no organization.
    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// The conversation that is open here, whether this is in the window or
    /// not.
    pub fn open(&self) -> Option<&Conversation> {
        self.open.as_ref()
    }

    /// The conversation that is in the window.
    pub fn shown(&self) -> Option<&Conversation> {
        self.open.as_ref().filter(|_| self.is_shown)
    }

    /// Where it is chosen whom to write to, while that is open.
    pub fn picker(&self) -> Option<&picker::State> {
        self.picker.as_ref()
    }

    /// Come here, to a conversation.
    pub fn go_to(&mut self, conversation: Conversation) {
        self.is_shown = true;
        self.open = Some(conversation);
    }

    /// Make way for an organization.
    pub fn leave(&mut self) {
        self.is_shown = false;
        self.picker = None;
    }

    /// Stop choosing whom to write to.
    pub fn close_picker(&mut self) {
        self.picker = None;
    }

    /// Forget an organization that is gone.
    pub fn forget(&mut self, id: org::Id) {
        self.open.take_if(|open| open.org == id);
        if let Some(picker) = &mut self.picker {
            picker.forget(id);
        }
    }

    /// Close a conversation that the signed-in person turns out not to be in,
    /// so that nothing is written to those who are.
    pub fn check(&mut self, orgs: &[Org]) {
        self.open.take_if(|open| {
            let org = orgs.iter().find(|org| org.id == open.org);
            org.is_some_and(|org| org.self_user.is_some() && !org.is_in(&open.people))
        });
    }

    /// React to a message.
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

/// The conversations of all organizations, the newest first. Those without a
/// message come before them, as one is open or something is written there. None
/// is from before the person had another id.
fn conversations<'a>(state: &State, orgs: &'a [Org]) -> Vec<Listed<'a>> {
    let mut started = Vec::new();
    let mut recent = Vec::new();
    for org in orgs {
        let dated = org.direct.dated();
        let known: HashSet<&People> = dated.iter().map(|(people, _)| people).collect();
        let open = state.open.iter().filter(|open| open.org == org.id);
        let written = org.app.iter().flat_map(|app| app.chat.people());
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
    // One organization keeps its order where times are the same.
    recent.sort_by_key(|(time, _)| Reverse(*time));
    let recent = recent.into_iter().map(|(_, listed)| listed);
    started.into_iter().chain(recent).collect()
}

/// The conversation above or below the open one in the list, or the next with
/// something unread if `only_unread`.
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

/// Scroll the list to the open conversation, if it is out of sight.
pub fn reveal(state: &State, orgs: &[Org]) -> Task<Message> {
    let mut listed = conversations(state, orgs).into_iter();
    let position = listed.position(|it| Some(&it.conversation()) == state.open.as_ref());
    position.map_or_else(Task::none, direct::reveal)
}

/// The tile of this place, and the conversations with something unread.
pub fn tiles<'a>(state: &State, orgs: &'a [Org]) -> Vec<Element<'a, Message>> {
    /// More of them would leave no room for the organizations.
    const MOST: usize = 8;

    let count = orgs.iter().map(|org| org.unread.direct()).sum::<usize>();
    let place = organization::place(icon::messages_square(), NAME)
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
    for (listed, count) in unread.take(MOST) {
        let Listed { org, people } = &listed;
        let title = org.title(people);
        let name = match org.distinction(people, orgs.len() > 1) {
            Some(distinction) => format!("{title} \u{b7} {distinction}"),
            None => title,
        };
        let tile = organization::conversation(portrait(org, people).alone(), name)
            .unread(true)
            .mentions(count)
            .on_press(Message::Open(listed.conversation()));
        let tile = context::target(tile, listed.menu());
        tiles.push(seen(org, people, tile.into()));
    }
    tiles
}

/// Have the picture of whom a conversation is with loaded once `content` is in
/// view.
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

/// The page of all people and the conversations.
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
    window::listed(find, list.into())
}

/// A conversation in the list. It names its organization where there are
/// `several`, and the email of whoever shares their name.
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
        portrait(org, people),
        title,
        Message::Open(conversation.clone()),
    )
    .detail(detail)
    .active(state.open.as_ref() == Some(&conversation))
    .unread(org.unread.count(people));
    let row = context::target(row, listed.menu());
    seen(org, people, row.into())
}

/// The page of all people.
pub fn page<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    window::page(people::view(&state.page, orgs).map(Message::Page).boxed())
}
