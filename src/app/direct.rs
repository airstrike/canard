//! What is shared by all places that show a direct conversation.

use canard_model::people::People;
use ui::component::avatar::{self, Avatar};
use ui::component::{self, Presence};

use super::members;
use crate::app;
use crate::org::Org;

/// The picture of the one person in a conversation with their presence, or the
/// mark of several.
pub fn portrait<'a>(org: &'a Org, people: &People) -> Avatar<'a> {
    let Some(id) = org.partner(people) else {
        return avatar::group(people.ids().iter().sum());
    };
    let portrait = component::avatar(id, org.name_of(id).unwrap_or_default());
    let portrait = portrait.picture(app::avatar::picture(&org.avatar_cache, id));
    match presence(org, id) {
        Some(presence) => portrait.presence(presence),
        None => portrait,
    }
}

/// Whether a person is around. Nobody can say of programs, nor of those who
/// left.
pub fn presence(org: &Org, id: i64) -> Option<Presence> {
    let user = org.person(id).filter(|user| user.is_active && !user.is_bot);
    user.map(|user| members::presence(org, user.id))
}
