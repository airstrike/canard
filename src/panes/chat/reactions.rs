//! Reactions to messages: the emoji picker, the quick reactions in the hover
//! toolbar and the chips below a message.

use canard_client::error::Error;
use canard_client::{Client, api, event_queue};
use canard_model::emoji::Emoji;
use canard_model::message;
use canard_model::reaction::Reaction;
use ui::component::emoji::{Choice, Section};
use ui::component::{self, Toolbar, reaction, toolbar};
use ui::runtime::Task;
use ui::{Action, Element, Theme, icon};

use super::place::Pane;
use super::{Favorites, emoji};
use crate::org::emoji::catalog::{self, Entry};
use crate::org::{self, Org};
use crate::panes::profile;

/// The messages of reactions.
#[derive(Debug, Clone)]
pub enum Message {
    /// Add a reaction of the signed-in user to a message.
    Add { message_id: i64, emoji: Emoji },
    /// Remove a reaction of the signed-in user.
    Remove { message_id: i64, emoji: Emoji },
    /// The server answered. The reaction itself comes as an event.
    Answered(Result<(), Error>),
    /// Open the picker for a message, or close it if it is open.
    TogglePicker(i64),
    /// Close the picker.
    ClosePicker,
    /// Search for an emoji by name.
    Search(String),
    /// An emoji of the picker is hovered, by index, or none.
    Hover(Option<usize>),
    /// Show everyone who reacted to a message, with this emoji selected.
    Show { message_id: i64, emoji: Emoji },
}

/// What the parent has to do.
pub enum Instruction {
    /// Something changed that the cache saves.
    Persist,
    /// Show everyone who reacted to a message, with this emoji selected.
    Show { message_id: i64, emoji: Emoji },
}

/// The picker and its search, and the favorite emoji.
#[derive(Default)]
pub struct State {
    /// The emoji offered as quick reactions.
    pub favorites: Favorites,
    picker: Option<Picker>,
}

/// The open picker.
struct Picker {
    /// The message that the picker is open for, and the pane it was opened in.
    /// Both panes can show the same message.
    message_id: i64,
    pane: Pane,
    query: String,
    hovered: Option<usize>,
}

impl State {
    /// Handle a message about reactions.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
        pane: Pane,
    ) -> Action<Instruction, Message> {
        match message {
            Message::Add { message_id, emoji } => {
                self.picker = None;
                let Some(client) = client.cloned() else {
                    return Action::none();
                };
                self.favorites.record(&emoji);
                let added = async move { api::reaction::add(&client, message_id, &emoji).await };
                Action::task(Task::perform(added, Message::Answered))
                    .with_instruction(Instruction::Persist)
            }
            Message::Remove { message_id, emoji } => {
                let Some(client) = client.cloned() else {
                    return Action::none();
                };
                let removed =
                    async move { api::reaction::remove(&client, message_id, &emoji).await };
                Action::task(Task::perform(removed, Message::Answered))
            }
            Message::Answered(result) => {
                if let Err(err) = result {
                    tracing::error!("Reaction failed: {err}");
                }
                Action::none()
            }
            Message::TogglePicker(message_id) => {
                let is_open = self
                    .picker
                    .take()
                    .is_some_and(|it| (it.message_id, it.pane) == (message_id, pane));
                if is_open {
                    return Action::none();
                }
                self.picker = Some(Picker {
                    message_id,
                    pane,
                    query: String::new(),
                    hovered: None,
                });
                Action::task(component::emoji::focus())
            }
            Message::Search(query) => {
                if let Some(picker) = &mut self.picker {
                    picker.query = query;
                    picker.hovered = None;
                }
                Action::task(component::emoji::scroll_to_start())
            }
            Message::Hover(place) => {
                if let Some(picker) = &mut self.picker {
                    picker.hovered = place;
                }
                Action::none()
            }
            Message::ClosePicker => {
                self.close();
                Action::none()
            }
            Message::Show { message_id, emoji } => {
                Action::instruction(Instruction::Show { message_id, emoji })
            }
        }
    }

    /// Whether the picker is open.
    pub fn is_open(&self) -> bool {
        self.picker.is_some()
    }

    /// Close the picker.
    pub fn close(&mut self) {
        self.picker = None;
    }

    /// The picker for a message in a pane, if it is open there.
    pub fn picker<'a, M>(
        &'a self,
        message_id: i64,
        pane: Pane,
        emoji: &'a org::emoji::State,
        publish: impl Fn(Message) -> M + Clone + 'a,
    ) -> Option<component::emoji::Picker<'a, M>> {
        let picker = self.picker.as_ref()?;
        if (picker.message_id, picker.pane) != (message_id, pane) {
            return None;
        }
        let mut entries: Vec<&Entry> = Vec::new();
        let sections: Vec<Section<'a>> = self
            .groups(emoji, &picker.query)
            .into_iter()
            .map(|(title, group)| Section {
                title,
                choices: group
                    .into_iter()
                    .map(|entry| {
                        entries.push(entry);
                        Choice {
                            id: entries.len() - 1,
                            name: &entry.label,
                            symbol: emoji.symbol(&entry.emoji),
                        }
                    })
                    .collect(),
            })
            .collect();
        let (search, hover) = (publish.clone(), publish.clone());
        let add = move |place: usize| {
            let emoji = entries[place].emoji.clone();
            publish(Message::Add { message_id, emoji })
        };
        let picker = component::emoji::picker(
            sections,
            &picker.query,
            move |query| search(Message::Search(query)),
            add,
            move |place| hover(Message::Hover(place)),
        )
        .hovered(picker.hovered);
        Some(picker)
    }

    /// The groups in the picker: the search results, or all emoji.
    fn groups<'a>(
        &self,
        emoji: &'a org::emoji::State,
        query: &str,
    ) -> Vec<(&'static str, Vec<&'a Entry>)> {
        /// Two rows of emoji in the picker.
        const FREQUENT: usize = 20;

        let can_show = |entry: &&'a Entry| emoji.can_show(&entry.emoji);
        if !query.trim().is_empty() {
            let found = emoji.catalog.search(query).into_iter();
            let found: Vec<_> = found.filter(can_show).collect();
            return Some(("", found))
                .filter(|(_, found)| !found.is_empty())
                .into_iter()
                .collect();
        }
        let frequent = self.favorites.frequent().into_iter();
        let frequent = frequent
            .filter_map(|it| emoji.catalog.find(it))
            .filter(can_show)
            .take(FREQUENT);
        let mut groups: Vec<(&'static str, Vec<&'a Entry>)> = vec![
            ("Frequently Used", frequent.collect()),
            ("Custom", emoji.catalog.drawn().filter(can_show).collect()),
        ];
        for (category, entry) in emoji.catalog.standard() {
            let title = category.title();
            match groups.last_mut() {
                Some((last, group)) if *last == title => group.push(entry),
                _ => groups.push((title, vec![entry])),
            }
        }
        groups.retain(|(_, group)| !group.is_empty());
        groups
    }

    /// The quick reactions for a message, each with its label and the message
    /// to send when it is pressed. `own` is the id of the signed-in user.
    pub fn offers<'a>(
        &self,
        message: &message::Message,
        own: Option<i64>,
        emoji: &org::emoji::State,
    ) -> Vec<(component::emoji::Symbol<'a>, String, Message)> {
        let offered = self.favorites.offered(|it| emoji.can_show(it)).into_iter();
        let offers = offered.map(|offered| {
            // The server expects the name from its own list of emoji.
            let known = emoji.catalog.find(&offered).map(|entry| &entry.emoji);
            let offered = known.cloned().unwrap_or(offered);
            let (symbol, label) = (emoji.symbol(&offered), catalog::label(&offered.name));
            (symbol, label, toggle(message, offered, own))
        });
        offers.collect()
    }

    /// The toolbar over a hovered message: the quick reactions and the button
    /// that opens the picker. `own` is the id of the signed-in user.
    pub fn quick<'a, M: Clone + 'static>(
        &'a self,
        message: &message::Message,
        own: Option<i64>,
        emoji: &org::emoji::State,
        publish: impl Fn(Message) -> M,
    ) -> Toolbar<'a, M> {
        let offers = self.offers(message, own, emoji).into_iter();
        let quick = offers.fold(toolbar(), |bar, (symbol, label, message)| {
            bar.emoji(symbol, label, publish(message))
        });
        quick.divider().action(
            icon::smile_plus(),
            "Add reaction",
            publish(Message::TogglePicker(message.id)),
        )
    }
}

/// Remove the signed-in user's reaction with this emoji, or add it if there is
/// none.
pub fn toggle(message: &message::Message, emoji: Emoji, own: Option<i64>) -> Message {
    let message_id = message.id;
    let mut reactions = message.reactions.iter();
    if reactions.any(|it| Some(it.user_id) == own && it.emoji().is_same(&emoji)) {
        Message::Remove { message_id, emoji }
    } else {
        Message::Add { message_id, emoji }
    }
}

/// A chip for each emoji that users reacted with, and a button to add one if
/// there are any chips.
pub fn chips<'a>(
    message: &message::Message,
    org: &'a Org,
    theme: &Theme,
) -> Vec<Element<'a, Message>> {
    let own = org.self_user.as_ref().map(|user| user.id);
    let tallies = emoji::tally(&message.reactions, own);
    let add = (!tallies.is_empty()).then(|| {
        reaction::add()
            .on_press(Message::TogglePicker(message.id))
            .into()
    });
    let show = |message_id, emoji| Message::Show { message_id, emoji };
    tallies
        .into_iter()
        .map(|tally| {
            let toggle = toggle(message, tally.emoji.clone(), own);
            chip(message, &tally, org, theme, show)
                .on_press(toggle)
                .into()
        })
        .chain(add)
        .collect()
}

/// Chips without a way to react. A click calls `show`, to list everyone who
/// reacted.
pub fn counts<'a, M: Clone + 'static>(
    message: &message::Message,
    org: &'a Org,
    theme: &Theme,
    show: impl Fn(i64, Emoji) -> M,
) -> Vec<Element<'a, M>> {
    let own = org.self_user.as_ref().map(|user| user.id);
    let tallies = emoji::tally(&message.reactions, own);
    let chips = tallies.iter();
    let chips = chips.map(|tally| chip(message, tally, org, theme, &show).into());
    chips.collect()
}

fn chip<'a, M: Clone + 'static>(
    message: &message::Message,
    tally: &emoji::Tally,
    org: &'a Org,
    theme: &Theme,
    show: impl Fn(i64, Emoji) -> M,
) -> reaction::Chip<'a, M> {
    let symbol = org.emoji.symbol(&tally.emoji);
    let people = people(message, &tally.emoji);
    let names = people.map(|id| org.name_of(id).unwrap_or(profile::UNKNOWN));
    let who = reaction::who(
        symbol.clone(),
        &tally.emoji.name,
        names.collect(),
        show(message.id, tally.emoji.clone()),
        theme,
    );
    reaction::chip(symbol, tally.count).own(tally.own).who(who)
}

/// The ids of the users who reacted to a message with this emoji, in the order
/// they did.
pub fn people(message: &message::Message, emoji: &Emoji) -> impl Iterator<Item = i64> {
    let reactions = message.reactions.iter();
    let same = reactions.filter(|it| it.emoji().is_same(emoji));
    same.map(|it| it.user_id)
}

/// Apply a reaction that was added to or taken from a message.
pub fn apply(msg: &mut message::Message, reaction: Reaction, op: event_queue::reaction::Op) {
    let (user_id, emoji) = (reaction.user_id, reaction.emoji());
    let is_same = |known: &Reaction| known.user_id == user_id && known.emoji().is_same(&emoji);
    match op {
        event_queue::reaction::Op::Add => {
            // Only add if not already present for this user + emoji.
            if !msg.reactions.iter().any(is_same) {
                msg.reactions.push(reaction);
            }
        }
        event_queue::reaction::Op::Remove => {
            msg.reactions.retain(|known| !is_same(known));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use canard_model::emoji::{Custom, Kind};
    use ui::content::image;
    use ui::runtime::keyboard::key::Named;

    fn duck() -> Emoji {
        Emoji {
            name: "duck".into(),
            code: "7".into(),
            kind: Kind::Custom,
        }
    }

    /// The emoji of an organization with a custom duck.
    fn drawn() -> org::emoji::State {
        let duck = Custom {
            id: "7".into(),
            name: "duck".into(),
            source_url: "/7.png".into(),
            still_url: None,
            deactivated: false,
        };
        let mut emoji = org::emoji::State::new(vec![duck]);
        emoji.draw("7", image::Handle::from_rgba(1, 1, vec![255; 4]));
        emoji
    }

    fn client() -> Client {
        Client::new("http://127.0.0.1:1", "a@b.example", "none")
    }

    /// The emoji that Enter in the picker adds, after a search.
    fn chosen(state: &mut State, emoji: &org::emoji::State, query: &str) -> Option<Emoji> {
        let _ = state.update(Message::TogglePicker(8), None, Pane::Main);
        let _ = state.update(Message::Search(query.into()), None, Pane::Main);
        let picker = state.picker(8, Pane::Main, emoji, |it| it)?;
        let post = component::message::post(ui::component::text::body("Hello").into());
        let post = post.picker(picker, Message::ClosePicker);
        let mut ui = ui::testing::view(post.into(), (600.0, 600.0));
        ui.click(query).unwrap();
        let _ = ui.tap_key(Named::Enter);
        ui.into_messages().find_map(|message| match message {
            Message::Add { emoji, .. } => Some(emoji),
            _ => None,
        })
    }

    #[test]
    fn enter_adds_the_emoji_that_was_searched_for() {
        let emoji = drawn();
        let mut state = State::default();
        assert_eq!(chosen(&mut state, &emoji, "duck"), Some(duck()));
        state.close();
        let tada = chosen(&mut state, &emoji, "tada").unwrap();
        assert_eq!((tada.code.as_str(), tada.kind), ("1f389", Kind::Unicode));
        state.close();
        assert_eq!(chosen(&mut state, &emoji, "xyzzy"), None);
        assert!(state.groups(&emoji, "xyzzy").is_empty());
    }

    #[test]
    fn what_was_used_is_the_first_group() {
        let emoji = drawn();
        let mut state = State::default();
        let titles = |state: &State| {
            let groups = state.groups(&emoji, "");
            groups.iter().map(|(title, _)| *title).collect::<Vec<_>>()
        };
        assert_eq!(titles(&state)[..2], ["Custom", "People"]);
        let add = Message::Add {
            message_id: 8,
            emoji: duck(),
        };
        let _ = state.update(add, Some(&client()), Pane::Main);
        assert_eq!(titles(&state)[..2], ["Frequently Used", "Custom"]);
        let groups = state.groups(&emoji, " ");
        assert_eq!(groups[0].1[0].emoji, duck());
    }

    #[test]
    fn a_drawn_emoji_that_is_joined_is_offered_with_its_picture() {
        let emoji = drawn();
        let mut message = fixture::messages().remove(0);
        message.reactions = vec![Reaction {
            emoji_name: "duck".into(),
            emoji_code: "7".into(),
            kind: Kind::Custom,
            user_id: 2,
        }];
        let mut org = fixture::org();
        org.emoji = drawn();
        let theme = ui::testing::theme();
        let mut state = State::default();
        let join = toggle(&message, duck(), Some(1));
        let _ = state.update(join, Some(&client()), Pane::Main);
        let offered = state.favorites.offered(|it| emoji.can_show(it));
        assert!(offered.contains(&duck()));
        for bar in [
            state.quick(&message, Some(1), &emoji, |it| it).into(),
            component::row(chips(&message, &org, &theme)).into(),
        ] {
            let mut ui = ui::testing::view(bar, (400.0, 60.0));
            let words = ui::testing::words(&mut ui);
            assert!(!words.iter().any(|it| it.contains("duck")), "{words:?}");
        }
    }

    #[test]
    fn a_press_adds_an_emoji_and_takes_back_ones_own() {
        // The message has a tada from the signed-in user and a heart from
        // another user.
        let message = fixture::messages().into_iter().find(|it| it.id == 8);
        let message = message.unwrap();
        let press = |name: &str, code: &str| {
            let emoji = Emoji {
                name: name.into(),
                code: code.into(),
                kind: Kind::Unicode,
            };
            toggle(&message, emoji, Some(1))
        };
        assert!(matches!(
            press("tada", "1f389"),
            Message::Remove { message_id: 8, emoji } if emoji.name == "tada"
        ));
        assert!(matches!(
            press("heart", "2764"),
            Message::Add { message_id: 8, emoji } if emoji.name == "heart"
        ));
    }
}
