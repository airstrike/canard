//! The dialog with everyone who reacted to a message.

use canard_model::emoji::Emoji;
use canard_model::message;
use ui::component::anchor::{self, Edges};
use ui::component::{avatar, reaction};
use ui::interaction::sensor;
use ui::{Element, Widget};

use super::avatar::picture;
use super::chat::{emoji, reactions};
use super::profile;
use crate::org::Org;

/// What happens in the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show who reacted with this emoji.
    Select(Emoji),
    /// The row of a user became visible.
    Seen(i64),
    /// A user was pressed, so open their card. `edges` is how far the row
    /// extends around the pointer.
    Profile {
        id: i64,
        edges: Edges,
    },
    Close,
}

/// The state of the dialog: the message, and the selected emoji.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub message_id: i64,
    pub emoji: Emoji,
}

impl State {
    /// The selected emoji. If it has no reactions left, the first of the
    /// others. `None` if the message has no reactions.
    pub fn open(&self, message: &message::Message) -> Option<Emoji> {
        let mut all = message.reactions.iter().map(|it| it.emoji());
        let first = all.clone().next();
        all.find(|it| it.is_same(&self.emoji)).or(first)
    }

    /// The dialog with everyone who reacted to `message`, with a tab for each
    /// emoji.
    pub fn view<'a>(&self, message: &message::Message, org: &'a Org) -> Element<'a, Message> {
        let open = self.open(message);
        let is_open = |emoji: &Emoji| open.as_ref().is_some_and(|it| it.is_same(emoji));
        let tabs = emoji::tally(&message.reactions, None).into_iter();
        let tabs = tabs.map(|tally| reaction::Tab {
            symbol: org.emoji.symbol(&tally.emoji),
            count: tally.count,
            is_open: is_open(&tally.emoji),
            on_press: Message::Select(tally.emoji),
        });
        let people = open.iter().flat_map(|it| reactions::people(message, it));
        let people = people.map(|id| {
            let user = org.person(id);
            let name = org.name_of(id).unwrap_or(profile::UNKNOWN);
            let avatar = avatar(id, name)
                .size(ui::theme::AVATAR_ROW)
                .picture(picture(&org.avatar_cache, id));
            let avatar = sensor(Element::from(avatar))
                .key(id)
                .on_show(move |_| Message::Seen(id))
                .boxed();
            let person = reaction::person(avatar, name);
            if user.is_none() {
                return person;
            }
            let person = anchor::pressable(person, move |edges| Message::Profile { id, edges });
            person.row().into()
        });
        reaction::details(tabs.collect(), people.collect(), Message::Close)
    }
}
