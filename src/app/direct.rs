//! Helpers for every place that shows a direct conversation.

use canard_model::people::People;
use ui::component::avatar::{self, Avatar};
use ui::component::{self, Presence};

use super::members;
use crate::app;
use crate::org::Org;

/// The avatar of a direct conversation: the picture of the other person with
/// their presence, or the group avatar.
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

/// The presence of a user. `None` for bots and deactivated users, whose
/// presence is not known.
pub fn presence(org: &Org, id: i64) -> Option<Presence> {
    let user = org.person(id).filter(|user| user.is_active && !user.is_bot);
    user.map(|user| members::presence(org, user.id))
}
