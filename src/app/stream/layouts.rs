//! How each channel is shown: as a chat, as the messages of all its topics, or
//! as posts in a list or a gallery. Zulip has no setting for that, so the
//! user's choice is saved here. Without a choice, the layout of posts depends
//! on whether they have pictures.

use serde::{Deserialize, Serialize};

/// How posts are arranged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    List,
    Gallery,
}

/// The ways to show a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// A chat, with the other topics as its threads.
    Chat,
    /// The messages of all topics in one list, in order of time.
    Unrolled,
    /// A list or gallery with a post for each topic.
    Posts(Layout),
}

/// The default view for the channels of an organization, for those that have no
/// choice of their own and support it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fallback {
    /// Chats, or posts for channels where messages need a topic.
    #[default]
    Chats,
    Unrolled,
    Posts,
}

/// The choice of a view that is not posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Conversation {
    Chat,
    Unrolled,
}

/// How the channels of an organization are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layouts {
    channels: Vec<Channel>,
    /// The default for channels without a choice of their own.
    #[serde(rename = "common")]
    pub fallback: Fallback,
}

/// How one channel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    stream_id: i64,
    /// The layout of its posts. It is kept while the channel is not shown as
    /// posts.
    layout: Layout,
    /// Whether the user chose posts in this layout. If not, the layout was
    /// picked by the pictures in the posts.
    is_chosen: bool,
    /// The view that the user chose instead of posts.
    #[serde(default)]
    conversation: Option<Conversation>,
}

impl From<Vec<Channel>> for Layouts {
    fn from(channels: Vec<Channel>) -> Self {
        Self {
            channels,
            ..Self::default()
        }
    }
}

impl Layouts {
    fn find(&self, stream_id: i64) -> Option<&Channel> {
        self.channels.iter().find(|it| it.stream_id == stream_id)
    }

    /// The layout of the posts of a channel.
    pub fn of(&self, stream_id: i64) -> Layout {
        self.find(stream_id)
            .map_or_else(Layout::default, |channel| channel.layout)
    }

    /// Whether no layout was picked for the channel yet, so that its posts can
    /// decide.
    pub fn is_undecided(&self, stream_id: i64) -> bool {
        self.find(stream_id).is_none()
    }

    /// The view that the user chose for this channel. `None` if it uses the
    /// default of the organization.
    pub fn chosen(&self, stream_id: i64) -> Option<View> {
        let channel = self.find(stream_id)?;
        match channel.conversation {
            Some(Conversation::Chat) => Some(View::Chat),
            Some(Conversation::Unrolled) => Some(View::Unrolled),
            None => channel.is_chosen.then_some(View::Posts(channel.layout)),
        }
    }

    /// The view that the user chose for this channel, or else for the
    /// organization. `None` if there is no choice, or if the default is
    /// [`Fallback::Chats`].
    pub fn wanted(&self, stream_id: i64) -> Option<View> {
        self.chosen(stream_id).or(match self.fallback {
            Fallback::Chats => None,
            Fallback::Unrolled => Some(View::Unrolled),
            Fallback::Posts => Some(View::Posts(self.of(stream_id))),
        })
    }

    /// Save the user's choice for a channel. `None` goes back to the default of
    /// the organization, and lets the posts decide the layout again.
    pub fn choose(&mut self, stream_id: i64, view: Option<View>) {
        let layout = self.of(stream_id);
        self.channels.retain(|it| it.stream_id != stream_id);
        self.channels.extend(view.map(|view| {
            let (layout, conversation) = match view {
                View::Chat => (layout, Some(Conversation::Chat)),
                View::Unrolled => (layout, Some(Conversation::Unrolled)),
                View::Posts(layout) => (layout, None),
            };
            Channel {
                stream_id,
                layout,
                is_chosen: conversation.is_none(),
                conversation,
            }
        }));
    }

    /// Save the layout that suits the posts. Returns whether the layout
    /// changed. A layout that the user chose is not changed.
    pub fn fit(&mut self, stream_id: i64, layout: Layout) -> bool {
        let known = self
            .channels
            .iter_mut()
            .find(|it| it.stream_id == stream_id);
        match known {
            Some(channel) if channel.is_chosen || channel.layout == layout => false,
            Some(channel) => {
                channel.layout = layout;
                true
            }
            None => {
                self.channels.push(Channel {
                    stream_id,
                    layout,
                    is_chosen: false,
                    conversation: None,
                });
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSTS: View = View::Posts(Layout::Gallery);

    #[test]
    fn the_choice_for_a_channel_wins_over_the_one_for_all() {
        let mut layouts = Layouts::default();
        assert_eq!(layouts.wanted(1), None);
        let own = [View::Chat, View::Unrolled, POSTS];
        for (id, view) in (1..).zip(own) {
            layouts.choose(id, Some(view));
        }
        for (fallback, wanted) in [
            (Fallback::Chats, None),
            (Fallback::Unrolled, Some(View::Unrolled)),
            (Fallback::Posts, Some(View::Posts(Layout::List))),
        ] {
            layouts.fallback = fallback;
            assert_eq!([1, 2, 3].map(|id| layouts.wanted(id)), own.map(Some));
            assert_eq!(layouts.wanted(4), wanted);
        }
        layouts.choose(1, None);
        assert_eq!(layouts.chosen(1), None);
        assert_eq!(layouts.wanted(1), Some(View::Posts(Layout::List)));
    }

    #[test]
    fn a_file_of_an_older_version_keeps_the_choice_for_all_channels() {
        let old = r#"{"channels": [{"stream_id": 1, "layout": "gallery", "is_chosen": true}],
            "common": "posts"}"#;
        let layouts: Layouts = serde_json::from_str(old).unwrap();
        assert_eq!(layouts.fallback, Fallback::Posts);
        assert_eq!(layouts.chosen(1), Some(POSTS));
        let written = serde_json::to_value(&layouts).unwrap();
        assert_eq!(written["common"], "posts");
    }

    #[test]
    fn the_automatic_layout_does_not_change_a_choice() {
        let mut layouts = Layouts::default();
        assert!(layouts.fit(1, Layout::Gallery));
        assert_eq!(layouts.chosen(1), None);
        layouts.choose(1, Some(View::Chat));
        assert_eq!(layouts.of(1), Layout::Gallery, "for when it has posts");
        assert!(layouts.fit(1, Layout::List));
        assert_eq!(layouts.chosen(1), Some(View::Chat));
        layouts.choose(1, Some(POSTS));
        assert!(!layouts.fit(1, Layout::List));
        assert_eq!(layouts.chosen(1), Some(POSTS));
    }

    #[test]
    fn a_file_from_before_the_choice_of_layouts_still_loads() {
        let old = r#"{"channels": [
            {"stream_id": 1, "layout": "gallery", "is_chosen": true},
            {"stream_id": 2, "layout": "gallery", "is_chosen": false}
        ]}"#;
        let layouts: Layouts = serde_json::from_str(old).unwrap();
        assert_eq!(layouts.chosen(1), Some(POSTS));
        assert_eq!(layouts.chosen(2), None);
        assert_eq!(layouts.fallback, Fallback::Chats);
    }
}
