//! What is chosen in menus about notifications: for an organization, for a
//! channel and for a thread or a post.

use canard_client::api;
use canard_client::event_queue::setting::Name;
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use ui::component::menu;
use ui::icon;

use super::chat::Place;
use super::context;
use super::stream::Shape;
use crate::org::Org;
use crate::org::hearing::{Level, Wish};

type Groups<'a, Message> = Vec<Vec<menu::Item<'a, Message>>>;

fn words(level: Level) -> &'static str {
    match level {
        Level::All => "All Messages",
        Level::Mentions => "Only @mentions",
        Level::Nothing => "Nothing",
    }
}

/// Muting an organization, and choosing what it notifies of. What its server
/// has no setting for is left out.
pub fn organization<'a>(org: &Org) -> Vec<menu::Item<'a, Wish>> {
    let is_muted = org.hearing.local.is_muted;
    let mute = if is_muted {
        menu::item(icon::bell, "Unmute Organization", Wish::Mute(false))
    } else {
        menu::item(icon::bell_off, "Mute Organization", Wish::Mute(true))
    };
    let now = org.hearing.level();
    let levels = now.into_iter().flat_map(|now| {
        [Level::All, Level::Mentions, Level::Nothing]
            .map(|level| menu::plain(words(level), Wish::Level(level)).chosen(level == now))
    });
    let mentions = org.hearing.get(Name::MentionsOfAll).map(|notifies| {
        let wish = Wish::Setting(Name::MentionsOfAll, !notifies);
        menu::plain("Suppress @all", wish).checked(!notifies)
    });
    let push = org.hearing.get(Name::MobilePush).map(|pushes| {
        let wish = Wish::Setting(Name::MobilePush, !pushes);
        menu::plain("Mobile Push Notifications", wish).checked(pushes)
    });
    let groups = [
        levels.collect(),
        mentions.into_iter().collect(),
        push.into_iter().collect(),
    ];
    let mut items = vec![mute];
    items.extend(settings(groups.into(), now.map(words)));
    items
}

/// Muting a channel, and choosing what it notifies of.
pub fn channel<'a>(org: &Org, stream: &Stream) -> Vec<menu::Item<'a, context::Message>> {
    let mut items = vec![mute_channel(stream)];
    let shown = shown(org, stream);
    items.extend(settings(vec![levels(org, stream)], shown));
    items
}

/// The same in a menu of its own.
pub fn channel_groups<'a>(org: &Org, stream: &Stream) -> Groups<'a, context::Message> {
    vec![vec![mute_channel(stream)], levels(org, stream)]
}

/// Muting a thread or a post of a channel with this `shape`, or following it where the server knows that.
pub fn topic<'a>(
    org: &Org,
    place: &Place,
    stream: &Stream,
    shape: Shape<'_>,
) -> Vec<menu::Item<'a, context::Message>> {
    let is_muted = org.is_muted(place);
    let hear = |visibility| context::Message::Hear(place.clone(), visibility);
    let mute = hear(Visibility::muting(!is_muted, stream.is_muted));
    let mut items = vec![if is_muted {
        menu::item(icon::bell, shape.word("Unmute Thread", "Unmute Post"), mute)
    } else {
        menu::item(icon::bell_off, shape.word("Mute Thread", "Mute Post"), mute)
    }];
    if api::stream::can_follow(&org.client) {
        items.push(if org.chosen(place) == Visibility::Followed {
            let words = shape.word("Unfollow Thread", "Unfollow Post");
            menu::item(icon::eye_off, words, hear(Visibility::Inherit))
        } else {
            let words = shape.word("Follow Thread", "Follow Post");
            menu::item(icon::bell_ring, words, hear(Visibility::Followed))
        });
    }
    items
}

fn mute_channel<'a>(stream: &Stream) -> menu::Item<'a, context::Message> {
    let place = Place::channel(stream.id);
    if stream.is_muted {
        let hear = context::Message::Hear(place, Visibility::Inherit);
        menu::item(icon::bell, "Unmute Channel", hear)
    } else {
        let mute = context::Message::Hear(place, Visibility::Muted);
        menu::item(icon::bell_off, "Mute Channel", mute)
    }
}

fn levels<'a>(org: &Org, stream: &Stream) -> Vec<menu::Item<'a, context::Message>> {
    let now = org.hearing.level_of(stream);
    let wish = |level| context::Message::Wish(Wish::LevelOf(stream.id, level));
    let default = menu::plain("Use Organization Default", wish(None))
        .detail(org.hearing.level().map(words))
        .chosen(now.is_none());
    let own = [Level::All, Level::Mentions, Level::Nothing]
        .map(|level| menu::plain(words(level), wish(Some(level))).chosen(now == Some(level)));
    [default].into_iter().chain(own).collect()
}

/// What a channel notifies of now, by its own choice or that of the
/// organization.
fn shown(org: &Org, stream: &Stream) -> Option<&'static str> {
    let own = org.hearing.level_of(stream);
    own.or(org.hearing.level()).map(words)
}

/// The item that opens these groups, with what is chosen now. There is none
/// without anything to choose.
fn settings<'a, Message>(
    groups: Groups<'a, Message>,
    chosen: Option<&'static str>,
) -> Option<menu::Item<'a, Message>> {
    groups
        .iter()
        .any(|group| !group.is_empty())
        .then(|| menu::submenu(icon::bell_ring, "Notification Settings", groups).detail(chosen))
}
