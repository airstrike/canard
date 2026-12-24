//! The emoji that users can choose, by category and by name.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use canard_client::api::emoji::Names;
use canard_model::emoji::{self, Custom, Emoji, Kind};
use emojis::SkinTone;

/// The emoji to offer if the server has no list of names, as before Zulip 6.
/// All server versions know these names.
const FALLBACK: &[(&str, &str)] = &[
    ("1f44d", "+1"),
    ("2764", "heart"),
    ("1f602", "joy"),
    ("1f389", "tada"),
    ("1f914", "thinking"),
    ("1f680", "rocket"),
    ("1f440", "eyes"),
    ("1f525", "fire"),
    ("1f4af", "100"),
    ("2705", "check"),
    ("274c", "cross_mark"),
    ("1f44f", "clap"),
    ("1f64f", "pray"),
    ("1f62e", "open_mouth"),
    ("1f622", "cry"),
    ("1f44b", "wave"),
    ("1f600", "grinning"),
    ("1f44e", "thumbs_down"),
    ("1f64c", "raised_hands"),
    ("1f44c", "ok"),
    ("1f446", "point_up"),
    ("1f615", "confused"),
    ("1f609", "wink"),
    ("1f641", "frown"),
    ("1f60a", "blush"),
    ("1f60e", "sunglasses"),
    ("2b50", "star"),
    ("26a1", "zap"),
    ("1f419", "octopus"),
    ("1f6e0", "working_on_it"),
    ("1f485", "nail_care"),
    ("1f4a1", "bulb"),
    ("1f4ac", "speech_balloon"),
    ("1f631", "scream"),
    ("1f60d", "heart_eyes"),
    ("1f643", "upside_down"),
    ("1f606", "laughing"),
    ("1f605", "sweat_smile"),
    ("1f62d", "sob"),
    ("1f917", "hug"),
    ("1f4aa", "muscle"),
    ("2728", "sparkles"),
];

/// The categories, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    People,
    Nature,
    Food,
    Activities,
    Travel,
    Objects,
    Symbols,
    Flags,
}

impl Category {
    /// The title of the category.
    pub fn title(self) -> &'static str {
        match self {
            Self::People => "People",
            Self::Nature => "Nature",
            Self::Food => "Food",
            Self::Activities => "Activities",
            Self::Travel => "Travel",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
            Self::Flags => "Flags",
        }
    }
}

impl From<emojis::Group> for Category {
    fn from(group: emojis::Group) -> Self {
        use emojis::Group;
        match group {
            Group::SmileysAndEmotion | Group::PeopleAndBody => Self::People,
            Group::AnimalsAndNature => Self::Nature,
            Group::FoodAndDrink => Self::Food,
            Group::Activities => Self::Activities,
            Group::TravelAndPlaces => Self::Travel,
            Group::Objects => Self::Objects,
            Group::Symbols => Self::Symbols,
            Group::Flags => Self::Flags,
        }
    }
}

/// An emoji that users can choose.
#[derive(Debug, Clone)]
pub struct Entry {
    pub emoji: Emoji,
    /// The name to display.
    pub label: String,
    /// All its names, with spaces instead of underscores.
    names: Vec<String>,
    /// Its Unicode characters. `None` for emoji that are images.
    characters: Option<Cow<'static, str>>,
}

impl Entry {
    fn new(emoji: Emoji, names: &[String]) -> Self {
        Self {
            label: label(&emoji.name),
            names: names.iter().map(|name| plain(name)).collect(),
            characters: characters(&emoji),
            emoji,
        }
    }

    /// How well the emoji matches a search. 0 is the best match, and `None`
    /// means no match.
    fn rank(&self, query: &str) -> Option<u8> {
        let ranks = self.names.iter().filter_map(|name| {
            let start = name.find(query)?;
            Some(match start {
                0 if name.len() == query.len() => 0,
                0 => 1,
                _ if name.contains(&format!(" {query}")) => 2,
                _ => 3,
            })
        });
        ranks.min()
    }
}

/// The standard emoji of Unicode, limited to those that the server has names
/// for and the system can draw.
#[derive(Debug, Clone)]
pub struct Standard {
    entries: Vec<(Category, Entry)>,
    /// The index in `entries` by emoji code.
    places: HashMap<String, usize>,
    /// The index in `entries` by name, as written in messages.
    named: HashMap<String, usize>,
}

impl Standard {
    /// Sort the emoji into categories. Those for which `can_draw` returns false
    /// are left out.
    pub fn new(names: Names, can_draw: impl Fn(&str) -> bool) -> Self {
        let order: HashMap<&str, usize> = emojis::iter()
            .enumerate()
            .map(|(place, emoji)| (emoji.as_str(), place))
            .collect();
        let mut sorted: Vec<_> = names
            .into_iter()
            .filter_map(|(code, names)| {
                let emoji = Emoji {
                    name: names.first()?.clone(),
                    code,
                    kind: Kind::Unicode,
                };
                let entry = Entry::new(emoji, &names);
                let characters = entry.characters.as_deref()?;
                let known = emojis::get(characters);
                let is_tone = matches!(
                    characters,
                    "\u{1F3FB}" | "\u{1F3FC}" | "\u{1F3FD}" | "\u{1F3FE}" | "\u{1F3FF}"
                );
                let tone = known.and_then(emojis::Emoji::skin_tone);
                if is_tone
                    || tone.is_some_and(|tone| tone != SkinTone::Default)
                    || !can_draw(characters)
                {
                    return None;
                }
                let category = known.map_or(Category::Symbols, |it| it.group().into());
                let place = order.get(characters).copied().unwrap_or(usize::MAX);
                Some((category, place, entry, names))
            })
            .collect();
        sorted.sort_by_key(|(category, place, ..)| (*category, *place));
        let mut standard = Self {
            entries: Vec::with_capacity(sorted.len()),
            places: HashMap::with_capacity(sorted.len()),
            named: HashMap::new(),
        };
        for (place, (category, _, entry, names)) in sorted.into_iter().enumerate() {
            standard.places.insert(entry.emoji.code.clone(), place);
            standard
                .named
                .extend(names.into_iter().map(|name| (name, place)));
            standard.entries.push((category, entry));
        }
        standard
    }

    /// The characters of an emoji by its name, as in `:tada:`.
    pub fn spelled(&self, name: &str) -> Option<&str> {
        let place = *self.named.get(name)?;
        self.entries.get(place)?.1.characters.as_deref()
    }
}

impl Default for Standard {
    fn default() -> Self {
        let names = FALLBACK
            .iter()
            .map(|(code, name)| ((*code).to_owned(), vec![(*name).to_owned()]));
        Self::new(names.collect(), |_| true)
    }
}

/// All emoji that users can choose.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub standard: Arc<Standard>,
    /// The custom emoji, and the one that comes with Zulip.
    drawn: Vec<Entry>,
}

impl Catalog {
    /// Set the custom emoji. `extra` is the emoji that comes with Zulip. It is
    /// left out if a custom one has the same name.
    pub(super) fn set_drawn(&mut self, custom: &[Custom], extra: Emoji) {
        let mut drawn: Vec<Entry> = custom
            .iter()
            .filter(|custom| !custom.deactivated)
            .map(|custom| {
                let emoji = Emoji {
                    name: custom.name.clone(),
                    code: custom.id.clone(),
                    kind: Kind::Custom,
                };
                Entry::new(emoji, std::slice::from_ref(&custom.name))
            })
            .collect();
        drawn.sort_by(|a, b| a.emoji.name.cmp(&b.emoji.name));
        if !drawn.iter().any(|entry| entry.emoji.name == extra.name) {
            let names = [extra.name.clone()];
            drawn.push(Entry::new(extra, &names));
        }
        self.drawn = drawn;
    }

    /// The custom emoji, and the one that comes with Zulip.
    pub fn drawn(&self) -> impl Iterator<Item = &Entry> {
        self.drawn.iter()
    }

    /// The standard emoji with their categories. Emoji of the same category are
    /// next to each other.
    pub fn standard(&self) -> impl Iterator<Item = (Category, &Entry)> {
        let entries = self.standard.entries.iter();
        entries.map(|(category, entry)| (*category, entry))
    }

    /// The entry of an emoji, identified by its code.
    pub fn find(&self, emoji: &Emoji) -> Option<&Entry> {
        match emoji.kind {
            Kind::Unicode => {
                let place = *self.standard.places.get(&emoji.code)?;
                self.standard.entries.get(place).map(|(_, entry)| entry)
            }
            _ => self.drawn.iter().find(|entry| entry.emoji.is_same(emoji)),
        }
    }

    /// Whether users can choose this emoji for a reaction.
    pub fn is_offered(&self, emoji: &Emoji) -> bool {
        self.find(emoji).is_some()
    }

    /// The emoji that match a search, best matches first. Spaces and
    /// underscores are treated the same.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let query = plain(query.trim().trim_matches(':'));
        let standard = self.standard.entries.iter().map(|(_, entry)| entry);
        let mut found: Vec<(u8, &Entry)> = self
            .drawn
            .iter()
            .chain(standard)
            .filter_map(|entry| Some((entry.rank(&query)?, entry)))
            .collect();
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, entry)| entry).collect()
    }

    /// The characters of an emoji, even if users can't choose it.
    pub fn characters(&self, emoji: &Emoji) -> Option<Cow<'static, str>> {
        let known = self
            .find(emoji)
            .and_then(|entry| entry.characters.clone())
            .or_else(|| characters(emoji));
        // Some old reactions have no emoji code, only a name.
        known.or_else(|| {
            let named = self.standard.spelled(&emoji.name);
            let named = named.filter(|_| emoji.kind == Kind::Unicode)?;
            Some(Cow::Owned(named.to_owned()))
        })
    }
}

/// The characters of an emoji, including the variation selector that requests a
/// color image. Zulip's codes leave it out.
fn characters(emoji: &Emoji) -> Option<Cow<'static, str>> {
    let characters = match emoji.kind {
        Kind::Unicode => emoji::characters(&emoji.code)?,
        _ => return None,
    };
    Some(match emojis::get(&characters) {
        Some(known) => Cow::Borrowed(known.as_str()),
        None => Cow::Owned(characters),
    })
}

/// Normalize a name or a search text, so that they can be compared.
fn plain(name: &str) -> String {
    name.to_lowercase().replace('_', " ")
}

/// The name of an emoji for display.
pub fn label(name: &str) -> String {
    match name {
        "+1" => "Thumbs up".to_owned(),
        "-1" => "Thumbs down".to_owned(),
        name => {
            let words = name.replace('_', " ");
            let mut letters = words.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard(names: &[(&str, &[&str])]) -> Standard {
        let names = names.iter().map(|(code, names)| {
            let names = names.iter().map(|name| (*name).to_owned());
            ((*code).to_owned(), names.collect())
        });
        Standard::new(names.collect(), |_| true)
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog {
            standard: Arc::new(standard(&[
                ("1f1f5-1f1f9", &["portugal"]),
                ("1f955", &["carrot"]),
                ("1f44d", &["+1", "thumbs_up", "like"]),
                ("1f986", &["duck"]),
                ("1f44d-1f3fd", &["thumbs_up_medium"]),
                ("1f3fd", &["medium_skin"]),
                ("2764", &["heart", "love"]),
                ("1f499", &["blue_heart"]),
                ("e000", &["nobody_knows"]),
            ])),
            drawn: Vec::new(),
        };
        let custom = |id: &str, name: &str, deactivated| Custom {
            id: id.into(),
            name: name.into(),
            source_url: String::new(),
            still_url: None,
            deactivated,
        };
        let extra = Emoji {
            name: "zulip".into(),
            code: "zulip".into(),
            kind: Kind::Extra,
        };
        let drawn = [
            custom("2", "rubber_duck", false),
            custom("1", "heart_boat", false),
            custom("3", "old_duck", true),
        ];
        catalog.set_drawn(&drawn, extra);
        catalog
    }

    fn found(query: &str) -> Vec<String> {
        let names = |entry: &Entry| entry.emoji.name.clone();
        catalog().search(query).into_iter().map(names).collect()
    }

    #[test]
    fn emoji_stand_in_their_categories_without_tones() {
        let catalog = catalog();
        let names: Vec<_> = catalog
            .standard()
            .map(|(category, entry)| (category, entry.emoji.name.as_str()))
            .collect();
        use Category::{Flags, Food, Nature, People, Symbols};
        assert_eq!(
            names,
            [
                (People, "heart"),
                (People, "blue_heart"),
                (People, "+1"),
                (Nature, "duck"),
                (Food, "carrot"),
                (Symbols, "nobody_knows"),
                (Flags, "portugal"),
            ]
        );
        let drawn: Vec<_> = catalog.drawn().map(|it| it.emoji.name.as_str()).collect();
        assert_eq!(drawn, ["heart_boat", "rubber_duck", "zulip"]);
    }

    #[test]
    fn what_can_not_be_drawn_is_left_out() {
        let names = vec![
            ("1f986".to_owned(), vec!["duck".to_owned()]),
            ("1f955".to_owned(), vec!["carrot".to_owned()]),
        ];
        let standard = Standard::new(names, |characters| characters != "\u{1F955}");
        assert_eq!(standard.entries.len(), 1);
    }

    #[test]
    fn all_names_are_searched_and_the_best_fit_is_first() {
        assert_eq!(found("heart"), ["heart", "heart_boat", "blue_heart"]);
        assert_eq!(found("duck"), ["duck", "rubber_duck"]);
        assert_eq!(found(":love:"), ["heart"]);
        for query in ["thumbs up", "Thumbs_Up", " thumbs"] {
            assert_eq!(found(query), ["+1"], "{query}");
        }
        assert!(found("xyzzy").is_empty());
    }

    #[test]
    fn characters_ask_for_a_picture_and_a_name_is_enough() {
        let mut heart = Emoji {
            name: "love".into(),
            code: "2764".into(),
            kind: Kind::Unicode,
        };
        let characters = |emoji: &Emoji| catalog().characters(emoji);
        assert_eq!(characters(&heart).as_deref(), Some("\u{2764}\u{FE0F}"));
        heart.code.clear();
        assert_eq!(characters(&heart).as_deref(), Some("\u{2764}\u{FE0F}"));
        heart.kind = Kind::Custom;
        assert_eq!(characters(&heart), None);
    }

    #[test]
    fn there_is_something_to_choose_without_a_list() {
        let fallback = Standard::default();
        assert_eq!(fallback.entries.len(), FALLBACK.len());
    }
}
