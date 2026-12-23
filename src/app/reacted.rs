//! The dialog with everyone who reacted to a message.

use canard_model::emoji::Emoji;
use canard_model::message;
use ui::component::anchor::{self, Reach};
use ui::component::{avatar, reaction};
use ui::interaction::sensor;
use ui::{Element, Widget};

use super::avatar::picture;
use super::chat::{Look, emoji, reactions};
use super::profile;
use crate::org::Org;

/// What happens in the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show who reacted with this emoji.
    Select(Emoji),
    /// Someone scrolled into view.
    Seen(i64),
    /// Someone was pressed, which reaches this far from the pointer.
    Profile {
        id: i64,
        reach: Reach,
    },
    Close,
}

/// The message whose reactions are shown, and the emoji that is open.
#[derive(Debug, Clone, PartialEq)]
pub struct Reacted {
    pub message_id: i64,
    pub emoji: Emoji,
}

impl Reacted {
    /// The emoji that is open. If the last person took it back, that is the
    /// first of the others. `None` if there are none.
    pub fn open(&self, message: &message::Message) -> Option<Emoji> {
        let mut all = message.reactions.iter().map(|it| it.emoji());
        let first = all.clone().next();
        all.find(|it| it.is_same(&self.emoji)).or(first)
    }
}

/// Everyone who reacted to `message`, by emoji.
pub fn view<'a>(
    reacted: &Reacted,
    message: &message::Message,
    org: &'a Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let open = reacted.open(message);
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
        let portrait = avatar(id, name)
            .size(ui::theme::AVATAR_ROW)
            .picture(picture(&org.avatar_cache, id));
        let portrait = sensor(Element::from(portrait))
            .key(id)
            .on_show(move |_| Message::Seen(id))
            .boxed();
        let person = reaction::person(portrait, name, look.names.tone(id, user));
        if user.is_none() {
            return person;
        }
        let person = anchor::pressable(person, move |reach| Message::Profile { id, reach });
        person.row().into()
    });
    reaction::details(tabs.collect(), people.collect())
}
