//! The menu of the open organization, which opens from its name.

use ui::component::{menu, organization};
use ui::{Element, icon};

use crate::org;
use crate::org::alerts::Change;
use crate::panes::sidebar::layouts::Fallback;
use crate::panes::{Panes, alerts};

/// What is chosen in the menu of an organization.
#[derive(Debug, Clone)]
pub enum Message {
    /// Leave muted channels out of the sidebar, or show them again.
    HideMuted(bool),
    /// Change a notification setting.
    Notify(Change),
    /// Set the default view of channels, for those without a choice of their
    /// own.
    ShowAs(Fallback),
    /// Collapse every group of channels.
    CollapseGroups,
    /// Ask before marking all channels as read.
    ReadChannels,
    CopyAddress,
    OpenInBrowser,
    Settings,
    /// Ask whether to sign out.
    SignOut,
}

/// The name of the organization, which opens its menu.
pub fn view<'a>(panes: &Panes, org: &'a org::Org) -> Element<'a, Message> {
    let groups = groups(panes, org);
    organization::heading(&org.info.name, org.alerts.local.is_muted, groups)
}

/// Shared by the organization menu and the background of the sidebar.
pub fn muted<'a>(hides_muted: bool) -> menu::Item<'a, Message> {
    menu::item(
        icon::eye_off,
        "Hide Muted Channels",
        Message::HideMuted(!hides_muted),
    )
    .checked(hides_muted)
}

/// The items of the organization menu.
pub fn groups<'a>(panes: &Panes, org: &org::Org) -> Vec<Vec<menu::Item<'a, Message>>> {
    let collapse = menu::item(
        icon::chevrons_down_up,
        "Collapse All Groups",
        Message::CollapseGroups,
    );
    let fallback = panes.sidebar.layouts.fallback;
    let name = |fallback| match fallback {
        Fallback::Chats => "Chats",
        Fallback::Unrolled => "Unrolled",
        Fallback::Posts => "Posts",
    };
    let views = [Fallback::Chats, Fallback::Unrolled, Fallback::Posts]
        .map(|it| menu::plain(name(it), Message::ShowAs(it)).chosen(it == fallback));
    let view = menu::submenu(icon::layout_list, "View Channels As", vec![views.into()])
        .detail(Some(name(fallback)));
    let browser = menu::item(
        icon::external_link,
        "Open in Browser",
        Message::OpenInBrowser,
    );
    vec![
        vec![menu::item(
            icon::check_check,
            "Mark All Channels as Read",
            Message::ReadChannels,
        )],
        alerts::organization(org)
            .into_iter()
            .map(|item| item.map(Message::Notify))
            .chain([muted(panes.sidebar.hides_muted)])
            .collect(),
        vec![view, collapse],
        vec![
            menu::item(icon::copy, "Copy Server Address", Message::CopyAddress),
            browser,
        ],
        vec![menu::item(icon::settings, "Settings", Message::Settings)],
        vec![menu::item(icon::log_out, "Sign Out", Message::SignOut).danger()],
    ]
}
