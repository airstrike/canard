//! The events of a server, as they happen.

use crate::presence;

mod backoff;
pub mod channel;
mod connection;
pub mod direct;
mod emoji;
pub mod folder;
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
#[non_exhaustive]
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
#[non_exhaustive]
pub struct Initial {
    /// Streams the user is subscribed to.
    pub subscriptions: Vec<canard_model::stream::Stream>,
    /// Everyone in the organization with an account that is in use.
    pub realm_users: Vec<canard_model::user::User>,
    /// People who can still turn up in messages: those whose account was
    /// deactivated, and the bots of the server itself.
    pub others: Vec<canard_model::user::User>,
    /// What the organization asks people to say about themselves.
    pub fields: Vec<canard_model::profile::Field>,
    /// The realm's display name (e.g., "iced").
    pub realm_name: String,
    /// Relative URL for the realm icon (e.g., "/user_avatars/2/realm/icon.png").
    pub realm_icon_url: Option<String>,
    /// Realm-level default topics policy (Zulip FL 392+). `None` on older
    /// servers that don't send the field. Used to resolve subscriptions
    /// whose own `topics_policy` is `Inherit` or absent.
    pub realm_topics_policy: Option<canard_model::stream::topics::Policy>,
    /// The folders that channels are grouped in. Empty before feature level
    /// 389.
    pub folders: Vec<canard_model::folder::Folder>,
    /// What people say they are up to, by who that is.
    pub statuses: std::collections::HashMap<i64, canard_model::status::Status>,
    /// The groups that people can be mentioned by.
    pub groups: Vec<canard_model::group::Group>,
    /// The authenticated user's ID.
    pub self_user_id: i64,
    /// The topics that this person hears more or less of than of their channel.
    pub topics: Vec<topic::Preference>,
    /// What this person may do to messages.
    pub rights: rights::Rights,
    /// The organization's own emoji.
    pub custom_emoji: Vec<canard_model::emoji::Custom>,
    /// The address of the file with the names of Unicode's emoji. `None`
    /// before feature level 140.
    pub emoji_names_url: Option<String>,
    /// Initial presence records, parsed from the slim-presence map.
    pub presences: Vec<presence::Info>,
    /// The messages that were not read, muted ones too.
    pub unread: Vec<unread::Message>,
    /// Whether there are so many that the oldest are left out.
    pub is_unread_cut: bool,
    /// The direct conversations of late, in no order.
    pub recent: Vec<direct::Recent>,
    /// To whom this person may write.
    pub direct: direct::Rights,
    /// What goes for typing notices.
    pub typing: typing::Policy,
    /// What this person chose for all of the organization.
    pub settings: setting::Settings,
}

/// Typed events from the Zulip event queue.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    /// A new message.
    Message(canard_model::message::Message),
    /// A message was edited.
    UpdateMessage {
        message_id: i64,
        content: Option<String>,
        rendered_content: Option<String>,
        topic: Option<String>,
        /// Every message that `topic` and `new_stream_id` apply to,
        /// `message_id` included. The content is only that one's.
        message_ids: Vec<i64>,
        /// The channel they moved to, if they left theirs.
        new_stream_id: Option<i64>,
        /// The channel they were in.
        stream_id: Option<i64>,
        /// The topic they were in, if they left it.
        old_topic: Option<String>,
        /// Whether all of that topic moved along, also what is not known here.
        is_whole_topic: bool,
    },
    /// A message was deleted.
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
    /// The signed-in person wants to hear more or less of a topic.
    Topic(topic::Preference),
    /// The signed-in person may do more or less to messages.
    Rights(rights::Rights),
    /// The signed-in person may write to more or fewer people.
    Direct(direct::Rights),
    /// They starred these messages, or took the stars away.
    Starred {
        message_ids: Vec<i64>,
        is_starred: bool,
    },
    /// They read messages, here or elsewhere, or marked them as unread.
    Unread(unread::Change),
    /// All emoji of the organization, after one came or went.
    CustomEmoji(Vec<canard_model::emoji::Custom>),
    /// The folders of the organization changed.
    Folder(folder::Change),
    /// Someone joined the organization, has another role, or is no longer
    /// active.
    User(user::Change),
    /// Presence update.
    Presence(presence::Info),
    /// Someone says what they are up to.
    Status {
        user_id: i64,
        change: canard_model::status::Change,
    },
    /// Someone started typing, or stopped.
    Typing(typing::Notice),
    /// Other rules go for typing notices.
    TypingPolicy(typing::Policy),
    /// They chose something else for all of the organization.
    Setting { name: setting::Name, value: bool },
    /// Server heartbeat -- no action needed.
    Heartbeat,
}
