//! The measurements that components share.

use iced::Em;

// Type scale
/// Time in the gutter.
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
/// How much closer than usual the letters of the interface font are. Code,
/// icons and emoji keep their own distance.
pub(crate) const TRACKING: Em = Em(-0.01);

/// Line height of labels and names.
pub const LEADING: f32 = 1.3;
/// The line pitch of a message, in pixels.
pub const LINE: f32 = 22.0;

/// The corner radius of rows, controls and panels.
pub const RADIUS: f32 = 8.0;
/// The corner radius of an organization's tile.
pub const RADIUS_TILE: f32 = 12.0;
/// The corner radius of the panel with the sidebar and the conversation.
pub const RADIUS_PANEL: f32 = 12.0;

// Layout
/// The strip at the top of the window that holds its controls.
pub const TITLE_BAR: f32 = 32.0;
/// The rail of organizations.
pub const RAIL: f32 = 72.0;
/// An organization's tile.
pub const TILE: f32 = 40.0;
/// The channel sidebar.
pub const SIDEBAR: f32 = 264.0;
/// The member list.
pub const MEMBERS: f32 = 240.0;
/// The card of a person beside the conversation with them.
pub const PROFILE: f32 = 300.0;
/// A conversation narrower than this leaves the member list out.
pub const MEMBERS_BREAKPOINT: f32 = 860.0;
/// The least that a conversation needs when there is another beside it.
pub const CONVERSATION_LEAST: f32 = 370.0;
/// The headers of the sidebar and the conversation.
pub const HEADER: f32 = 48.0;
/// The composer with one line of text, and the user bar.
pub const DOCK: f32 = 56.0;
/// Space around floating boxes and rows.
pub const MARGIN: f32 = 8.0;
/// One row of the sidebar, with the space between rows.
pub const ROW: f32 = 34.0;
/// One item of a menu.
pub const MENU_ITEM: f32 = 32.0;
/// Where the name in a sidebar row starts, measured from its surface.
pub const ROW_LABEL: f32 = 34.0;

// People
/// The avatar beside a message.
pub const AVATAR: f32 = 40.0;
/// The avatar in the member list and the user bar.
pub const AVATAR_ROW: f32 = 32.0;
/// The avatar beside a quoted message.
pub const AVATAR_QUOTE: f32 = 16.0;
/// How much people who are offline fade.
pub const OFFLINE_OPACITY: f32 = 0.4;

// Messages
/// Space on both sides of a message's avatar.
pub const GUTTER_INSET: f32 = 16.0;
/// Where a message's text starts.
pub const GUTTER: f32 = GUTTER_INSET + AVATAR + GUTTER_INSET;
/// Space above the first message of a group.
pub const GROUP_GAP: f32 = 15.0;
