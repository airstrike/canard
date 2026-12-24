//! Unicode emoji, and custom emoji of an organization.

use serde::{Deserialize, Serialize};

/// The type of an emoji, which decides what its code means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Kind {
    /// A Unicode emoji. The code is its code points in hexadecimal, joined with
    /// dashes.
    #[default]
    Unicode,
    /// A custom emoji of the organization. The code is the id of a [`Custom`].
    Custom,
    /// An emoji that comes with Zulip, such as the Zulip logo. The code is its
    /// name.
    Extra,
}

impl Kind {
    /// The name of the type in the Zulip API.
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

/// An emoji, as it is used in reactions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Emoji {
    pub name: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub kind: Kind,
}

impl Emoji {
    /// Whether both are the same emoji. Compares codes, because an emoji can
    /// have several names, or names if a code is missing.
    pub fn is_same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && if self.code.is_empty() || other.code.is_empty() {
                self.name == other.name
            } else {
                self.code == other.code
            }
    }

    /// The characters of a Unicode emoji. `None` for other types.
    pub fn characters(&self) -> Option<String> {
        match self.kind {
            Kind::Unicode => characters(&self.code),
            Kind::Custom | Kind::Extra => None,
        }
    }
}

/// Convert the code of a Unicode emoji, such as `1f635-200d-1f4ab`, to its
/// characters.
pub fn characters(code: &str) -> Option<String> {
    let characters = code.split('-').map(|number| {
        let number = u32::from_str_radix(number, 16).ok()?;
        char::from_u32(number)
    });
    characters.collect()
}

/// A custom emoji of the organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Custom {
    pub id: String,
    pub name: String,
    /// The address of its image, which can be relative to the server.
    pub source_url: String,
    /// The address of a still image, if the emoji is animated.
    #[serde(default)]
    pub still_url: Option<String>,
    /// Whether the emoji was deactivated, so that it can't be used any more.
    /// Existing reactions still show it.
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
    fn a_custom_emoji_has_no_characters() {
        // The code "31" is an id here. As a Unicode code point it would be "1".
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
