//! The name of a topic.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

/// The name of a topic. Zulip ignores upper and lower case in it, so "Lunch"
/// and "lunch" are equal, also as keys of a map or a set. The spelling is kept
/// to show it and to send it to the server.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Name(String);

impl Name {
    /// The empty name, which is that of a channel's own chat.
    pub const UNNAMED: &'static Self = &Self(String::new());

    /// Read the topic of a message, or of a change to one, from Zulip's JSON.
    /// The key is `subject`, and Zulip's documentation says that this will
    /// change, so `topic` counts first.
    pub fn from_value(value: &serde_json::Value) -> Option<Self> {
        let text = |key| value.get(key)?.as_str();
        text("topic").or_else(|| text("subject")).map(Self::from)
    }

    /// The name as it is spelled.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is the empty name of a channel's own chat.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether another name also has the same upper and lower case, so that it
    /// looks the same.
    pub fn is_spelled_like(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    /// The characters that are compared.
    fn folded(&self) -> impl Iterator<Item = char> {
        let lower = self.0.chars().flat_map(char::to_lowercase);
        // The Greek letter sigma has a second lower case form for the end of a
        // word.
        lower.map(|letter| if letter == 'ς' { 'σ' } else { letter })
    }
}

impl From<String> for Name {
    fn from(name: String) -> Self {
        Self(name)
    }
}

impl From<&str> for Name {
    fn from(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl From<&Name> for Name {
    fn from(name: &Name) -> Self {
        name.clone()
    }
}

impl fmt::Display for Name {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.folded().eq(other.folded())
    }
}

impl Eq for Name {}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    fn cmp(&self, other: &Self) -> Ordering {
        self.folded().cmp(other.folded())
    }
}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for letter in self.folded() {
            letter.hash(state);
        }
        // Marks the end, as a string does.
        state.write_u8(0xff);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;

    #[test]
    fn names_that_differ_only_in_case_are_one_key() {
        for (one, other) in [
            ("Night Shift", "night shift"),
            ("ÉTÉ", "été"),
            ("ΦΆΡΟΣ", "φάρος"),
        ] {
            let names = [one, other].map(Name::from);
            assert_eq!(names[0], names[1]);
            assert_eq!(names[0].cmp(&names[1]), Ordering::Equal);
            assert_eq!(HashSet::from(names.clone()).len(), 1);
            assert_eq!(BTreeSet::from(names.clone()).len(), 1);
            assert!(!names[0].is_spelled_like(&names[1]));
        }
        assert_ne!(Name::from("night"), Name::from("night shift"));
        assert!(Name::UNNAMED < &Name::from("\0"));
    }

    #[test]
    fn a_name_is_saved_as_plain_text_with_its_spelling() {
        let name: Name = serde_json::from_str(r#""Night Shift""#).unwrap();
        assert_eq!(name.as_str(), "Night Shift");
        assert_eq!(serde_json::to_string(&name).unwrap(), r#""Night Shift""#);
    }
}
