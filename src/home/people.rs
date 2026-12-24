//! The People page: the users with whom the signed-in user has direct messages,
//! and a search for all users.

use canard_model::people::People;
use canard_model::user::User;
use ui::component::{Presence, lines, notice, people};
use ui::interaction::sensor;
use ui::{Element, Widget};

use super::Conversation;
use crate::app::context::Target;
use crate::app::direct::{portrait, presence};
use crate::org::{self, Org};

/// The id of the list.
pub const LIST: &str = "people";

/// Which of the users with direct messages are listed. A search always covers
/// all users.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Online,
    All,
}

/// A message of the page.
#[derive(Debug, Clone)]
pub enum Message {
    Show(Tab),
    Find(String),
    Scrolled(f32),
    Open(Conversation),
    Menu(org::Id, i64),
    /// This user scrolled into view, so load the avatar.
    Seen(org::Id, i64),
}

/// An instruction for the parent.
pub enum Instruction {
    Open(Conversation),
    Menu(org::Id, Target),
    RequestAvatar(org::Id, i64),
    /// Scroll to the top, because the list has other content.
    Scroll,
}

/// The state of the page.
#[derive(Debug, Default)]
pub struct State {
    tab: Tab,
    query: String,
    scrolled: f32,
}

impl State {
    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Option<Instruction> {
        match message {
            Message::Show(tab) => self.tab = tab,
            Message::Find(query) => self.query = query,
            Message::Scrolled(scrolled) => {
                self.scrolled = scrolled;
                return None;
            }
            Message::Open(conversation) => return Some(Instruction::Open(conversation)),
            Message::Menu(org, id) => return Some(Instruction::Menu(org, Target::Listed(id))),
            Message::Seen(org, id) => return Some(Instruction::RequestAvatar(org, id)),
        }
        self.scrolled = 0.0;
        Some(Instruction::Scroll)
    }

    /// The search text in lowercase, or `None` if it is empty.
    fn sought(&self) -> Option<String> {
        let sought = self.query.trim().to_lowercase();
        (!sought.is_empty()).then_some(sought)
    }

    /// The users in the list, sorted by name.
    fn listed<'a>(&self, orgs: &'a [Org]) -> Vec<(&'a Org, &'a User)> {
        let sought = self.sought();
        let mut listed = Vec::new();
        for org in orgs {
            let me = org.me();
            let known = org.direct.known();
            let users = org.users.iter();
            let users = users.filter(|user| user.is_active && user.id != me);
            for user in users {
                let name = user.full_name.to_lowercase();
                let is_wanted = match (&sought, self.tab) {
                    (Some(sought), _) => name.contains(sought),
                    (None, Tab::All) => known.contains(&user.id),
                    (None, Tab::Online) => {
                        let presence = presence(org, user.id);
                        known.contains(&user.id)
                            && presence.is_some_and(|it| it != Presence::Offline)
                    }
                };
                if is_wanted {
                    listed.push((name, org, user));
                }
            }
        }
        listed.sort_by(|a, b| (&a.0, a.2.id).cmp(&(&b.0, b.2.id)));
        listed
            .into_iter()
            .map(|(_, org, user)| (org, user))
            .collect()
    }
}

/// Draw the page.
pub fn view<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    let tab = |label, tab| (label, state.tab == tab, Message::Show(tab));
    let heading = people::heading("People", [tab("Online", Tab::Online), tab("All", Tab::All)]);
    let listed = state.listed(orgs);
    let name = match (state.sought(), state.tab) {
        (Some(_), _) => "Results",
        (None, Tab::Online) => "Online",
        (None, Tab::All) => "All",
    };
    let label = format!("{name} \u{2014} {}", listed.len());
    let list: Element<'a, Message> = if listed.is_empty() {
        let (title, words) = match (state.sought(), state.tab) {
            (Some(_), _) => ("No one found", None),
            (None, Tab::Online) => (
                "No one is online",
                Some("The people you message show up here while they are around."),
            ),
            (None, Tab::All) => (
                "No one here yet",
                Some("The people you message show up here. Search to find anyone."),
            ),
        };
        notice::empty(title, words)
    } else {
        let count = listed.len();
        let row = move |index: usize| {
            let (org, user) = listed[index];
            row(org, user, orgs.len() > 1)
        };
        let list = lines(count, people::ROW, row, state.scrolled, Message::Scrolled);
        list.id(LIST).into()
    };
    let page = people::page(&state.query, Message::Find, label, list);
    ui::component::window::with_header(heading, page)
}

fn row<'a>(org: &'a Org, user: &'a User, several: bool) -> Element<'a, Message> {
    let people = People::new([org.me(), user.id]);
    let around = match presence(org, user.id) {
        Some(presence) => presence.label(),
        None => "Bot",
    };
    let detail = match org.distinction(&people, several) {
        Some(distinction) => format!("{around} \u{b7} {distinction}"),
        None => around.to_owned(),
    };
    let (id, user_id) = (org.id, user.id);
    let menu = Message::Menu(id, user_id);
    let entry = people::person(
        portrait(org, &people),
        &user.full_name,
        detail,
        Message::Open(Conversation { org: id, people }),
        menu.clone(),
    )
    .app(user.is_bot);
    let entry = ui::component::context::target(entry, menu);
    if org.avatar_cache.contains_key(&user_id) {
        return entry.into();
    }
    sensor(Element::from(entry))
        .key((id, user_id))
        .on_show(move |_| Message::Seen(id, user_id))
        .boxed()
}
