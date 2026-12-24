//! The menu of the open organization, which opens from its name.

use ui::component::{menu, organization};
use ui::{Element, icon};

use crate::app::stream::layouts::Common;
use crate::app::{App, hearing};
use crate::org;
use crate::org::hearing::Wish;

/// What is chosen in the menu of an organization.
#[derive(Debug, Clone)]
pub enum Message {
    /// Leave muted channels out of the sidebar, or show them again.
    HideMuted(bool),
    /// Change a notification setting.
    Wish(Wish),
    /// Set the default view of channels, for those without a choice of their
    /// own.
    ShowAs(Common),
    /// Collapse every group of channels.
    CollapseGroups,
    /// Mark every message as read.
    ReadAll,
    CopyAddress,
    OpenInBrowser,
    Settings,
    /// Ask whether to sign out.
    SignOut,
}

/// The name of the organization, which opens its menu.
pub fn view<'a>(app: &App, org: &'a org::Org) -> Element<'a, Message> {
    let groups = groups(app, org);
    organization::heading(&org.info.name, org.hearing.local.is_muted, groups)
}

/// The items of the organization menu.
pub fn groups<'a>(app: &App, org: &org::Org) -> Vec<Vec<menu::Item<'a, Message>>> {
    let hides_muted = app.streams.hides_muted;
    let muted = menu::item(
        icon::eye_off,
        "Hide Muted Channels",
        Message::HideMuted(!hides_muted),
    );
    let collapse = menu::item(
        icon::chevrons_down_up,
        "Collapse All Groups",
        Message::CollapseGroups,
    );
    let common = app.streams.layouts.common;
    let name = |common| match common {
        Common::Chats => "Chats",
        Common::Unrolled => "Unrolled",
        Common::Posts => "Posts",
    };
    let views = [Common::Chats, Common::Unrolled, Common::Posts]
        .map(|it| menu::plain(name(it), Message::ShowAs(it)).chosen(it == common));
    let view = menu::submenu(icon::layout_list, "View Channels As", vec![views.into()])
        .detail(Some(name(common)));
    let browser = menu::item(
        icon::external_link,
        "Open in Browser",
        Message::OpenInBrowser,
    );
    vec![
        vec![menu::item(
            icon::check_check,
            "Mark All as Read",
            Message::ReadAll,
        )],
        hearing::organization(org)
            .into_iter()
            .map(|item| item.map(Message::Wish))
            .chain([muted.checked(hides_muted)])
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
