//! The groups of channels in the sidebar.

use std::collections::BTreeSet;

use canard_model::folder::Folder;
use canard_model::stream::Stream;
use serde::{Deserialize, Serialize};

/// Identifies a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// The channels that the user pinned.
    Pinned,
    /// A folder of the organization.
    Folder(i64),
    /// The channels that are not in a folder.
    Other,
    /// The archived channels.
    Archived,
}

/// The groups that are collapsed. The archived channels are at first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Collapsed(BTreeSet<Key>);

impl Default for Collapsed {
    fn default() -> Self {
        Self(BTreeSet::from([Key::Archived]))
    }
}

impl Collapsed {
    /// Whether a group is collapsed.
    pub fn contains(&self, key: Key) -> bool {
        self.0.contains(&key)
    }

    /// Collapse these groups.
    pub fn extend(&mut self, keys: impl IntoIterator<Item = Key>) {
        self.0.extend(keys);
    }

    /// Expand a collapsed group, or collapse an expanded one.
    pub fn toggle(&mut self, key: Key) {
        if !self.0.remove(&key) {
            self.0.insert(key);
        }
    }
}

/// A group of channels with its heading.
#[derive(Debug)]
pub struct Group<'a> {
    pub key: Key,
    /// `None` if the channels need no heading, because no other group comes
    /// before them.
    pub title: Option<&'a str>,
    pub streams: Vec<&'a Stream>,
}

/// Divide the `streams` that are shown into groups: pinned channels, folders in
/// the order of the organization, other channels and archived ones. Empty
/// groups are left out.
pub fn groups<'a>(
    streams: &'a [Stream],
    folders: &'a [Folder],
    is_shown: impl Fn(&Stream) -> bool,
) -> Vec<Group<'a>> {
    let mut folders: Vec<&Folder> = folders
        .iter()
        .filter(|folder| !folder.is_archived)
        .collect();
    folders.sort_by_key(|folder| (folder.order, folder.id));

    let key = |stream: &Stream| {
        if stream.is_archived {
            Key::Archived
        } else if stream.is_pinned {
            Key::Pinned
        } else {
            match stream.folder_id {
                Some(id) if folders.iter().any(|folder| folder.id == id) => Key::Folder(id),
                _ => Key::Other,
            }
        }
    };
    let headings = std::iter::once((Key::Pinned, "Pinned"))
        .chain(
            folders
                .iter()
                .map(|folder| (Key::Folder(folder.id), folder.name.as_str())),
        )
        .chain([(Key::Other, "Channels"), (Key::Archived, "Archived")]);
    let mut groups: Vec<Group<'a>> = headings
        .map(|(group, title)| Group {
            key: group,
            title: Some(title),
            streams: streams
                .iter()
                .filter(|stream| key(stream) == group && is_shown(stream))
                .collect(),
        })
        .filter(|group| !group.streams.is_empty())
        .collect();
    if let Some(first) = groups.first_mut()
        && first.key == Key::Other
    {
        first.title = None;
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(id: i64, change: impl FnOnce(&mut Stream)) -> Stream {
        let mut stream = crate::fixture::channel(id, "channel", "");
        change(&mut stream);
        stream
    }

    fn folder(id: i64, name: &str, order: i64) -> Folder {
        Folder {
            id,
            name: name.into(),
            order,
            is_archived: false,
        }
    }

    fn keys(groups: &[Group<'_>]) -> Vec<Key> {
        groups.iter().map(|group| group.key).collect()
    }

    #[test]
    fn groups_follow_the_order_of_the_folders() {
        let folders = [
            folder(1, "Second", 5),
            folder(2, "First", 0),
            folder(3, "Empty", 1),
        ];
        let streams = [
            stream(1, |stream| stream.is_archived = true),
            stream(2, |stream| stream.folder_id = Some(1)),
            stream(3, |stream| stream.folder_id = Some(2)),
            stream(4, |_| {}),
            stream(5, |stream| {
                stream.folder_id = Some(1);
                stream.is_pinned = true;
            }),
        ];
        let groups = groups(&streams, &folders, |_| true);
        assert_eq!(
            keys(&groups),
            [
                Key::Pinned,
                Key::Folder(2),
                Key::Folder(1),
                Key::Other,
                Key::Archived
            ]
        );
        assert_eq!(groups[1].title, Some("First"));
        assert_eq!(groups[3].title, Some("Channels"));
    }

    #[test]
    fn a_channel_in_an_unknown_or_archived_folder_is_still_listed() {
        let mut gone = folder(1, "Gone", 0);
        gone.is_archived = true;
        let streams = [
            stream(1, |stream| stream.folder_id = Some(1)),
            stream(2, |stream| stream.folder_id = Some(99)),
        ];
        let folders = [gone];
        let groups = groups(&streams, &folders, |_| true);
        assert_eq!(keys(&groups), [Key::Other]);
        assert_eq!(groups[0].streams.len(), 2);
    }

    #[test]
    fn channels_without_any_folder_need_no_heading() {
        let streams = [stream(1, |_| {}), stream(2, |_| {})];
        assert_eq!(groups(&streams, &[], |_| true)[0].title, None);
    }

    #[test]
    fn the_collapsed_groups_survive_a_restart() {
        let mut collapsed = Collapsed::default();
        collapsed.toggle(Key::Folder(3));
        collapsed.toggle(Key::Archived);
        let written = serde_json::to_string(&collapsed).unwrap();
        let read: Collapsed = serde_json::from_str(&written).unwrap();
        assert!(read.contains(Key::Folder(3)));
        assert!(!read.contains(Key::Archived));
    }
}
