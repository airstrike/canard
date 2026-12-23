//! Choosing whom to write to.

use canard_model::people::People;
use canard_model::user::User;
use ui::component::picker::{self, Choice, Chosen, Picker};
use ui::runtime::Task;
use ui::{Action, Element};

use super::Conversation;
use crate::app::direct::portrait;
use crate::org::{self, Org};

/// What happens in the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    Find(String),
    /// Choose someone of an organization, or take them out again.
    Toggle(org::Id, i64),
    /// Go to this conversation.
    Done(Conversation),
    Cancel,
    /// This person came into view.
    Seen(org::Id, i64),
    /// There is nothing to do.
    Nothing,
}

/// What the parent has to do. The dialog is over after the first two.
pub enum Instruction {
    Open(Conversation),
    Close,
    /// Load the picture of a person.
    RequestAvatar(org::Id, i64),
}

/// Who was chosen so far. They are all in one organization.
#[derive(Debug, Default)]
pub struct State {
    query: String,
    org: Option<org::Id>,
    chosen: Vec<i64>,
}

impl State {
    /// Start with nobody. The task moves the focus to where names are typed.
    pub fn new() -> (Self, Task<Message>) {
        (Self::default(), picker::focus())
    }

    /// Take out the people of an organization that is gone.
    pub fn forget(&mut self, id: org::Id) {
        if self.org == Some(id) {
            self.org = None;
            self.chosen.clear();
        }
    }

    /// React to a message.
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

    /// The people that fit what was typed: those talked to last, and then all
    /// by name. Once someone was chosen, only their organization is left.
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

/// The dialog.
pub fn view<'a>(state: &'a State, orgs: &'a [Org]) -> Element<'a, Message> {
    /// How many people the list has at most. The others are found by name.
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
        words: "Choose one or more people to write to.".into(),
        query: &state.query,
        on_query: Message::Find,
        on_enter,
        chosen: names.collect(),
        choices: choices.collect(),
        wrong: refusal.map(Into::into),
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
