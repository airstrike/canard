//! The invented communities, each as a complete organization.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use super::talk::Talk;
use super::{allotment, tidepool};
use crate::organization::channel::Topics;
use crate::organization::{Organization, now};
use crate::picture;

/// An organization the server can pretend to host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Community {
    /// A workshop that builds tide gauges: busy, with everything in it.
    Tidepool,
    /// A few neighbours who share a garden: small and quiet.
    Allotment,
}

impl Community {
    /// Create the organization, with a message history that ends about now.
    pub(crate) fn organization(self, url: &str) -> Organization {
        let (name, description, people, channels, folders, talks, muted_topics) = match self {
            Self::Tidepool => (
                "Tidepool Workshop",
                "We build open tide gauges and the charts that go with them.",
                tidepool::people(),
                tidepool::channels(),
                tidepool::folders(),
                tidepool::talks(),
                vec![(12, "lost and found")],
            ),
            Self::Allotment => (
                "Allotment Twelve",
                "Plot holders, helpers and the shed key.",
                allotment::people(),
                allotment::channels(),
                Vec::new(),
                allotment::talks(),
                Vec::new(),
            ),
        };
        let mut organization = Organization {
            name,
            description,
            url: url.to_string(),
            topics: Topics::Inherit,
            people,
            channels,
            folders,
            messages: BTreeMap::new(),
            files: files(),
            links: Vec::new(),
            retired_emoji: Vec::new(),
            linkifiers: match self {
                Self::Tidepool => tidepool::linkifiers(),
                Self::Allotment => Vec::new(),
            },
            direct: Default::default(),
            switched: Default::default(),
            topic_policies: muted_topics
                .into_iter()
                .map(|(id, topic)| (id, topic.to_string(), 1))
                .collect(),
            queues: Vec::new(),
            opened: now(),
        };
        organization.messages = Talk::arrange(talks, &organization);
        organization
    }
}

/// The files that seeded messages link to. They are only drawn once, because
/// each test starts a server, and drawing takes longer than the rest of most
/// tests.
fn files() -> HashMap<String, Vec<u8>> {
    static FILES: LazyLock<HashMap<String, Vec<u8>>> = LazyLock::new(draw_files);
    FILES.clone()
}

fn draw_files() -> HashMap<String, Vec<u8>> {
    let mut files = HashMap::new();
    for (name, seed, width, height) in [
        ("harbour.png", 5, 1200, 750),
        ("buoy-at-dawn.png", 1, 1600, 900),
        ("chart-draft.png", 3, 900, 1200),
        ("panorama.png", 0, 2000, 500),
        ("swatches.png", 6, 320, 240),
        ("beds.png", 2, 1200, 800),
        ("ladder.png", 7, 300, 2400),
        ("dot.png", 4, 12, 12),
        ("clock.png", 7, 1200, 630),
        // A PNG despite its name. Image decoders detect the format from the
        // content.
        ("sweep.gif", 3, 640, 480),
        ("launch.png", 1, 1280, 720),
    ] {
        files.insert(
            format!("2/seed/{name}"),
            picture::landscape(seed, width, height),
        );
    }
    let whole = picture::landscape(2, 640, 480);
    files.insert("2/seed/assembly.mp4".into(), b"not really a video".to_vec());
    files.insert("2/seed/torn.png".into(), whole[..whole.len() / 3].to_vec());
    files.insert(
        "2/seed/gauge-readings.csv".into(),
        b"time,height_m\n00:00,1.82\n00:10,1.79\n00:20,1.75\n".to_vec(),
    );
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organization::Place;

    #[test]
    fn the_workshop_has_something_of_everything() {
        let workshop = Community::Tidepool.organization("http://fake");
        assert!(workshop.people.len() >= 25);
        assert!(workshop.channels.len() >= 15);
        let count = |id: i64| {
            workshop
                .messages
                .values()
                .filter(|message| {
                    message
                        .place
                        .channel()
                        .is_some_and(|(found, _)| found == id)
                })
                .count()
        };
        let counts: Vec<_> = workshop
            .channels
            .iter()
            .map(|channel| count(channel.id))
            .collect();
        assert!(counts.contains(&0));
        assert!(counts.iter().any(|count| *count > 300));
        let any = |test: fn(&crate::organization::message::Message) -> bool| {
            assert!(workshop.messages.values().any(test));
        };
        any(|message| matches!(&message.place, Place::Direct(people) if people.len() > 2));
        any(|message| message.edited.is_some());
        any(|message| message.unread.contains(&8) && message.mentions(8, "Wren Halloway"));
        any(|message| {
            message
                .reactions
                .iter()
                .any(|reaction| reaction.person == 8)
        });
        any(|message| message.starred.contains(&8));
    }

    #[test]
    fn history_is_in_order_and_in_the_past() {
        for community in [Community::Tidepool, Community::Allotment] {
            let organization = community.organization("http://fake");
            let times: Vec<_> = organization
                .messages
                .values()
                .map(|message| message.timestamp)
                .collect();
            assert!(times.is_sorted());
            assert!(times.last().is_some_and(|last| *last <= now()));
        }
    }

    #[test]
    fn uploads_named_in_messages_exist() {
        let workshop = Community::Tidepool.organization("http://fake");
        for message in workshop.messages.values() {
            for link in message.content.split("(/user_uploads/").skip(1) {
                let path = link.split(')').next().unwrap();
                let is_there = workshop.files.contains_key(path);
                assert_ne!(is_there, path.ends_with("gone.png"), "{path}");
            }
        }
    }
}
