//! The emoji that the signed-in user reacts with the most.

use std::array;
use std::collections::BTreeMap;

use canard_model::emoji::{Emoji, Kind};
use serde::{Deserialize, Serialize};

/// How many quick reactions a message has.
const COUNT: usize = 3;

/// The quick reactions before any emoji was used.
const FIRST: [(&str, &str); COUNT] = [("+1", "1f44d"), ("heart", "2764"), ("joy", "1f602")];

/// The codes of emoji that older versions saved by name only.
const OLD: &[(&str, &str)] = &[
    ("+1", "1f44d"),
    ("heart", "2764"),
    ("joy", "1f602"),
    ("tada", "1f389"),
    ("thinking", "1f914"),
    ("rocket", "1f680"),
    ("eyes", "1f440"),
    ("fire", "1f525"),
    ("100", "1f4af"),
    ("check", "2705"),
    ("cross_mark", "274c"),
    ("clap", "1f44f"),
    ("pray", "1f64f"),
    ("open_mouth", "1f62e"),
    ("cry", "1f622"),
    ("wave", "1f44b"),
    ("smile", "1f604"),
    ("thumbs_down", "1f44e"),
    ("raised_hands", "1f64c"),
    ("ok", "1f44c"),
    ("point_up", "261d"),
    ("confused", "1f615"),
    ("slightly_smiling_face", "1f642"),
    ("frown", "2639"),
    ("blush", "1f60a"),
    ("sunglasses", "1f60e"),
    ("star", "2b50"),
    ("zap", "26a1"),
    ("octopus", "1f419"),
    ("working_on_it", "1f6e0"),
    ("nail_care", "1f485"),
    ("bulb", "1f4a1"),
    ("speech_balloon", "1f4ac"),
    ("scream", "1f631"),
    ("heart_eyes", "1f60d"),
    ("upside_down", "1f643"),
    ("shush", "1f92d"),
    ("hugs", "1f917"),
    ("muscle", "1f4aa"),
    ("sparkles", "2728"),
];

/// How often an emoji was used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Use {
    emoji: Emoji,
    count: u32,
}

/// How often each emoji was used, and the quick reactions. Those keep their
/// positions, so that a second click undoes the first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "File")]
pub struct Favorites {
    used: Vec<Use>,
    places: [Emoji; COUNT],
}

/// The format on disk.
#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    used: Vec<Use>,
    places: Vec<Emoji>,
    /// Older versions counted by name, and stored the characters of some emoji.
    uses: BTreeMap<String, u32>,
    offered: Vec<String>,
    characters: BTreeMap<String, String>,
}

impl File {
    /// The emoji for a name that an older version saved.
    fn named(&self, name: &str) -> Option<Emoji> {
        let code = match self.characters.get(name) {
            Some(characters) => {
                let codes = characters.chars().filter(|it| *it != '\u{FE0F}');
                let codes = codes.map(|it| format!("{:x}", u32::from(it)));
                codes.collect::<Vec<_>>().join("-")
            }
            None => OLD.iter().find(|(known, _)| *known == name)?.1.to_owned(),
        };
        Some(unicode(name, &code))
    }
}

fn unicode(name: &str, code: &str) -> Emoji {
    Emoji {
        name: name.to_owned(),
        code: code.to_owned(),
        kind: Kind::Unicode,
    }
}

impl From<File> for Favorites {
    fn from(file: File) -> Self {
        let older = file.uses.iter().filter_map(|(name, count)| {
            let emoji = file.named(name)?;
            Some(Use {
                emoji,
                count: *count,
            })
        });
        let used = file.used.iter().cloned().chain(older).collect();
        let older = file.offered.iter().map(|name| file.named(name));
        let mut places = file.places.iter().cloned().map(Some).chain(older);
        let places: [Option<Emoji>; COUNT] = array::from_fn(|_| places.next().flatten());
        Self {
            used,
            places: filled(places),
        }
    }
}

/// Fill empty positions with the default emoji.
fn filled(mut places: [Option<Emoji>; COUNT]) -> [Emoji; COUNT] {
    array::from_fn(|index| {
        if let Some(emoji) = &places[index] {
            return emoji.clone();
        }
        let mut first = FIRST.map(|(name, code)| unicode(name, code)).into_iter();
        // There are as many defaults as positions, so one of them is unused.
        let free = first.find(|it| !places.iter().flatten().any(|other| other.is_same(it)));
        let (name, code) = FIRST[index];
        let free = free.unwrap_or_else(|| unicode(name, code));
        places[index] = Some(free.clone());
        free
    })
}

impl Default for Favorites {
    fn default() -> Self {
        File::default().into()
    }
}

impl Favorites {
    /// The quick reactions. An emoji that fails `can_show` is replaced by a
    /// default.
    pub fn offered(&self, can_show: impl Fn(&Emoji) -> bool) -> [Emoji; COUNT] {
        filled(self.places.clone().map(|it| Some(it).filter(&can_show)))
    }

    /// The emoji that were used, the most used first.
    pub fn frequent(&self) -> Vec<&Emoji> {
        let mut used: Vec<_> = self.used.iter().collect();
        used.sort_by_key(|it| std::cmp::Reverse(it.count));
        used.into_iter().map(|it| &it.emoji).collect()
    }

    /// Count a use of an emoji. Once it was used more than the least used quick
    /// reaction, it replaces that one.
    pub fn record(&mut self, emoji: &Emoji) {
        let count = match self.used.iter_mut().find(|it| it.emoji.is_same(emoji)) {
            Some(known) => {
                known.count = known.count.saturating_add(1);
                known.count
            }
            None => {
                self.used.push(Use {
                    emoji: emoji.clone(),
                    count: 1,
                });
                1
            }
        };
        if self.places.iter().any(|offered| offered.is_same(emoji)) {
            return;
        }
        let used = &self.used;
        let count_of = |emoji: &Emoji| {
            let known = used.iter().find(|it| it.emoji.is_same(emoji));
            known.map_or(0, |it| it.count)
        };
        // If several are used equally little, the last one is replaced.
        let least = self.places.iter_mut().rev().min_by_key(|it| count_of(it));
        if let Some(least) = least
            && count_of(least) < count
        {
            *least = emoji.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(favorites: &Favorites) -> [String; COUNT] {
        favorites
            .offered(|emoji| emoji.kind == Kind::Unicode)
            .map(|emoji| emoji.name)
    }

    fn named(name: &str) -> Emoji {
        File::default().named(name).unwrap()
    }

    fn duck() -> Emoji {
        Emoji {
            name: "duck".into(),
            code: "7".into(),
            kind: Kind::Custom,
        }
    }

    #[test]
    fn what_is_used_more_takes_the_place_of_what_is_used_less() {
        let mut favorites = Favorites::default();
        assert_eq!(offered(&favorites), ["+1", "heart", "joy"]);
        for (name, then) in [
            ("heart", ["+1", "heart", "joy"]),
            ("tada", ["+1", "heart", "tada"]),
            ("rocket", ["rocket", "heart", "tada"]),
            ("eyes", ["rocket", "heart", "tada"]),
            ("eyes", ["rocket", "heart", "eyes"]),
        ] {
            favorites.record(&named(name));
            assert_eq!(offered(&favorites), then);
        }
        assert_eq!(favorites.frequent()[0].name, "eyes");
        assert_eq!(favorites.frequent().len(), 4);
    }

    #[test]
    fn a_drawn_emoji_is_offered_while_it_can_be_shown() {
        let mut favorites = Favorites::default();
        favorites.record(&duck());
        let all = favorites.offered(|_| true);
        assert!(all.iter().any(|emoji| *emoji == duck()));
        // A default takes its position while it can't be shown. The saved emoji
        // stays.
        assert_eq!(offered(&favorites), ["+1", "heart", "joy"]);
        let file = serde_json::to_string(&favorites).unwrap();
        let read: Favorites = serde_json::from_str(&file).unwrap();
        assert_eq!(read.offered(|_| true), all);
    }

    #[test]
    fn a_file_of_an_older_version_is_read() {
        let old = r#"{"uses": {"duck": 4, "hugs": 2, "rofl": 3},
                      "offered": ["rofl", "duck", "+1"],
                      "characters": {"rofl": "🤣"}}"#;
        let read: Favorites = serde_json::from_str(old).unwrap();
        // A name without a known emoji is replaced by a default.
        assert_eq!(offered(&read), ["rofl", "heart", "+1"]);
        let codes: Vec<_> = read.frequent().iter().map(|it| &it.code).collect();
        assert_eq!(codes, ["1f923", "1f917"]);
    }

    #[test]
    fn a_file_without_favorites_offers_the_first_ones() {
        let read: Favorites = serde_json::from_str("{}").unwrap();
        assert_eq!(read, Favorites::default());
    }
}
