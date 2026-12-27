//! Sizes that several components share.

use iced::Em;

/// The current size of an interface role, without scaling icons or layout.
pub(crate) fn interface(size: f32) -> f32 {
    crate::font::typography::current().interface(size)
}

// Type scale
/// Unread counts, the "NEW" tag and the shortcuts in a menu.
pub const TEXT_TINY: f32 = 11.0;
/// Times, captions and dividers.
pub const TEXT_SMALL: f32 = 12.0;
/// Section and field labels, descriptions.
pub const TEXT_LABEL: f32 = 13.0;
/// Reaction counts, replies and secondary rows.
pub const TEXT_BASE: f32 = 14.0;
/// Messages, names and rows.
pub const TEXT_BODY: f32 = 15.0;
/// The name of the open organization or channel.
pub const TEXT_LARGE: f32 = 16.0;
/// The title of a post in a forum.
pub const TEXT_POST: f32 = 17.0;
/// Dialog and empty state titles.
pub const TEXT_TITLE: f32 = 20.0;
/// Welcome and sign-in titles.
pub const TEXT_DISPLAY: f32 = 26.0;
/// The letter spacing of the interface font. Code, icons and emoji keep the
/// spacing of their own fonts.
pub(crate) const TRACKING: Em = Em(-0.01);

/// The relative line height of labels and names.
pub const LEADING: f32 = 1.3;
/// The line height of a message, in pixels.
pub const LINE: f32 = 22.0;

/// The corner radius of rows, controls and panels.
pub const RADIUS: f32 = 8.0;
/// The corner radius of an organization's tile.
pub const RADIUS_TILE: f32 = 12.0;
/// The corner radius of the panel with the sidebar and the conversation.
pub const RADIUS_PANEL: f32 = 12.0;

// Layout
/// The height of the bar at the top of the window that holds the window's own
/// buttons.
pub const TITLE_BAR: f32 = 32.0;
/// The width of the rail, the bar of organizations at the left edge.
pub const RAIL: f32 = 72.0;
/// The size of an organization's tile.
pub const TILE: f32 = 40.0;
/// The width of the channel sidebar.
pub const SIDEBAR: f32 = 264.0;
/// The width of the member list.
pub const MEMBERS: f32 = 240.0;
/// The width of a profile card, and of the profile beside a direct message.
pub const PROFILE: f32 = 300.0;
/// If a conversation is narrower than this, the member list doesn't fit beside
/// it.
pub const MEMBERS_BREAKPOINT: f32 = 860.0;
/// The minimum width of each of two conversations side by side.
pub const CONVERSATION_MIN: f32 = 370.0;
/// The height of the headers of the sidebar and the conversation.
pub const HEADER: f32 = 48.0;
/// The height of the user bar, and of the composer with one line of text.
pub const DOCK: f32 = 56.0;
/// The user bar and one-line composer in Compact Chat. Keep a little room
/// above and below the text even at the largest message size.
pub fn compact_dock() -> f32 {
    (crate::font::typography::current().message().line() + 10.0).max(36.0)
}

/// The space around floating panels and rows.
pub const MARGIN: f32 = 8.0;
/// The height of a row of the sidebar, with the space between rows.
pub const ROW: f32 = 34.0;
/// The height of a menu item.
pub const MENU_ITEM: f32 = 32.0;
/// The distance from the left edge of a sidebar row's background to the name in
/// it.
pub const ROW_LABEL: f32 = 34.0;

// People
/// The size of the avatar beside a message.
pub const AVATAR: f32 = 40.0;
/// The size of the avatar in the member list and the user bar.
pub const AVATAR_ROW: f32 = 32.0;
/// The size of the avatar beside a quoted message.
pub const AVATAR_QUOTE: f32 = 16.0;
/// The opacity of people who are offline.
pub const OFFLINE_OPACITY: f32 = 0.4;

// Messages
/// The space on each side of a message's avatar.
pub const GUTTER_INSET: f32 = 16.0;
/// The distance from the left edge of a message to its text.
pub const GUTTER: f32 = GUTTER_INSET + AVATAR + GUTTER_INSET;
/// The space above the first message of a group.
pub const GROUP_GAP: f32 = 15.0;
