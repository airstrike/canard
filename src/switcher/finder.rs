//! Finding places by their names, also by a part of one or with letters left
//! out. This knows nothing of the app.

use std::cmp::Reverse;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// How many letters may be left out between two that are typed.
const GAP: usize = 2;

/// What a place is. What fits equally well comes in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Channel,
    /// People, and the conversations with them.
    Person,
    Organization,
    Topic,
}

impl Kind {
    /// The letter that is typed first to find only these.
    pub fn prefix(self) -> char {
        match self {
            Self::Channel => '#',
            Self::Person => '@',
            Self::Organization => '*',
            Self::Topic => '>',
        }
    }
}

/// A place that can be found.
#[derive(Debug, Clone)]
pub struct Entry<T> {
    kind: Kind,
    name: Name,
    /// Another name of it, of which only the start of a word counts.
    alias: String,
    /// What it is in, which helps to find it but is not enough.
    parent: String,
    recent: i64,
    newest: i64,
    pub target: T,
}

impl<T> Entry<T> {
    /// The place with this name.
    pub fn new(kind: Kind, name: &str, target: T) -> Self {
        Self {
            kind,
            name: Name::new(name),
            alias: String::new(),
            parent: String::new(),
            recent: 0,
            newest: 0,
            target,
        }
    }

    /// Set another name of it, such as an email.
    pub fn alias(mut self, alias: &str) -> Self {
        self.alias = fold(alias);
        self
    }

    /// Set what it is in.
    pub fn parent(mut self, parent: &str) -> Self {
        self.parent = fold(parent);
        self
    }

    /// Say when someone was there last. The most recent ones come first.
    pub fn recent(mut self, time: i64) -> Self {
        self.recent = self.recent.max(time);
        self
    }

    /// Say what its newest message is, which tells the topics of one
    /// organization apart.
    pub fn newest(mut self, id: i64) -> Self {
        self.newest = id;
        self
    }
}

/// A name without capitals and accents.
#[derive(Debug, Clone)]
struct Name {
    text: String,
    /// Where it starts, after emoji and other marks.
    start: usize,
}

impl Name {
    fn new(name: &str) -> Self {
        let text = fold(name);
        let start = text.find(char::is_alphanumeric).unwrap_or(0);
        Self { text, start }
    }
}

/// What someone typed.
#[derive(Debug, Clone, Default)]
pub struct Query {
    kind: Option<Kind>,
    text: String,
}

impl Query {
    /// Read what was typed.
    pub fn read(typed: &str) -> Self {
        const KINDS: [Kind; 4] = [Kind::Channel, Kind::Person, Kind::Organization, Kind::Topic];

        let typed = typed.trim();
        let kind = KINDS
            .into_iter()
            .find(|kind| typed.starts_with(kind.prefix()));
        let rest = kind.map_or(typed, |kind| &typed[kind.prefix().len_utf8()..]);
        Self {
            kind,
            text: fold(rest),
        }
    }

    /// Whether nothing was typed.
    pub fn is_empty(&self) -> bool {
        self.kind.is_none() && self.text.is_empty()
    }
}

/// How well a name fits, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Whole,
    /// It starts with it.
    Start,
    /// One of its words does.
    Word,
    Middle,
    /// Letters are left out.
    Gaps,
}

impl Fit {
    /// What fits about as well as another. Among those, the most recent place
    /// is the best.
    fn rank(self) -> u8 {
        match self {
            Self::Whole => 0,
            Self::Start | Self::Word => 1,
            Self::Middle => 2,
            Self::Gaps => 3,
        }
    }
}

/// Find up to `most` places, the best first.
pub fn find<'a, T>(entries: &'a [Entry<T>], query: &Query, most: usize) -> Vec<&'a Entry<T>> {
    let words: Vec<&str> = query.text.split(' ').collect();
    let letters: Vec<char> = query.text.chars().filter(|it| *it != ' ').collect();
    let mut buffer = Vec::new();
    let mut found = Vec::new();
    for entry in entries {
        if query.kind.is_some_and(|kind| kind != entry.kind) {
            continue;
        }
        let fit = if query.text.is_empty() {
            Fit::Start
        } else if let Some(fit) = fit(entry, &query.text, &words) {
            fit
        } else if has_letters(&letters, &entry.name.text, &mut buffer) {
            Fit::Gaps
        } else {
            continue;
        };
        // Without words, a short name is no better than a long one.
        let length = if query.text.is_empty() {
            0
        } else {
            entry.name.text.len()
        };
        let order = (
            fit.rank(),
            Reverse(entry.recent),
            fit,
            entry.kind,
            Reverse(entry.newest),
            length,
            entry.name.text.as_str(),
        );
        found.push((order, entry));
    }
    if found.len() > most {
        found.select_nth_unstable_by(most, |a, b| a.0.cmp(&b.0));
        found.truncate(most);
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// How a place fits without letters left out: as a whole, or by each of the
/// `words`, in any order.
fn fit<T>(entry: &Entry<T>, text: &str, words: &[&str]) -> Option<Fit> {
    if let Some(fit) = locate(text, &entry.name) {
        return Some(fit);
    }
    if starts_word(text, &entry.alias) {
        return Some(Fit::Middle);
    }
    if words.len() < 2 {
        return None;
    }
    let mut worst = None;
    let mut is_named = false;
    for word in words {
        let fit = match locate(word, &entry.name) {
            Some(fit) => {
                is_named = true;
                fit.max(Fit::Word)
            }
            None if starts_word(word, &entry.parent) => Fit::Middle,
            None => return None,
        };
        worst = worst.max(Some(fit));
    }
    worst.filter(|_| is_named)
}

/// Where a word is in a name, at its best.
fn locate(word: &str, name: &Name) -> Option<Fit> {
    let mut best = None;
    for (index, _) in name.text.match_indices(word) {
        let is_first = index == 0 || index == name.start;
        if is_first && index + word.len() == name.text.len() {
            return Some(Fit::Whole);
        }
        if is_first {
            return Some(Fit::Start);
        }
        let fit = if is_start(&name.text, index) {
            Fit::Word
        } else {
            Fit::Middle
        };
        best = Some(best.map_or(fit, |best: Fit| best.min(fit)));
    }
    best
}

/// Whether one of the words in `text` starts with this.
fn starts_word(word: &str, text: &str) -> bool {
    text.match_indices(word)
        .any(|(index, _)| is_start(text, index))
}

/// Whether a word starts at this place.
fn is_start(text: &str, index: usize) -> bool {
    let before = text[..index].chars().next_back();
    before.is_none_or(|before| !before.is_alphanumeric())
}

/// Whether these letters are in a name in their order. The first starts a
/// word. Each of the others comes soon after the one before it, or starts the
/// next word.
fn has_letters(letters: &[char], name: &str, buffer: &mut Vec<char>) -> bool {
    let [first, rest @ ..] = letters else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    buffer.clear();
    buffer.extend(name.chars());
    let name = buffer.as_slice();
    let starts = |index: usize| index == 0 || !name[index - 1].is_alphanumeric();
    let is_first = |index: &usize| name[*index] == *first && starts(*index);
    // All places where the letters so far can end.
    let mut ends: Vec<usize> = (0..name.len()).filter(is_first).collect();
    for letter in rest {
        let mut next = Vec::new();
        for end in ends {
            let soon = end + 1..(end + GAP + 2).min(name.len());
            let word = (end + 1..name.len()).find(|it| name[*it].is_alphanumeric() && starts(*it));
            for index in soon.chain(word) {
                if name[index] == *letter && !next.contains(&index) {
                    next.push(index);
                }
            }
        }
        if next.is_empty() {
            return false;
        }
        ends = next;
    }
    !ends.is_empty()
}

/// Leave out what one can type in more than one way: capitals, accents and
/// spaces that are too many.
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !folded.is_empty() {
            folded.push(' ');
        }
        if word.is_ascii() {
            folded.extend(word.chars().map(|letter| letter.to_ascii_lowercase()));
            continue;
        }
        let letters = word.nfkd().filter(|letter| !is_combining_mark(*letter));
        for letter in letters.flat_map(char::to_lowercase) {
            match letter {
                'ß' => folded.push_str("ss"),
                'æ' => folded.push_str("ae"),
                'œ' => folded.push_str("oe"),
                'þ' => folded.push_str("th"),
                'ø' => folded.push('o'),
                'ł' => folded.push('l'),
                'đ' | 'ð' => folded.push('d'),
                'ı' => folded.push('i'),
                // A capital can turn into a letter and an accent.
                _ if is_combining_mark(letter) => {}
                _ => folded.push(letter),
            }
        }
    }
    folded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(name: &'static str) -> Entry<&'static str> {
        Entry::new(Kind::Channel, name, name)
    }

    fn found(entries: &[Entry<&'static str>], typed: &str) -> Vec<&'static str> {
        let found = find(entries, &Query::read(typed), 100);
        found.into_iter().map(|entry| entry.target).collect()
    }

    fn fits(name: &'static str, typed: &str) -> bool {
        !found(&[channel(name)], typed).is_empty()
    }

    #[test]
    fn capitals_accents_and_spaces_do_not_matter() {
        for (name, typed) in [
            ("Zoë Müller", "zoe muller"),
            ("Zoe Muller", "ZOË MÜLLER"),
            ("Ångström", "angst"),
            ("Łódź", "lodz"),
            ("Smørrebrød", "smorrebrod"),
            ("Straße", "strasse"),
            ("İstanbul", "istanbul"),
            ("night  shift", " night shift "),
            ("Ｆｅｒｒｙ", "ferry"),
            ("Йога", "иога"),
        ] {
            assert!(fits(name, typed), "{name} by {typed}");
        }
    }

    #[test]
    fn a_name_is_found_by_its_start_middle_and_words_in_any_order() {
        for typed in ["boat", "rep", "pair", "repair boat", "bo re", "t r"] {
            assert!(fits("boat repair", typed), "{typed}");
        }
        for typed in ["boats", "repair shop", "z"] {
            assert!(!fits("boat repair", typed), "{typed}");
        }
        assert!(fits("boat-repair", "boat repair"));
    }

    #[test]
    fn small_gaps_are_forgiven_and_large_ones_are_not() {
        for typed in ["ngt", "nightshift", "ns", "nshift", "nght shft", "nisht"] {
            assert!(fits("night shift", typed), "{typed}");
        }
        for typed in ["nt", "nf", "ight sft", "shiftn", "nn"] {
            assert!(!fits("night shift", typed), "{typed}");
        }
    }

    #[test]
    fn the_best_fit_comes_first() {
        let names = [
            "ferns every day",
            "the referral",
            "lost ferries",
            "ferryman",
            "ferry",
            "ferr",
        ];
        let entries = names.map(channel);
        assert_eq!(found(&entries, "ferr")[..3], ["ferr", "ferry", "ferryman"]);
        assert_eq!(
            found(&entries, "ferr")[3..],
            ["lost ferries", "the referral"]
        );
        // Letters are left out only in the last of these.
        assert_eq!(
            found(&entries, "fery"),
            ["ferry", "ferryman", "ferns every day"]
        );
    }

    #[test]
    fn the_most_recent_comes_first_among_those_that_fit_as_well() {
        let entries = [
            channel("harbor"),
            channel("harbor news"),
            channel("old harbor").recent(50),
            channel("harbor watch").recent(40),
            channel("safeharbor").recent(90),
        ];
        assert_eq!(
            found(&entries, "harbor"),
            [
                "harbor",
                "old harbor",
                "harbor watch",
                "harbor news",
                "safeharbor"
            ]
        );
    }

    #[test]
    fn a_mark_before_a_name_is_not_its_start() {
        let entries = [channel("late ferry times"), channel("\u{2714} ferry times")];
        assert_eq!(
            found(&entries, "ferry times"),
            ["\u{2714} ferry times", "late ferry times"]
        );
        assert!(fits("\u{1f986} ducks", "\u{1f986}"));
    }

    #[test]
    fn what_a_place_is_in_helps_but_is_not_enough() {
        let entries = [
            Entry::new(Kind::Topic, "paint", "harbor").parent("boat repair Harbor Works"),
            Entry::new(Kind::Topic, "paint", "garden").parent("sheds Allotment"),
        ];
        assert_eq!(found(&entries, "paint boat"), ["harbor"]);
        assert_eq!(found(&entries, "allot paint"), ["garden"]);
        assert!(found(&entries, "boat").is_empty());
        assert!(found(&entries, "boat repair").is_empty());
    }

    #[test]
    fn a_person_is_found_by_their_email() {
        let person = Entry::new(Kind::Person, "Imke Brandt", "imke");
        let entries = [person.alias("office@harbor.example")];
        assert_eq!(found(&entries, "office@har"), ["imke"]);
        assert_eq!(found(&entries, "harbor.ex"), ["imke"]);
        assert!(found(&entries, "ffice").is_empty());
    }

    #[test]
    fn a_letter_before_the_words_narrows_them_to_one_kind() {
        let entries = [
            channel("ferry"),
            Entry::new(Kind::Topic, "ferry", "topic"),
            Entry::new(Kind::Organization, "Ferry", "organization"),
            Entry::new(Kind::Person, "Ferry Tern", "person"),
        ];
        assert_eq!(
            found(&entries, "ferry"),
            ["ferry", "organization", "topic", "person"]
        );
        for (typed, expected) in [
            ("#ferry", "ferry"),
            ("@ ferry", "person"),
            ("*fe", "organization"),
            (">", "topic"),
        ] {
            assert_eq!(found(&entries, typed), [expected], "{typed}");
        }
        assert!(Query::read("  ").is_empty() && !Query::read("#").is_empty());
    }

    #[test]
    fn only_so_many_are_found_and_they_are_the_best() {
        let entries: Vec<Entry<i64>> = (0..500)
            .map(|time| Entry::new(Kind::Channel, "ferry", time).recent(time))
            .collect();
        let found = find(&entries, &Query::read("fer"), 3);
        let found: Vec<i64> = found.into_iter().map(|entry| entry.target).collect();
        assert_eq!(found, [499, 498, 497]);
    }

    /// Print how long it takes: `cargo test finder::tests::thousands --
    /// --nocapture`.
    #[test]
    fn thousands_of_people_and_topics_are_searched_at_once() {
        const FIRST: [&str; 10] = [
            "Ada",
            "Imke",
            "Teo",
            "Zoë",
            "Noor",
            "Wren",
            "Bartholomew",
            "José",
            "Ines",
            "Łukasz",
        ];
        const LAST: [&str; 8] = [
            "Novak",
            "Brandt",
            "Marchetti",
            "Haddad",
            "Müller",
            "Okafor",
            "Lindqvist",
            "Tern",
        ];
        const ABOUT: [&str; 8] = [
            "ferry times",
            "lost oars",
            "night shift",
            "boat repair",
            "paint for the hull",
            "minutes of the harbor meeting",
            "winter storage",
            "who has the keys",
        ];
        let start = std::time::Instant::now();
        let people = (0..5_000).map(|id| {
            let name = format!("{} {} {id}", FIRST[id % 10], LAST[id / 10 % 8]);
            Entry::new(Kind::Person, &name, id)
                .alias(&format!("person{id}@harbor.example"))
                .parent("Harbor Works")
        });
        let topics = (0..5_000).map(|id| {
            let name = format!("{} {id}", ABOUT[id % 8]);
            Entry::new(Kind::Topic, &name, id)
                .parent("watercooler Harbor Works")
                .newest(id as i64)
        });
        let entries: Vec<_> = people.chain(topics).collect();
        println!("10,000 names are read in {:?}", start.elapsed());
        for typed in [
            "",
            "e",
            "ferry",
            "zoe mul",
            "nght shft",
            "harbor boat",
            "qqqq",
            "person49",
        ] {
            let query = Query::read(typed);
            let start = std::time::Instant::now();
            let count = find(&entries, &query, 100).len();
            let took = start.elapsed();
            println!("{typed:?} finds {count} in {took:?}");
            // A test runs without optimizations, and beside others.
            assert!(took.as_millis() < 1_000, "{typed}: {took:?}");
        }
    }
}
