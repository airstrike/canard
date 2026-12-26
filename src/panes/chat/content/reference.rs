//! Mentions in a message: of a user, a group, a channel or a topic, as in
//! `@**Ada**` or `#**boats>A leak**`.

use canard_client::link;
use canard_model::topic::Name;
use ui::content::markdown::Mention;

use crate::org::Org;
use crate::panes::sidebar;

/// The names that mention everyone.
const EVERYONE: [&str; 5] = ["all", "everyone", "channel", "stream", "topic"];

/// The user, group, channel or topic of a mention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reference {
    Person {
        name: String,
        /// Only set if several users have the name.
        id: Option<i64>,
        /// Whether the user gets no notification.
        is_silent: bool,
    },
    Everyone {
        name: String,
        is_silent: bool,
    },
    Group {
        name: String,
        is_silent: bool,
    },
    Channel {
        name: String,
    },
    Topic {
        channel: String,
        name: Name,
        /// The id of a message in the topic, if it is a link to one.
        message: Option<i64>,
    },
}

/// Whether a mention can start after this character. Inside a word the marks
/// are plain text.
pub fn can_follow(before: Option<char>) -> bool {
    before.is_none_or(|it| it.is_whitespace() || "'\"({[/<".contains(it))
}

impl Reference {
    /// The regex pattern for a mention.
    pub const PATTERN: &'static str = r"#\*\*[^*]+\*\*|@_?\*\*[^*]+\*\*|@_?\*[^*]+\*";

    /// Parse the text that the pattern matched.
    pub fn parse(written: &str) -> Option<Self> {
        if let Some(inside) = written.strip_prefix("#**") {
            let inside = inside.strip_suffix("**")?;
            let Some((channel, topic)) = inside.split_once('>') else {
                return Some(Self::Channel {
                    name: inside.to_owned(),
                });
            };
            if channel.is_empty() {
                return None;
            }
            let numbered = topic.rsplit_once('@');
            let numbered = numbered.and_then(|(name, id)| Some((name, id.parse::<i64>().ok()?)));
            let (name, message) = numbered.map_or((topic, None), |(name, id)| (name, Some(id)));
            return Some(Self::Topic {
                channel: channel.to_owned(),
                name: name.into(),
                message,
            });
        }
        let rest = written.strip_prefix('@')?;
        let (rest, is_silent) = match rest.strip_prefix('_') {
            Some(rest) => (rest, true),
            None => (rest, false),
        };
        let Some(inside) = rest.strip_prefix("**") else {
            let name = rest.strip_prefix('*')?.strip_suffix('*')?.to_owned();
            return Some(Self::Group { name, is_silent });
        };
        let named = super::Named::parse(inside.strip_suffix("**")?);
        let name = named.name.to_owned();
        Some(if named.id.is_none() && EVERYONE.contains(&named.name) {
            Self::Everyone { name, is_silent }
        } else {
            Self::Person {
                name,
                id: named.id,
                is_silent,
            }
        })
    }

    /// The mention as plain text, with its `@` or `#`.
    pub fn words(&self) -> String {
        match self {
            Self::Person {
                name, is_silent, ..
            }
            | Self::Everyone { name, is_silent }
            | Self::Group { name, is_silent } => at(name, *is_silent),
            Self::Channel { name } => format!("#{name}"),
            Self::Topic { channel, name, .. } => sidebar::path(channel, '\u{203a}', name),
        }
    }

    /// How to draw the mention. If the user, channel or topic is known, it is a
    /// link with the current name.
    pub fn resolve(&self, org: &Org) -> Mention {
        let server = org.client.base_url();
        let find = |name: &str| org.streams.iter().find(|stream| stream.name == name);
        let found = match self {
            Self::Person {
                name,
                id,
                is_silent,
            } => {
                let person = match id {
                    Some(id) => org.person(*id),
                    None => {
                        let mut known = org.users.iter().chain(&org.others);
                        known.find(|user| user.full_name == *name)
                    }
                };
                person.map(|person| Mention::Known {
                    words: at(&person.full_name, *is_silent),
                    link: Some(link::person(server, person.id)),
                    is_quiet: *is_silent,
                })
            }
            Self::Everyone { is_silent, .. } => Some(Mention::Known {
                words: self.words(),
                link: None,
                is_quiet: *is_silent,
            }),
            Self::Group { name, is_silent } => {
                let is_known = org.groups.iter().any(|group| group.name == *name);
                is_known.then(|| Mention::Known {
                    words: self.words(),
                    link: None,
                    is_quiet: *is_silent,
                })
            }
            Self::Channel { name } => find(name).map(|stream| Mention::Known {
                words: self.words(),
                link: Some(link::channel(server, stream.id, name)),
                is_quiet: false,
            }),
            Self::Topic {
                channel,
                name,
                message,
            } => find(channel).map(|stream| Mention::Known {
                words: self.words(),
                link: Some(match message {
                    Some(id) => link::message(server, stream.id, channel, name.as_str(), *id),
                    None => link::topic(server, stream.id, channel, name.as_str()),
                }),
                is_quiet: false,
            }),
        };
        found.unwrap_or_else(|| Mention::Unknown(self.words()))
    }
}

/// A name with an `@`, unless the mention is silent.
fn at(name: &str, is_silent: bool) -> String {
    if is_silent {
        name.to_owned()
    } else {
        format!("@{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use canard_model::group::Group;

    fn person(name: &str, id: Option<i64>, is_silent: bool) -> Option<Reference> {
        Some(Reference::Person {
            name: name.into(),
            id,
            is_silent,
        })
    }

    #[test]
    fn a_name_is_read_with_the_rules_of_zulip() {
        let topic = |name: &str, message| {
            Some(Reference::Topic {
                channel: "boats".into(),
                name: name.into(),
                message,
            })
        };
        let channel = Some(Reference::Channel {
            name: "boats".into(),
        });
        for (written, expected) in [
            ("@**Ada**", person("Ada", None, false)),
            ("@_**Ada|7**", person("Ada", Some(7), true)),
            ("@**a|b**", person("a|b", None, false)),
            ("#**boats**", channel),
            ("#**boats>A leak**", topic("A leak", None)),
            ("#**boats>**", topic("", None)),
            ("#**boats>a > b@42**", topic("a > b", Some(42))),
            ("#**boats>me@home**", topic("me@home", None)),
            ("#**>a**", None),
        ] {
            assert_eq!(Reference::parse(written), expected, "{written}");
        }
    }

    #[test]
    fn a_link_to_a_known_place_shows_its_current_name() {
        let org = fixture::org();
        for (written, words, link) in [
            ("@**Imke Brandt**", "@Imke Brandt", "#user/2"),
            ("@_**Someone|2**", "Imke Brandt", "#user/2"),
            ("#**general**", "#general", "#narrow/channel/3-general"),
            (
                "#**boat repair>Oars**",
                "#boat repair \u{203a} Oars",
                "#narrow/channel/2-boat-repair/topic/Oars",
            ),
        ] {
            let Mention::Known {
                words: found,
                link: Some(address),
                ..
            } = Reference::parse(written).unwrap().resolve(&org)
            else {
                panic!("{written} is not known");
            };
            assert_eq!(found, words);
            assert!(address.ends_with(link), "{address}");
        }
    }

    #[test]
    fn a_link_to_an_unknown_place_is_plain_text() {
        let mut org = fixture::org();
        org.groups.push(Group {
            id: 3,
            name: "crew".into(),
            people: vec![1],
            is_system: false,
            is_deactivated: false,
        });
        for (written, words) in [
            ("#**secret>plans**", "#secret \u{203a} plans"),
            ("@**Nobody**", "@Nobody"),
            ("@*nobodies*", "@nobodies"),
        ] {
            let mention = Reference::parse(written).unwrap().resolve(&org);
            assert_eq!(mention, Mention::Unknown(words.into()));
        }
        for written in ["@*crew*", "@**all**", "@**topic**"] {
            let mention = Reference::parse(written).unwrap().resolve(&org);
            assert!(matches!(mention, Mention::Known { link: None, .. }));
        }
    }
}
