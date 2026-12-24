//! The dialog to start a new direct conversation.

use canard_model::people::People;
use canard_model::user::User;
use ui::component::picker::{self, Choice, Chosen, Picker};
use ui::runtime::Task;
use ui::{Action, Element};

use super::Conversation;
use crate::app::direct::portrait;
use crate::org::{self, Org};

/// A message of the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    Find(String),
    /// Select a user of an organization, or deselect them.
    Toggle(org::Id, i64),
    /// Open this conversation.
    Done(Conversation),
    Cancel,
    /// This user scrolled into view, so load the avatar.
    Seen(org::Id, i64),
    /// Do nothing, for when Enter has no effect.
    Nothing,
}

/// An instruction for the parent. The first two close the dialog.
pub enum Instruction {
    Open(Conversation),
    Close,
    /// Load the avatar of a user.
    RequestAvatar(org::Id, i64),
}

/// The state of the dialog. All selected users are in the same organization.
#[derive(Debug, Default)]
pub struct State {
    query: String,
    org: Option<org::Id>,
    chosen: Vec<i64>,
}

impl State {
    /// Create the dialog with nobody selected. The task focuses the search
    /// field.
    pub fn new() -> (Self, Task<Message>) {
        (Self::default(), picker::focus())
    }

    /// Deselect the users of an organization that was removed.
    pub fn forget(&mut self, id: org::Id) {
        if self.org == Some(id) {
            self.org = None;
            self.chosen.clear();
        }
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Find(query) => self.query = query,
            Message::Toggle(org, id) => {
                if self.org.is_some_and(|chosen| chosen != org) {
                    return Action::none();
                }
                if self.chosen.contains(&id) {
                    self.chosen.retain(|it| *it != id);
                } else {
                    self.chosen.push(id);
                    self.query.clear();
                }
                self.org = (!self.chosen.is_empty()).then_some(org);
                return Action::task(picker::focus());
            }
            Message::Done(conversation) => {
                return Action::instruction(Instruction::Open(conversation));
            }
            Message::Cancel => return Action::instruction(Instruction::Close),
            Message::Seen(org, id) => {
                return Action::instruction(Instruction::RequestAvatar(org, id));
            }
            Message::Nothing => {}
        }
        Action::none()
    }

    /// The users that match the search text. Matches at the start of a word
    /// come first, then the users of recent conversations, and then the others
    /// by name. After the first user is selected, only users of the same
    /// organization are listed.
    fn found<'a>(&self, orgs: &'a [Org]) -> Vec<(&'a Org, &'a User)> {
        let sought = self.query.trim().to_lowercase();
        let mut found = Vec::new();
        let left = orgs.iter();
        for org in left.filter(|org| self.org.is_none_or(|chosen| chosen == org.id)) {
            let recent: Vec<i64> = org
                .direct
                .recent()
                .into_iter()
                .filter(|(people, _)| !people.is_group())
                .filter_map(|(people, _)| org.partner(&people))
                .collect();
            let users = org.users.iter().chain(&org.others);
            for user in users.filter(|user| user.is_active) {
                let name = user.full_name.to_lowercase();
                if name.contains(&sought) || user.email.to_lowercase().starts_with(&sought) {
                    let is_first = name
                        .split_whitespace()
                        .any(|word| word.starts_with(&sought));
                    let last = recent.iter().position(|id| *id == user.id);
                    let last = last.unwrap_or(usize::MAX);
                    found.push(((!is_first, last, name), org, user));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
            .into_iter()
            .map(|(_, org, user)| (org, user))
            .collect()
    }
}

/// Draw the dialog.
pub fn view<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    /// The most users in the list. The others can be found by name.
    const MOST: usize = 100;

    let org = orgs.iter().find(|org| state.org == Some(org.id));
    let people = org.map(|org| People::new(state.chosen.iter().copied().chain([org.me()])));
    let chosen = org.zip(people);
    let refusal = chosen
        .as_ref()
        .and_then(|(org, people)| org.refusal(people));
    let done = chosen.filter(|_| refusal.is_none()).map(|(org, people)| {
        let org = org.id;
        Message::Done(Conversation { org, people })
    });
    let found = state.found(orgs);
    let on_enter = match found.first() {
        Some((org, user)) if !state.query.trim().is_empty() => Message::Toggle(org.id, user.id),
        _ => done.clone().unwrap_or(Message::Nothing),
    };
    let choices = found.into_iter().take(MOST).map(|(org, user)| {
        let people = People::new([user.id, org.me()]);
        let you = (user.id == org.me()).then(|| "(you)".to_owned());
        let distinction = org.distinction(&people, orgs.len() > 1);
        let detail: Vec<String> = you.into_iter().chain(distinction).collect();
        let is_known = org.avatar_cache.contains_key(&user.id);
        Choice {
            portrait: portrait(org, &people),
            name: &user.full_name,
            detail: (!detail.is_empty()).then(|| detail.join(" \u{b7} ").into()),
            is_chosen: state.org == Some(org.id) && state.chosen.contains(&user.id),
            on_toggle: Message::Toggle(org.id, user.id),
            on_show: (!is_known).then_some(Message::Seen(org.id, user.id)),
        }
    });
    let names = org.into_iter().flat_map(|org| {
        let chosen = state.chosen.iter();
        chosen.map(|id| Chosen {
            name: org.name_of(*id).unwrap_or("Unknown User"),
            detail: org.distinction(&People::new([*id, org.me()]), orgs.len() > 1),
            on_remove: Message::Toggle(org.id, *id),
        })
    });
    Picker {
        title: "New Message",
        subtitle: "Choose one or more people to write to.".into(),
        query: &state.query,
        on_query: Message::Find,
        on_enter,
        chosen: names.collect(),
        choices: choices.collect(),
        error: refusal.map(Into::into),
        action: if state.chosen.len() > 1 {
            "Create Group DM"
        } else {
            "Create DM"
        },
        on_done: done,
        on_cancel: Message::Cancel,
    }
    .into()
}
