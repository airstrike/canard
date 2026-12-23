//! Whether a channel opens to its chat, to the messages of all its topics or to
//! posts, and whether those are a list or a gallery. Zulip has no setting for that, so it goes by what a
//! person chose, and else by what is posted there.

use serde::{Deserialize, Serialize};

/// How posts are arranged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    List,
    Gallery,
}

/// What a channel can be shown as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// One chat, with the topics as its threads.
    Chat,
    /// The messages of all topics in one conversation, in order of time.
    Unrolled,
    /// A post for each topic.
    Posts(Layout),
}

/// What the channels of an organization are shown as, where they can be and
/// nothing else was chosen for one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Common {
    /// Chats, or posts where a channel needs topics.
    #[default]
    Chats,
    Unrolled,
    Posts,
}

/// What a channel has in place of posts.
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
    /// What goes for those that nothing was chosen for.
    pub common: Common,
}

/// How one channel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    stream_id: i64,
    /// How its posts are arranged, also while it has none.
    layout: Layout,
    /// Whether the person chose to have posts in this layout. Otherwise it
    /// fitted them when the channel was opened.
    is_chosen: bool,
    /// What the person chose to have instead of posts.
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

    /// How the posts of a channel are arranged.
    pub fn of(&self, stream_id: i64) -> Layout {
        self.find(stream_id)
            .map_or_else(Layout::default, |channel| channel.layout)
    }

    /// Whether the posts still have to tell.
    pub fn is_open(&self, stream_id: i64) -> bool {
        self.find(stream_id).is_none()
    }

    /// What the person chose for a channel itself. `None` is what goes for the
    /// organization.
    pub fn chosen(&self, stream_id: i64) -> Option<View> {
        let channel = self.find(stream_id)?;
        match channel.conversation {
            Some(Conversation::Chat) => Some(View::Chat),
            Some(Conversation::Unrolled) => Some(View::Unrolled),
            None => channel.is_chosen.then_some(View::Posts(channel.layout)),
        }
    }

    /// What the person wants a channel to be, by their choice for it or else
    /// for the organization. `None` if neither says.
    pub fn wanted(&self, stream_id: i64) -> Option<View> {
        self.chosen(stream_id).or(match self.common {
            Common::Chats => None,
            Common::Unrolled => Some(View::Unrolled),
            Common::Posts => Some(View::Posts(self.of(stream_id))),
        })
    }

    /// Keep to what a person wants for a channel. `None` goes back to what
    /// goes for the organization, with the layout that fits.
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

    /// Note what fits the posts. Returns whether that changes the layout,
    /// which it doesn't where a person chose one.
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
        for (common, wanted) in [
            (Common::Chats, None),
            (Common::Unrolled, Some(View::Unrolled)),
            (Common::Posts, Some(View::Posts(Layout::List))),
        ] {
            layouts.common = common;
            assert_eq!([1, 2, 3].map(|id| layouts.wanted(id)), own.map(Some));
            assert_eq!(layouts.wanted(4), wanted);
        }
        layouts.choose(1, None);
        assert_eq!(layouts.chosen(1), None);
        assert_eq!(layouts.wanted(1), Some(View::Posts(Layout::List)));
    }

    #[test]
    fn what_fits_is_no_choice_and_changes_none() {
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
    fn a_file_from_before_channels_could_be_either_still_loads() {
        let old = r#"{"channels": [
            {"stream_id": 1, "layout": "gallery", "is_chosen": true},
            {"stream_id": 2, "layout": "gallery", "is_chosen": false}
        ]}"#;
        let layouts: Layouts = serde_json::from_str(old).unwrap();
        assert_eq!(layouts.chosen(1), Some(POSTS));
        assert_eq!(layouts.chosen(2), None);
        assert_eq!(layouts.common, Common::Chats);
    }
}
