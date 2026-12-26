//! The kind of a channel, which decides its icon.

use canard_model::stream;
use ui::component::conversation::Channel;

use super::State;
use super::layouts::View;
use crate::org;

/// Resolve a stream's effective topics policy by folding the realm-level
/// default in when the stream defers (`Inherit` or missing).
///
/// Returns `None` only when we have no signal at all — neither the stream
/// nor the realm carried the field (pre-FL-392 server). Callers treat that
/// as "unknown" and fall back to the topic-count heuristic.
pub fn effective_policy(
    stream: &stream::Stream,
    realm_topics_policy: Option<stream::topics::Policy>,
) -> Option<stream::topics::Policy> {
    match stream.topics_policy {
        None | Some(stream::topics::Policy::Inherit) => realm_topics_policy,
        explicit => explicit,
    }
}

/// Whether a stream can have a chat of its own, where messages need no topic.
pub fn allows_chat(org: &org::Org, stream: &stream::Stream) -> bool {
    let policy = effective_policy(stream, org.realm_topics_policy);
    policy != Some(stream::topics::Policy::DisableEmptyTopic)
}

/// Whether a stream can have topics with a name, to show as threads or posts.
pub fn allows_topics(org: &org::Org, stream: &stream::Stream) -> bool {
    let policy = effective_policy(stream, org.realm_topics_policy);
    policy != Some(stream::topics::Policy::EmptyTopicOnly)
}

/// Whether messages to a stream need a topic. Such a stream is a forum, unless
/// it is a rules, announcements or private channel.
///
/// The effective `topics_policy` (Zulip FL 392+) decides. When neither the
/// stream nor the realm has one, a stream with two or more topics counts as a
/// forum. The number of topics is taken when the channel is opened, so it does
/// not change while the channel is open.
pub(super) fn is_by_topic(state: &State, org: &org::Org, stream: &stream::Stream) -> bool {
    match effective_policy(stream, org.realm_topics_policy) {
        Some(stream::topics::Policy::DisableEmptyTopic) => true,
        Some(
            stream::topics::Policy::Inherit
            | stream::topics::Policy::AllowEmptyTopic
            | stream::topics::Policy::EmptyTopicOnly,
        ) => false,
        None => state.count(org, stream.id) >= 2,
    }
}

/// The kind of a channel, which decides its icon. The first that fits wins. A
/// rules, announcements or private channel can still open to a list of posts,
/// see [`Shape`](super::Shape).
pub fn kind(state: &State, org: &org::Org, stream: &stream::Stream) -> Channel {
    match particular(stream) {
        Some(kind) => kind,
        None if shows_posts(state, org, stream) => Channel::Forum,
        None => Channel::Public,
    }
}

/// The kinds that do not depend on how the channel is shown: rules,
/// announcements and private.
pub(super) fn particular(stream: &stream::Stream) -> Option<Channel> {
    if has_rules(&stream.name) {
        Some(Channel::Rules)
    } else if stream.is_announcements {
        Some(Channel::Announcements)
    } else {
        stream.invite_only.then_some(Channel::Private)
    }
}

/// Whether a public stream shows posts: because the user chose that, or because
/// its messages need a topic.
fn shows_posts(state: &State, org: &org::Org, stream: &stream::Stream) -> bool {
    match state.layouts.wanted(stream.id) {
        Some(View::Posts(_)) => allows_topics(org, stream),
        Some(View::Unrolled) if allows_topics(org, stream) => false,
        Some(View::Chat) if allows_chat(org, stream) => false,
        _ => is_by_topic(state, org, stream),
    }
}

/// Whether a channel is a rules channel, judging by its name. Zulip has no
/// setting for that.
fn has_rules(name: &str) -> bool {
    const NAMES: [&str; 4] = [
        "rules",
        "rules-and-information",
        "guidelines",
        "code-of-conduct",
    ];
    NAMES.iter().any(|rules| name.eq_ignore_ascii_case(rules))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn stream_with_policy(policy: Option<stream::topics::Policy>) -> stream::Stream {
        stream::Stream {
            topics_policy: policy,
            ..fixture::channel(1, "test", "")
        }
    }

    #[test]
    fn effective_policy_uses_explicit_stream_policy() {
        let s = stream_with_policy(Some(stream::topics::Policy::DisableEmptyTopic));
        // Explicit stream policy wins over realm default.
        assert_eq!(
            effective_policy(&s, Some(stream::topics::Policy::AllowEmptyTopic)),
            Some(stream::topics::Policy::DisableEmptyTopic)
        );
    }

    #[test]
    fn effective_policy_inherits_from_realm() {
        let s = stream_with_policy(Some(stream::topics::Policy::Inherit));
        assert_eq!(
            effective_policy(&s, Some(stream::topics::Policy::DisableEmptyTopic)),
            Some(stream::topics::Policy::DisableEmptyTopic)
        );
    }

    #[test]
    fn effective_policy_missing_stream_policy_falls_back_to_realm() {
        let s = stream_with_policy(None);
        assert_eq!(
            effective_policy(&s, Some(stream::topics::Policy::AllowEmptyTopic)),
            Some(stream::topics::Policy::AllowEmptyTopic)
        );
    }

    #[test]
    fn effective_policy_missing_both_returns_none() {
        let s = stream_with_policy(None);
        assert_eq!(effective_policy(&s, None), None);

        // Inherit with no realm policy also returns None — the caller
        // treats this as "unknown" and applies the topic-count fallback.
        let s = stream_with_policy(Some(stream::topics::Policy::Inherit));
        assert_eq!(effective_policy(&s, None), None);
    }

    #[test]
    fn each_channel_has_the_first_mark_that_fits() {
        let mut org = fixture::org();
        let panes = org.panes.take().unwrap();
        let mark = |change: fn(&mut stream::Stream)| {
            let mut stream = stream_with_policy(Some(stream::topics::Policy::DisableEmptyTopic));
            change(&mut stream);
            kind(&panes.sidebar, &org, &stream)
        };
        assert_eq!(mark(|_| {}), Channel::Forum);
        assert_eq!(
            mark(|stream| stream.topics_policy = Some(stream::topics::Policy::AllowEmptyTopic)),
            Channel::Public
        );
        assert_eq!(mark(|stream| stream.invite_only = true), Channel::Private);
        assert_eq!(
            mark(|stream| {
                stream.invite_only = true;
                stream.is_announcements = true;
            }),
            Channel::Announcements
        );
        assert_eq!(
            mark(|stream| {
                stream.is_announcements = true;
                stream.name = "Guidelines".into();
            }),
            Channel::Rules
        );
        assert_eq!(
            mark(|stream| stream.name = "rules of thumb".into()),
            Channel::Forum
        );
    }
}
