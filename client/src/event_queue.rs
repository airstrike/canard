//! The event queue of a server: the initial state and the events after it.

use crate::presence;

mod backoff;
pub mod channel;
mod connection;
pub mod direct;
mod emoji;
pub mod folder;
mod linkifier;
mod parse;
pub mod reaction;
mod registration;
pub mod rights;
pub mod setting;
pub mod subscription;
pub mod topic;
pub mod typing;
pub mod unread;
pub mod user;

pub use connection::connect;

/// Connection-lifecycle signals emitted by the event queue to the UI.
#[derive(Debug, Clone)]
#[expect(
    clippy::large_enum_variant,
    reason = "only the start of a connection is large, and few signals wait at once"
)]
pub enum Signal {
    /// Successfully registered and received initial state.
    Connected(Initial),
    /// A real-time event from the server.
    Dispatch(Event),
    /// Connection lost or queue expired; will reconnect.
    Disconnected,
}

/// Initial state received when registering an event queue.
#[derive(Debug, Clone, Default)]
pub struct Initial {
    /// Streams the user is subscribed to.
    pub subscriptions: Vec<canard_model::stream::Stream>,
    /// Everyone in the organization with an active account, bots included.
    pub realm_users: Vec<canard_model::user::User>,
    /// Users who can still appear in messages: deactivated accounts, and the
    /// system bots of the server.
    pub others: Vec<canard_model::user::User>,
    /// The custom profile fields of the organization.
    pub fields: Vec<canard_model::profile::Field>,
    /// The realm's display name (e.g., "iced").
    pub realm_name: String,
    /// Relative URL for the realm icon (e.g., "/user_avatars/2/realm/icon.png").
    pub realm_icon_url: Option<String>,
    /// Realm-level default topics policy (Zulip FL 392+). `None` on older
    /// servers that don't send the field. Used to resolve subscriptions
    /// whose own `topics_policy` is `Inherit` or absent.
    pub realm_topics_policy: Option<canard_model::stream::topics::Policy>,
    /// The folders that group channels in the sidebar. Empty before feature
    /// level 389.
    pub folders: Vec<canard_model::folder::Folder>,
    /// The status that users set, by user id.
    pub statuses: std::collections::HashMap<i64, canard_model::status::Status>,
    /// The user groups that can be mentioned. Deactivated ones are left out.
    pub groups: Vec<canard_model::group::Group>,
    /// The authenticated user's ID.
    pub self_user_id: i64,
    /// The topics that the signed-in user muted, unmuted or followed.
    pub topics: Vec<topic::Preference>,
    /// What the signed-in user may do to messages.
    pub rights: rights::Rights,
    /// The custom emoji of the organization.
    pub custom_emoji: Vec<canard_model::emoji::Custom>,
    /// The linkifiers of the organization, the first to apply first. Empty
    /// before feature level 176.
    pub linkifiers: Vec<canard_model::linkifier::Linkifier>,
    /// The address of the JSON file with the names of the Unicode emoji. `None`
    /// before feature level 140.
    pub emoji_names_url: Option<String>,
    /// Initial presence records, parsed from the slim-presence map.
    pub presences: Vec<presence::Info>,
    /// The unread messages, including those in muted channels and topics.
    pub unread: Vec<unread::Message>,
    /// Whether there are too many unread messages, so that the server left out
    /// the oldest.
    pub is_unread_cut: bool,
    /// The recent direct conversations, in no particular order.
    pub recent: Vec<direct::Recent>,
    /// Who the signed-in user may send direct messages to.
    pub direct: direct::Rights,
    /// The settings for typing notifications.
    pub typing: typing::Policy,
    /// The notification settings that the signed-in user has for the whole
    /// organization.
    pub settings: setting::Settings,
}

/// Typed events from the Zulip event queue.
#[derive(Debug, Clone)]
pub enum Event {
    /// A new message.
    Message(canard_model::message::Message),
    /// A message was edited, or messages were moved to another topic or
    /// channel.
    UpdateMessage {
        message_id: i64,
        content: Option<String>,
        rendered_content: Option<String>,
        topic: Option<canard_model::topic::Name>,
        /// Every message that `topic` and `new_stream_id` apply to, including
        /// `message_id`. `content` only applies to `message_id`.
        message_ids: Vec<i64>,
        /// The channel they were moved to, if they were moved to another one.
        new_stream_id: Option<i64>,
        /// The channel they were in before.
        stream_id: Option<i64>,
        /// The topic they were in before, if they were moved to another one.
        old_topic: Option<canard_model::topic::Name>,
        /// Whether the whole topic was moved, including messages that Canard
        /// hasn't loaded.
        is_whole_topic: bool,
    },
    /// One or more messages were deleted.
    DeleteMessage { message_ids: Vec<i64> },
    /// A reaction was added or removed.
    Reaction {
        message_id: i64,
        reaction: canard_model::reaction::Reaction,
        op: reaction::Op,
    },
    /// Stream subscription added/removed/updated.
    Subscription {
        op: subscription::Op,
        subscriptions: Vec<canard_model::stream::Stream>,
    },
    /// A property of one channel changed.
    Channel {
        stream_id: i64,
        change: channel::Change,
    },
    /// The signed-in user changed the visibility of a topic, for example muted
    /// it.
    Topic(topic::Preference),
    /// The permissions of the signed-in user for messages changed.
    Rights(rights::Rights),
    /// The people that the signed-in user may send direct messages to changed.
    Direct(direct::Rights),
    /// The signed-in user starred these messages, or removed the star.
    Starred {
        message_ids: Vec<i64>,
        is_starred: bool,
    },
    /// The signed-in user marked messages as read or unread, in this app or
    /// another.
    Unread(unread::Change),
    /// A custom emoji was added or removed. This is the new list of all of
    /// them.
    CustomEmoji(Vec<canard_model::emoji::Custom>),
    /// A linkifier was added, changed, moved or removed. This is the new list of
    /// all of them.
    Linkifiers(Vec<canard_model::linkifier::Linkifier>),
    /// A channel folder was added or changed, or the folders were reordered.
    Folder(folder::Change),
    /// Someone joined the organization, got another role, or had their account
    /// deactivated or reactivated.
    User(user::Change),
    /// Presence update.
    Presence(presence::Info),
    /// A user changed their status.
    Status {
        user_id: i64,
        change: canard_model::status::Change,
    },
    /// Someone started or stopped typing.
    Typing(typing::Notice),
    /// The settings for typing notifications changed.
    TypingPolicy(typing::Policy),
    /// The signed-in user changed a notification setting for the whole
    /// organization.
    Setting { name: setting::Name, value: bool },
    /// Server heartbeat -- no action needed.
    Heartbeat,
}
