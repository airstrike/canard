//! What a channel opens to.

use canard_client::api;
use canard_model::stream::{Stream, topics};
use canard_model::topic::Name;

use super::layouts::{Fallback, View};
use super::{State, kind};
use crate::org;

/// What a channel opens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape<'a> {
    /// A list of posts, one for each topic.
    Posts,
    /// The channel's own chat.
    Chat {
        /// The topic that is this chat. Usually it has an empty name. If the
        /// channel needs topics but has only one, it is that topic.
        home: &'a Name,
        /// Whether the channel can have other topics, which are its threads.
        has_threads: bool,
    },
    /// The messages of all its topics in one list. The topics are its threads.
    Unrolled {
        /// The topic for messages without a topic, if the channel allows them.
        unnamed: Option<&'a Name>,
    },
    /// Not known, because the topics are still loading.
    Unknown,
}

impl<'a> Shape<'a> {
    /// What `stream` opens to: the view that the user chose for it, if the
    /// channel supports that, or else the default.
    pub fn of(state: &'a State, org: &org::Org, stream: &Stream) -> Self {
        let own = state.layouts.chosen(stream.id);
        match own {
            Some(View::Posts(_)) if kind::allows_topics(org, stream) => Self::Posts,
            Some(View::Unrolled) if kind::allows_topics(org, stream) => {
                Self::unrolled(state, org, stream)
            }
            Some(View::Chat) if kind::allows_chat(org, stream) => {
                match Self::initial(state, org, stream) {
                    chat @ Self::Chat { .. } => chat,
                    Self::Posts | Self::Unrolled { .. } | Self::Unknown => Self::Chat {
                        home: unnamed(state, stream.id),
                        has_threads: true,
                    },
                }
            }
            _ => Self::fallback(state, org, stream),
        }
    }

    /// What `stream` opens to without a choice for this channel.
    pub fn fallback(state: &'a State, org: &org::Org, stream: &Stream) -> Self {
        match state.layouts.fallback {
            Fallback::Posts if kind::allows_topics(org, stream) => Self::Posts,
            Fallback::Unrolled if kind::allows_topics(org, stream) => {
                Self::unrolled(state, org, stream)
            }
            _ => Self::initial(state, org, stream),
        }
    }

    fn unrolled(state: &'a State, org: &org::Org, stream: &Stream) -> Self {
        let unnamed = kind::allows_chat(org, stream).then(|| unnamed(state, stream.id));
        Self::Unrolled { unnamed }
    }

    /// What `stream` opens to without any choice by the user.
    ///
    /// The topics policy decides whether a channel has a chat of its own. Older
    /// servers have no policies. There, a channel opens to posts if it had
    /// several topics when it was opened.
    fn initial(state: &'a State, org: &org::Org, stream: &Stream) -> Self {
        let chat = |has_threads| Self::Chat {
            home: Name::UNNAMED,
            has_threads,
        };
        if kind::particular(stream).is_none() && kind::is_by_topic(state, org, stream) {
            return Self::Posts;
        }
        let policy = kind::effective_policy(stream, org.realm_topics_policy);
        let allows_chat = match policy {
            Some(topics::Policy::EmptyTopicOnly) => return chat(false),
            Some(topics::Policy::DisableEmptyTopic) => false,
            Some(topics::Policy::Inherit | topics::Policy::AllowEmptyTopic) => return chat(true),
            None => true,
        };
        let topics = state.topics.get(&stream.id).map(Vec::as_slice);
        let only = match topics {
            Some([only]) => Some(&only.name),
            _ => None,
        };
        let sole = state.sole(stream.id).or(only);
        match (sole, topics) {
            (Some(home), _) if allows_chat || !home.is_empty() => Self::Chat {
                home,
                has_threads: true,
            },
            (_, Some([])) if allows_chat => chat(true),
            (_, Some(_)) => Self::Posts,
            (_, None) if state.failed.contains(&stream.id) => Self::Posts,
            (_, None) if state.count(org, stream.id) >= 2 => Self::Posts,
            (_, None) => Self::Unknown,
        }
    }

    /// The topic that is the channel's own chat, if it has one.
    pub fn home(self) -> Option<&'a Name> {
        match self {
            Self::Chat { home, .. } => Some(home),
            Self::Posts | Self::Unrolled { .. } | Self::Unknown => None,
        }
    }

    /// Whether its topics are called threads. Topics are threads if the channel
    /// opens to a conversation, and posts otherwise.
    pub fn is_threaded(self) -> bool {
        matches!(self, Self::Chat { .. } | Self::Unrolled { .. })
    }

    /// Pick the word for a topic of this channel.
    pub fn word(self, thread: &'static str, post: &'static str) -> &'static str {
        if self.is_threaded() { thread } else { post }
    }

    /// Whether the channel can have topics that open on their own.
    pub fn has_topics(self) -> bool {
        match self {
            Self::Posts | Self::Unrolled { .. } => true,
            Self::Chat { has_threads, .. } => has_threads,
            Self::Unknown => false,
        }
    }
}

/// The topic for messages without a topic. Older servers have a name for it,
/// such as "(no topic)", which is then in their topic lists.
fn unnamed(state: &State, stream_id: i64) -> &Name {
    let mut names = state.listing(stream_id).topics().iter();
    let unnamed = names.find(|topic| api::message::is_unnamed(topic.name.as_str()));
    unnamed.map_or(Name::UNNAMED, |topic| &topic.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::panes::sidebar::layouts::{Layout, Layouts};
    use canard_model::topic::Topic;

    fn shape(names: Option<&[&str]>, change: impl Fn(&mut Stream)) -> String {
        shown(names, change, |_| {})
    }

    /// The same after `chose` changed the layouts.
    fn shown(
        names: Option<&[&str]>,
        change: impl Fn(&mut Stream),
        chose: impl Fn(&mut Layouts),
    ) -> String {
        let mut org = fixture::org();
        let mut stream = fixture::channel(9, "watercooler", "");
        change(&mut stream);
        let mut panes = org.panes.take().unwrap();
        panes.sidebar.topics.extend(names.map(|names| {
            let topics = names.iter().map(|name| Topic {
                name: (*name).into(),
                max_id: 1,
            });
            (9, topics.collect())
        }));
        chose(&mut panes.sidebar.layouts);
        format!("{:?}", Shape::of(&panes.sidebar, &org, &stream))
    }

    fn chat(home: &str) -> String {
        format!("Chat {{ home: Name({home:?}), has_threads: true }}")
    }

    fn allows(it: &mut Stream) {
        it.topics_policy = Some(topics::Policy::AllowEmptyTopic);
    }

    /// An announcements channel where messages need a topic.
    fn announcements(it: &mut Stream) {
        it.is_announcements = true;
        it.topics_policy = Some(topics::Policy::DisableEmptyTopic);
    }

    #[test]
    fn a_channel_that_allows_a_chat_opens_to_it_whatever_its_topics() {
        for names in [
            None,
            Some(&[][..]),
            Some(&[""]),
            Some(&["iced"]),
            Some(&["", "iced", "rust"]),
            Some(&["iced", "rust"]),
        ] {
            assert_eq!(shape(names, allows), chat(""), "{names:?}");
        }
    }

    #[test]
    fn a_channel_without_a_chat_opens_to_its_posts() {
        for names in [&[][..], &[""], &["iced", "rust"], &["", "iced"]] {
            assert_eq!(shape(Some(names), announcements), "Posts", "{names:?}");
        }
        assert_eq!(shape(Some(&["iced"]), announcements), chat("iced"));
        let forum = |it: &mut Stream| it.topics_policy = Some(topics::Policy::DisableEmptyTopic);
        assert_eq!(shape(Some(&["iced"]), forum), "Posts");
        assert_eq!(shape(None, announcements), "Unknown");
    }

    const POSTS: View = View::Posts(Layout::List);

    fn all_posts(it: &mut Layouts) {
        it.fallback = Fallback::Posts;
    }

    #[test]
    fn a_channel_opens_to_what_was_chosen_for_it() {
        let names = Some(&["", "iced"][..]);
        let as_posts = |it: &mut Layouts| it.choose(9, Some(POSTS));
        let as_chat = |it: &mut Layouts| {
            it.fallback = Fallback::Posts;
            it.choose(9, Some(View::Chat));
        };
        assert_eq!(shown(names, allows, as_posts), "Posts");
        assert_eq!(shown(None, allows, all_posts), "Posts");
        assert_eq!(shown(names, allows, as_chat), chat(""));
        assert_eq!(shown(Some(&["iced"]), announcements, as_posts), "Posts");
    }

    #[test]
    fn a_layout_that_the_channel_does_not_allow_is_ignored() {
        let named = |it: &mut Stream| it.topics_policy = Some(topics::Policy::DisableEmptyTopic);
        let unnamed = |it: &mut Stream| it.topics_policy = Some(topics::Policy::EmptyTopicOnly);
        let as_chat = |it: &mut Layouts| it.choose(9, Some(View::Chat));
        let as_posts = |it: &mut Layouts| it.choose(9, Some(POSTS));
        let names = Some(&["iced", "rust"][..]);
        assert_eq!(shown(names, named, as_chat), "Posts");
        let expected = "Chat { home: Name(\"\"), has_threads: false }";
        assert_eq!(shown(names, unnamed, as_posts), expected);
        assert_eq!(shown(names, unnamed, all_posts), expected);
    }

    #[test]
    fn a_channel_is_unrolled_unless_it_has_a_single_conversation() {
        let unnamed = |it: &mut Stream| it.topics_policy = Some(topics::Policy::EmptyTopicOnly);
        let names = Some(&["", "iced"][..]);
        let own = |it: &mut Layouts| it.choose(9, Some(View::Unrolled));
        let all = |it: &mut Layouts| it.fallback = Fallback::Unrolled;
        for chose in [own as fn(&mut Layouts), all] {
            assert_eq!(
                shown(names, allows, chose),
                "Unrolled { unnamed: Some(Name(\"\")) }"
            );
            assert_eq!(
                shown(names, announcements, chose),
                "Unrolled { unnamed: None }"
            );
            assert!(shown(names, unnamed, chose).starts_with("Chat"));
        }
    }

    #[test]
    fn the_chat_of_an_older_server_is_the_topic_no_topic() {
        let as_chat = |it: &mut Layouts| it.choose(9, Some(View::Chat));
        let names = Some(&["iced", "(no topic)"][..]);
        assert_eq!(shown(names, |_| {}, as_chat), chat("(no topic)"));
        assert_eq!(shown(Some(&["iced", "rust"]), |_| {}, as_chat), chat(""));
    }

    #[test]
    fn a_policy_without_named_topics_never_shows_any() {
        let unnamed = |it: &mut Stream| it.topics_policy = Some(topics::Policy::EmptyTopicOnly);
        for names in [None, Some(&["", "old"][..])] {
            let expected = "Chat { home: Name(\"\"), has_threads: false }";
            assert_eq!(shape(names, unnamed), expected);
        }
    }

    #[test]
    fn without_a_policy_the_topics_that_are_there_decide() {
        let private = |it: &mut Stream| it.invite_only = true;
        assert_eq!(shape(None, private), "Unknown");
        assert_eq!(shape(Some(&[]), private), chat(""));
        assert_eq!(shape(Some(&[""]), private), chat(""));
        assert_eq!(shape(Some(&["iced"]), private), chat("iced"));
        assert_eq!(shape(Some(&["", "iced"]), private), "Posts");
    }
}
