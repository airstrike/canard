//! Emoji: Unicode's, and those that somebody drew.

use serde::{Deserialize, Serialize};

/// Where an emoji comes from, which decides what its code means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Kind {
    /// The code is its characters, in hexadecimal and with dashes between.
    #[default]
    Unicode,
    /// The organization drew it. The code is the id of a [`Custom`].
    Custom,
    /// It came with Zulip. The code is its name.
    Extra,
}

impl Kind {
    /// How the Zulip API calls it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unicode => "unicode_emoji",
            Self::Custom => "realm_emoji",
            Self::Extra => "zulip_extra_emoji",
        }
    }
}

impl From<String> for Kind {
    fn from(name: String) -> Self {
        [Self::Custom, Self::Extra]
            .into_iter()
            .find(|kind| kind.as_str() == name)
            .unwrap_or_default()
    }
}

impl From<Kind> for String {
    fn from(kind: Kind) -> Self {
        kind.as_str().to_owned()
    }
}

/// An emoji to react with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Emoji {
    pub name: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub kind: Kind,
}

impl Emoji {
    /// Whether both are the same emoji, which can go by several names.
    pub fn is_same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && if self.code.is_empty() || other.code.is_empty() {
                self.name == other.name
            } else {
                self.code == other.code
            }
    }

    /// The characters of one of Unicode's.
    pub fn characters(&self) -> Option<String> {
        match self.kind {
            Kind::Unicode => characters(&self.code),
            Kind::Custom | Kind::Extra => None,
        }
    }
}

/// The characters that a code of Unicode's emoji stands for, such as
/// `1f635-200d-1f4ab`.
pub fn characters(code: &str) -> Option<String> {
    let characters = code.split('-').map(|number| {
        let number = u32::from_str_radix(number, 16).ok()?;
        char::from_u32(number)
    });
    characters.collect()
}

/// An emoji that somebody drew for the organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Custom {
    pub id: String,
    pub name: String,
    /// The address of its picture, which can be relative to the server.
    pub source_url: String,
    /// The address of a picture that stands still, if that one moves.
    #[serde(default)]
    pub still_url: Option<String>,
    /// Whether it can no longer be chosen. Older reactions keep it.
    #[serde(default)]
    pub deactivated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_read_as_characters() {
        assert_eq!(characters("1f44d").as_deref(), Some("\u{1f44d}"));
        let dizzy = characters("1f635-200d-1f4ab");
        assert_eq!(dizzy.as_deref(), Some("\u{1f635}\u{200d}\u{1f4ab}"));
        for damaged in ["", "gggg", "1f44d-", "110000"] {
            assert_eq!(characters(damaged), None, "{damaged}");
        }
    }

    #[test]
    fn emoji_from_code_single_codepoint() {
        assert_eq!(characters("1f44d"), Some("\u{1f44d}".to_string()));
    }

    #[test]
    fn emoji_from_code_multi_codepoint() {
        assert_eq!(
            characters("1f635-200d-1f4ab"),
            Some("\u{1f635}\u{200d}\u{1f4ab}".to_string())
        );
    }

    #[test]
    fn emoji_from_code_empty() {
        assert_eq!(characters(""), None);
    }

    #[test]
    fn emoji_from_code_invalid_hex() {
        assert_eq!(characters("gggg"), None);
    }

    #[test]
    fn a_drawn_emoji_has_no_characters() {
        // As a character, 31 would be a "1".
        let duck = Emoji {
            name: "duck".into(),
            code: "31".into(),
            kind: Kind::Custom,
        };
        assert_eq!(duck.characters(), None);
    }

    #[test]
    fn an_emoji_is_the_same_by_any_of_its_names() {
        let emoji = |name: &str, code: &str, kind| Emoji {
            name: name.into(),
            code: code.into(),
            kind,
        };
        let up = emoji("+1", "1f44d", Kind::Unicode);
        assert!(up.is_same(&emoji("thumbs_up", "1f44d", Kind::Unicode)));
        assert!(up.is_same(&emoji("+1", "", Kind::Unicode)));
        assert!(!up.is_same(&emoji("+1", "1f44d", Kind::Custom)));
    }

    #[test]
    fn every_kind_is_read_as_it_is_written() {
        for kind in [Kind::Unicode, Kind::Custom, Kind::Extra] {
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(serde_json::from_str::<Kind>(&json).unwrap(), kind);
        }
    }
}
