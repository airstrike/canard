//! The menu items for notifications of an organization, a channel, and a thread
//! or a post.

use canard_client::api;
use canard_client::event_queue::setting::Name;
use canard_model::stream::Stream;
use canard_model::topic::Visibility;
use ui::component::menu;
use ui::icon;

use super::chat::Place;
use super::context;
use super::sidebar::Shape;
use crate::org::Org;
use crate::org::alerts::{Change, Level};

type Groups<'a, Message> = Vec<Vec<menu::Item<'a, Message>>>;

fn words(level: Level) -> &'static str {
    match level {
        Level::All => "All Messages",
        Level::Mentions => "Only @mentions",
        Level::Nothing => "Nothing",
    }
}

/// The items to mute an organization and to choose its notifications. Settings
/// that the server does not have are left out.
pub fn organization<'a>(org: &Org) -> Vec<menu::Item<'a, Change>> {
    let is_muted = org.alerts.local.is_muted;
    let mute = if is_muted {
        menu::item(icon::bell, "Unmute Organization", Change::Mute(false))
    } else {
        menu::item(icon::bell_off, "Mute Organization", Change::Mute(true))
    };
    let now = org.alerts.level();
    let levels = now.into_iter().flat_map(|now| {
        [Level::All, Level::Mentions, Level::Nothing]
            .map(|level| menu::plain(words(level), Change::Level(level)).chosen(level == now))
    });
    let mentions = org.alerts.get(Name::MentionsOfAll).map(|notifies| {
        let change = Change::Setting(Name::MentionsOfAll, !notifies);
        menu::plain("Suppress @all", change).checked(!notifies)
    });
    let push = org.alerts.get(Name::MobilePush).map(|pushes| {
        let change = Change::Setting(Name::MobilePush, !pushes);
        menu::plain("Mobile Push Notifications", change).checked(pushes)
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

/// The items to mute a channel and to choose its notifications.
pub fn channel<'a>(org: &Org, stream: &Stream) -> Vec<menu::Item<'a, context::Message>> {
    let mut items = vec![mute_channel(stream)];
    let shown = shown(org, stream);
    items.extend(settings(vec![levels(org, stream)], shown));
    items
}

/// The same items as groups of a separate menu, for the button in the header.
pub fn channel_groups<'a>(org: &Org, stream: &Stream) -> Groups<'a, context::Message> {
    vec![vec![mute_channel(stream)], levels(org, stream)]
}

/// The items to mute a thread or a post of a channel with this `shape`, and to
/// follow it if the server supports that.
pub fn topic<'a>(
    org: &Org,
    place: &Place,
    stream: &Stream,
    shape: Shape<'_>,
) -> Vec<menu::Item<'a, context::Message>> {
    let is_muted = org.is_muted(place);
    let set = |visibility| context::Message::Mute(place.clone(), visibility);
    let mute = set(Visibility::muting(!is_muted, stream.is_muted));
    let mut items = vec![if is_muted {
        menu::item(icon::bell, shape.word("Unmute Thread", "Unmute Post"), mute)
    } else {
        menu::item(icon::bell_off, shape.word("Mute Thread", "Mute Post"), mute)
    }];
    if api::stream::can_follow(&org.client) {
        items.push(if org.chosen(place) == Visibility::Followed {
            let words = shape.word("Unfollow Thread", "Unfollow Post");
            menu::item(icon::eye_off, words, set(Visibility::Inherit))
        } else {
            let words = shape.word("Follow Thread", "Follow Post");
            menu::item(icon::bell_ring, words, set(Visibility::Followed))
        });
    }
    items
}

fn mute_channel<'a>(stream: &Stream) -> menu::Item<'a, context::Message> {
    let place = Place::channel(stream.id);
    if stream.is_muted {
        let unmute = context::Message::Mute(place, Visibility::Inherit);
        menu::item(icon::bell, "Unmute Channel", unmute)
    } else {
        let mute = context::Message::Mute(place, Visibility::Muted);
        menu::item(icon::bell_off, "Mute Channel", mute)
    }
}

fn levels<'a>(org: &Org, stream: &Stream) -> Vec<menu::Item<'a, context::Message>> {
    let now = org.alerts.level_of(stream);
    let change = |level| context::Message::Notify(Change::LevelOf(stream.id, level));
    let default = menu::plain("Use Organization Default", change(None))
        .detail(org.alerts.level().map(words))
        .chosen(now.is_none());
    let own = [Level::All, Level::Mentions, Level::Nothing]
        .map(|level| menu::plain(words(level), change(Some(level))).chosen(now == Some(level)));
    [default].into_iter().chain(own).collect()
}

/// The current notification level of a channel: its own, or else the level of
/// the organization.
fn shown(org: &Org, stream: &Stream) -> Option<&'static str> {
    let own = org.alerts.level_of(stream);
    own.or(org.alerts.level()).map(words)
}

/// The "Notification Settings" item with these groups in a submenu, and the
/// current choice beside it. `None` if all groups are empty.
fn settings<'a, Message>(
    groups: Groups<'a, Message>,
    chosen: Option<&'static str>,
) -> Option<menu::Item<'a, Message>> {
    groups
        .iter()
        .any(|group| !group.is_empty())
        .then(|| menu::submenu(icon::bell_ring, "Notification Settings", groups).detail(chosen))
}
