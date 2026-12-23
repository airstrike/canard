//! Addresses of places on a server, as its own web app has them, and what they
//! lead to.

use std::fmt::Write;

use canard_model::people::People;

use crate::address;

/// Where a channel is.
pub fn channel(server: &str, id: i64, name: &str) -> String {
    let name = name.replace(' ', "-");
    let server = server.trim_end_matches('/');
    format!("{server}/#narrow/channel/{id}-{}", encode(&name))
}

/// Where a topic is.
pub fn topic(server: &str, id: i64, channel: &str, topic: &str) -> String {
    let channel = self::channel(server, id, channel);
    format!("{channel}/topic/{}", encode(topic))
}

/// Where a message of a topic is.
pub fn message(server: &str, id: i64, channel: &str, topic: &str, message: i64) -> String {
    let topic = self::topic(server, id, channel, topic);
    format!("{topic}/near/{message}")
}

/// Where a message of a direct conversation is.
pub fn direct(server: &str, people: &People, message: i64) -> String {
    let server = server.trim_end_matches('/');
    let ids: Vec<String> = people.ids().iter().map(i64::to_string).collect();
    let kind = if people.is_group() { "group" } else { "dm" };
    format!(
        "{server}/#narrow/dm/{}-{kind}/near/{message}",
        ids.join(",")
    )
}

/// Who a person is.
pub fn person(server: &str, id: i64) -> String {
    let server = server.trim_end_matches('/');
    format!("{server}/#user/{id}")
}

/// What an address on a server leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Goal {
    Channel(i64),
    Topic {
        stream_id: i64,
        name: String,
        /// One of its messages.
        message: Option<i64>,
    },
    /// A direct conversation with these people.
    Direct {
        people: Vec<i64>,
        /// One of its messages.
        message: Option<i64>,
    },
    Person(i64),
}

impl Goal {
    /// The message that it leads to, if it is one.
    pub fn message(&self) -> Option<i64> {
        match self {
            Self::Topic { message, .. } | Self::Direct { message, .. } => *message,
            Self::Channel(_) | Self::Person(_) => None,
        }
    }

    /// Read a `link` that was written on `server`. `None` if it leads
    /// elsewhere, or to a page that only the web app has.
    pub fn parse(server: &str, link: &str) -> Option<Self> {
        let home = address::resolve(server, "/")?;
        let url = address::resolve(server, link)?;
        if url.origin() != home.origin() || url.path() != "/" {
            return None;
        }
        let mut parts = url.fragment()?.split('/');
        match parts.next()? {
            "user" => return Some(Self::Person(parts.next()?.parse().ok()?)),
            "narrow" => {}
            _ => return None,
        }
        let mut channel = None;
        let mut topic = None;
        let mut people = None;
        let mut message = None;
        while let (Some(kind), Some(value)) = (parts.next(), parts.next()) {
            // What comes after an id is only for people to read.
            let id = value.split('-').next().unwrap_or(value);
            match kind {
                "channel" | "stream" => channel = Some(id.parse().ok()?),
                "topic" | "subject" => topic = Some(decode(value)?),
                "dm" | "pm-with" => {
                    let ids = id.split(',').map(|id| id.parse().ok());
                    people = Some(ids.collect::<Option<_>>()?);
                }
                "near" => message = Some(value.parse().ok()?),
                // A message that says which topic it is by now.
                "with" => {}
                _ => return None,
            }
        }
        match (channel, topic, people) {
            (Some(stream_id), Some(name), None) => Some(Self::Topic {
                stream_id,
                name,
                message,
            }),
            (Some(id), None, None) => Some(Self::Channel(id)),
            (None, None, Some(people)) => Some(Self::Direct { people, message }),
            _ => None,
        }
    }
}

/// Undo [`encode`], also where a program put percent signs again.
fn decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        decoded.push(if matches!(byte, b'.' | b'%') {
            let mut digit = || char::from(bytes.next()?).to_digit(16);
            let value = digit()? * 16 + digit()?;
            u8::try_from(value).ok()?
        } else {
            byte
        });
    }
    String::from_utf8(decoded).ok()
}

/// Percent encoding with dots for percent signs, since browsers decode those
/// after the `#`.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_!~*'".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            write!(encoded, ".{byte:02X}").expect("a string takes all that is written to it");
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_leads_where_it_was_made_for() {
        let server = "https://chat.example";
        let to = |name: &str, message| Goal::Topic {
            stream_id: 7,
            name: name.into(),
            message,
        };
        let people = People::new([7, 2]);
        let talk = Goal::Direct {
            people: people.ids().to_vec(),
            message: Some(42),
        };
        for (link, goal) in [
            (channel(server, 7, "boat repair"), Goal::Channel(7)),
            (topic(server, 7, "a/b", "v1.0 (é)?"), to("v1.0 (é)?", None)),
            (
                message(server, 7, "a", "50% off", 42),
                to("50% off", Some(42)),
            ),
            (topic(server, 7, "a", ""), to("", None)),
            (person(server, 9), Goal::Person(9)),
            (direct(server, &people, 42), talk),
            (
                "#narrow/stream/7-old/subject/a.20b/with/3".into(),
                to("a b", None),
            ),
        ] {
            assert_eq!(Goal::parse(server, &link), Some(goal), "{link}");
        }
        for link in [
            "https://other.example/#narrow/channel/7-a",
            "/user_uploads/2/a.png",
            "#narrow/is/starred",
            "#narrow/channel/7-a/sender/3",
            "#settings/profile",
            "#narrow/channel/boats",
            "",
        ] {
            assert_eq!(Goal::parse(server, link), None, "{link}");
        }
    }

    #[test]
    fn places_have_the_addresses_of_the_web_app() {
        let server = "https://chat.example";
        assert_eq!(
            message(server, 7, "boat repair", "v1.0 (draft)?", 42),
            "https://chat.example/#narrow/channel/7-boat-repair/topic/v1.2E0.20.28draft.29.3F/near/42"
        );
        assert_eq!(
            direct(server, &People::new([7, 2, 9]), 42),
            "https://chat.example/#narrow/dm/2,7,9-group/near/42"
        );
        assert_eq!(
            topic(server, 7, "café", ""),
            "https://chat.example/#narrow/channel/7-caf.C3.A9/topic/"
        );
    }
}
