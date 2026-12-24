//! Decides whether a message gets a notification.

use crate::org::hearing::Level;

/// The notification settings that apply to the conversation of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wishes {
    /// Whether it is a direct conversation instead of a channel.
    pub is_direct: bool,
    /// Whether the conversation or its whole organization is muted.
    pub is_muted: bool,
    /// Whether it is a topic that the user follows.
    pub is_followed: bool,
    /// Which messages in the channel cause notifications.
    pub level: Level,
    /// Whether direct messages and mentions of the user cause notifications.
    pub wants_personal: bool,
    /// Whether mentions of everyone do so too.
    pub wants_everyone: bool,
    /// Whether messages in followed topics cause notifications.
    pub wants_followed: bool,
}

/// Whether a message mentions the signed-in user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mention {
    /// It doesn't mention them.
    Nobody,
    /// It mentions them by name or as a member of a group.
    Person,
    /// It mentions everyone there, with @all or @topic.
    Everyone,
}

/// When a message was sent, compared to when the app received it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// It was just sent.
    New,
    /// It was sent while the app had no connection or the computer was asleep.
    Missed,
    /// It is older than the start of the app, or was loaded as part of the
    /// history.
    History,
}

/// The properties of a message that the decision depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Post {
    /// Whether the signed-in user sent it, in this app or another one.
    pub is_own: bool,
    pub is_read: bool,
    /// Whether its conversation is open in the focused window.
    pub is_in_view: bool,
    pub mention: Mention,
    pub arrival: Arrival,
}

/// The result of the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No notification.
    Silence,
    /// Its own notification.
    Notice,
    /// It is included in the one notification for missed messages.
    Summary,
}

/// Decide whether a message gets a notification.
pub fn decide(post: Post, wishes: Wishes) -> Outcome {
    let is_known = post.is_own || post.is_read || post.is_in_view;
    if is_known || wishes.is_muted {
        return Outcome::Silence;
    }
    let is_personal = match post.mention {
        Mention::Nobody => wishes.is_direct,
        Mention::Person => true,
        Mention::Everyone => wishes.is_direct || wishes.wants_everyone,
    };
    let is_wanted = match wishes.level {
        // The levels only apply to channels.
        _ if wishes.is_direct => wishes.wants_personal,
        Level::All => true,
        Level::Mentions => {
            (is_personal && wishes.wants_personal) || (wishes.is_followed && wishes.wants_followed)
        }
        Level::Nothing => false,
    };
    match post.arrival {
        _ if !is_wanted => Outcome::Silence,
        Arrival::New => Outcome::Notice,
        Arrival::Missed => Outcome::Summary,
        Arrival::History => Outcome::Silence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::{Notice, Silence, Summary};

    const POST: Post = Post {
        is_own: false,
        is_read: false,
        is_in_view: false,
        mention: Mention::Nobody,
        arrival: Arrival::New,
    };
    const MENTION: Post = Post {
        mention: Mention::Person,
        ..POST
    };
    const EVERYONE: Post = Post {
        mention: Mention::Everyone,
        ..POST
    };
    /// A channel with the default settings.
    const CHANNEL: Wishes = Wishes {
        is_direct: false,
        is_muted: false,
        is_followed: false,
        level: Level::Mentions,
        wants_personal: true,
        wants_everyone: true,
        wants_followed: true,
    };
    const DIRECT: Wishes = Wishes {
        is_direct: true,
        ..CHANNEL
    };
    const MUTED: Wishes = Wishes {
        is_muted: true,
        ..CHANNEL
    };
    const FOLLOWED: Wishes = Wishes {
        is_followed: true,
        ..CHANNEL
    };
    const SUPPRESSED: Wishes = Wishes {
        wants_everyone: false,
        ..CHANNEL
    };

    const fn at(level: Level, wishes: Wishes) -> Wishes {
        Wishes { level, ..wishes }
    }

    #[test]
    fn each_case_has_its_outcome() {
        let own = Post {
            is_own: true,
            ..MENTION
        };
        let read = Post {
            is_read: true,
            ..MENTION
        };
        let in_view = Post {
            is_in_view: true,
            ..MENTION
        };
        let missed = |post| Post {
            arrival: Arrival::Missed,
            ..post
        };
        let old = |post| Post {
            arrival: Arrival::History,
            ..post
        };
        let impersonal = |wishes| Wishes {
            wants_personal: false,
            wants_followed: false,
            ..wishes
        };
        for (name, post, wishes, expected) in [
            ("in a channel", POST, CHANNEL, Silence),
            ("a mention by name", MENTION, CHANNEL, Notice),
            ("a mention of everyone", EVERYONE, CHANNEL, Notice),
            ("a suppressed @all", EVERYONE, SUPPRESSED, Silence),
            ("by name beside that", MENTION, SUPPRESSED, Notice),
            ("a direct message", POST, DIRECT, Notice),
            ("in a followed topic", POST, FOLLOWED, Notice),
            // Muted conversations never cause a notification.
            ("muted", POST, MUTED, Silence),
            ("muted, by name", MENTION, MUTED, Silence),
            ("muted, @all", EVERYONE, MUTED, Silence),
            ("muted, all", MENTION, at(Level::All, MUTED), Silence),
            (
                "direct, in a muted organization",
                POST,
                Wishes {
                    is_muted: true,
                    ..DIRECT
                },
                Silence,
            ),
            // The level of the channel or the organization.
            ("all", POST, at(Level::All, CHANNEL), Notice),
            (
                "all, @all suppressed",
                EVERYONE,
                at(Level::All, SUPPRESSED),
                Notice,
            ),
            ("nothing", POST, at(Level::Nothing, CHANNEL), Silence),
            (
                "nothing, by name",
                MENTION,
                at(Level::Nothing, CHANNEL),
                Silence,
            ),
            (
                "nothing, followed",
                POST,
                at(Level::Nothing, FOLLOWED),
                Silence,
            ),
            ("nothing, direct", POST, at(Level::Nothing, DIRECT), Notice),
            // Messages that the user sent, read or is looking at.
            ("one's own", own, CHANNEL, Silence),
            ("one's own, direct", own, DIRECT, Silence),
            ("read elsewhere", read, CHANNEL, Silence),
            ("on the screen", in_view, CHANNEL, Silence),
            ("on the screen, direct", in_view, DIRECT, Silence),
            // The arrival: just sent, missed or history.
            ("missed", missed(MENTION), CHANNEL, Summary),
            ("missed, direct", missed(POST), DIRECT, Summary),
            ("missed, not wanted", missed(POST), CHANNEL, Silence),
            ("missed, muted", missed(MENTION), MUTED, Silence),
            ("from history", old(MENTION), CHANNEL, Silence),
            ("from history, direct", old(POST), DIRECT, Silence),
            // Settings that were turned off, for example in another Zulip
            // client.
            ("impersonal", MENTION, impersonal(CHANNEL), Silence),
            ("impersonal, direct", POST, impersonal(DIRECT), Silence),
            ("impersonal, followed", POST, impersonal(FOLLOWED), Silence),
            (
                "impersonal, all",
                POST,
                at(Level::All, impersonal(CHANNEL)),
                Notice,
            ),
        ] {
            assert_eq!(decide(post, wishes), expected, "{name}");
        }
    }
}
