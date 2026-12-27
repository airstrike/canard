//! Highlights blocks of Rust with the highlighter of icedcn. It knows Rust
//! better than the highlighter of iced, which handles all other languages.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;
use std::thread;

use iced::Font;
use iced::advanced::text::Span;
use iced::futures::channel::oneshot;
use iced::widget::markdown::{Bullet, Item, Uri};
use icedcn::widget::markdown::highlighter::{CAPTURE_NAMES, Highlighter};

use super::words;
use crate::theme::code::{Kind, Palette};

/// The language name that marks a block of Rust in the Markdown for iced.
pub(super) const NAME: &str = "canard-rust";

/// The words of a line, as byte ranges in the code of the block, with their
/// kinds.
pub(super) type Line = Vec<(Range<usize>, Kind)>;

/// The highlighted blocks of Rust in a text, by their code. They are
/// highlighted once, and get their colors when they are drawn.
#[derive(Debug, Default)]
pub(super) struct Blocks(HashMap<String, Vec<Line>>);

impl Blocks {
    /// Highlight the blocks of Rust in a text. Blocks the app if the
    /// highlighter hasn't loaded.
    pub(super) fn read(items: &[Item]) -> Self {
        let mut blocks = Self::default();
        blocks.gather(items, &mut Highlighter::new());
        blocks
    }

    /// The highlighted lines of this code. `None` if it is in another language.
    pub(super) fn get(&self, language: Option<&str>, code: &str) -> Option<&[Line]> {
        let lines = self.0.get(code).filter(|_| language == Some(NAME))?;
        Some(lines)
    }

    fn gather(&mut self, items: &[Item], highlighter: &mut Highlighter) {
        for item in items {
            match item {
                Item::CodeBlock {
                    language: Some(language),
                    code,
                    ..
                } if language == NAME => {
                    if !self.0.contains_key(code)
                        && let Some(lines) = read(code, highlighter)
                    {
                        self.0.insert(code.clone(), lines);
                    }
                }
                Item::Quote(items) => self.gather(items, highlighter),
                Item::List { bullets, .. } => {
                    for Bullet::Point { items } | Bullet::Task { items, .. } in bullets {
                        self.gather(items, highlighter);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether the info string of a code block, such as `rust,ignore`, means Rust.
pub(super) fn is_named(language: &str) -> bool {
    let name = language.split(',').next().unwrap_or_default().trim();
    ["rust", "rs"]
        .iter()
        .any(|it| name.eq_ignore_ascii_case(it))
}

/// Whether the highlighter works. Empty until [`load`] has finished.
static WORKS: OnceLock<bool> = OnceLock::new();

/// Load the highlighter on a thread of its own, because the first use of it is
/// slow.
pub(super) async fn load() {
    let (sender, receiver) = oneshot::channel();
    // If the thread doesn't start or panics, the sender is dropped, and the
    // receiver returns an error.
    let _ = thread::Builder::new().spawn(move || {
        Highlighter::new().highlight("", "rust");
        let _ = sender.send(());
    });
    let works = receiver.await.is_ok();
    let _ = WORKS.set(works);
}

/// Whether the highlighter works. `None` while it is still loading.
pub(super) fn works() -> Option<bool> {
    WORKS.get().copied()
}

/// Highlight the lines of `code`. `None` if the result doesn't match the code.
fn read(code: &str, highlighter: &mut Highlighter) -> Option<Vec<Line>> {
    let found = highlighter.highlight(code, "rust");
    let mut lines = Vec::with_capacity(found.len());
    let mut attribute = Attribute::default();
    let mut start = 0;
    for (text, pieces) in code.lines().zip(&found) {
        let pieces: Vec<Piece<'_>> = pieces
            .iter()
            .map(|piece| Piece {
                text: &piece.text,
                name: piece
                    .capture
                    .and_then(|capture| CAPTURE_NAMES.get(capture as usize))
                    .copied()
                    .unwrap_or_default(),
            })
            .collect();
        let mut line: Line = Vec::with_capacity(pieces.len());
        let mut at = start;
        for (place, piece) in pieces.iter().enumerate() {
            let end = at + piece.text.len();
            if code.get(at..end) != Some(piece.text) {
                return None;
            }
            let around = Around {
                before: &pieces[..place],
                after: &pieces[place + 1..],
            };
            let kind = attribute
                .kind(piece, &around)
                .unwrap_or_else(|| kind(piece, &around));
            for (range, kind) in words::split(piece.text, at..end, kind) {
                match line.last_mut() {
                    Some((before, last)) if *last == kind => before.end = range.end,
                    _ => line.push((range, kind)),
                }
            }
            at = end;
        }
        if at != start + text.len() {
            return None;
        }
        lines.push(line);
        start = at + 1;
    }
    (!lines.is_empty() && lines.len() == code.lines().count()).then_some(lines)
}

/// The spans of a line of `code`, in the colors of a theme.
pub(super) fn spans<'a>(
    code: &'a str,
    line: &Line,
    palette: &Palette,
    font: Font,
) -> Vec<Span<'a, Uri>> {
    line.iter()
        .map(|(range, kind)| words::word(&code[range.clone()], *kind, palette, font))
        .collect()
}

/// A word with the capture name that the highlighter gives it.
struct Piece<'a> {
    text: &'a str,
    name: &'static str,
}

/// The words before and after a word on the same line.
struct Around<'a> {
    before: &'a [Piece<'a>],
    after: &'a [Piece<'a>],
}

impl<'a> Around<'a> {
    /// The words before it, starting with the closest, without whitespace.
    fn before(&self) -> impl Iterator<Item = &'a str> {
        let words = self.before.iter().rev().map(|it| it.text.trim());
        words.filter(|it| !it.is_empty())
    }

    /// The next word, without whitespace.
    fn next(&self) -> Option<&'a str> {
        let mut words = self.after.iter().map(|it| it.text.trim());
        words.find(|it| !it.is_empty())
    }

    /// Whether the word is an item of a type, such as `Happy` in `Mood::Happy`.
    /// Not for `T::Item` and `Self::Item`, which are types most of the time.
    fn is_in_type(&self) -> bool {
        let mut before = self.before();
        before.next() == Some("::")
            && before.next().is_some_and(|it| {
                it.len() > 1 && it != "Self" && it.starts_with(char::is_uppercase)
            })
    }
}

/// The number of open brackets since the `#` of an attribute. `None` outside of
/// an attribute.
#[derive(Default)]
struct Attribute(Option<usize>);

impl Attribute {
    /// The kind of a word within an attribute, if it differs from the kind that
    /// the word has elsewhere.
    fn kind(&mut self, piece: &Piece<'_>, around: &Around<'_>) -> Option<Kind> {
        let Some(depth) = &mut self.0 else {
            let is_start = piece.text == "#" && matches!(around.next(), Some("[" | "!"));
            return is_start.then(|| {
                self.0 = Some(0);
                Kind::Hash
            });
        };
        match (piece.name.split('.').next()?, piece.text) {
            ("punctuation", "!") if *depth == 0 => Some(Kind::Hash),
            ("punctuation", "[") => {
                *depth += 1;
                (*depth == 1).then_some(Kind::Frame)
            }
            ("punctuation", "]") => {
                *depth = depth.saturating_sub(1);
                let is_end = *depth == 0;
                if is_end {
                    self.0 = None;
                }
                is_end.then_some(Kind::Frame)
            }
            ("function" | "special" | "attribute", _) => Some(Kind::Attribute),
            ("type", _) => Some(Kind::Derived),
            _ => None,
        }
    }
}

/// The kind of a word, by its capture name and the words around it.
fn kind(piece: &Piece<'_>, around: &Around<'_>) -> Kind {
    let text = piece.text;
    let (family, rest) = piece.name.split_once('.').unwrap_or((piece.name, ""));
    match family {
        // The highlighter calls the `_` placeholder a comment.
        "comment" if text == "_" => Kind::Plain,
        "comment" => Kind::Comment,
        "keyword" => keyword(text),
        "label" if text == "'" => Kind::Tick,
        "label" => Kind::Lifetime,
        "operator" | "special" if text == "&" => Kind::Borrow,
        "operator" if words::compares(text) => Kind::Comparison,
        "operator" => Kind::Operator,
        "special" if text == "?" => Kind::Operator,
        "special" | "attribute" => Kind::Attribute,
        "punctuation" => match text {
            "&" => Kind::Borrow,
            "'" => Kind::Tick,
            "->" => Kind::Arrow,
            "::" => Kind::Path,
            ":" | "." => Kind::Colon,
            "," | ";" => Kind::Separator,
            "|" => Kind::Bar,
            "<" | ">" => Kind::Angle,
            _ => Kind::Punctuation,
        },
        "function" if rest == "macro" => Kind::Macro,
        "function" => Kind::Function,
        "type" if rest == "enum.variant" => match text {
            "Some" | "None" | "Ok" | "Err" => Kind::Prelude,
            _ => variant(around),
        },
        // The highlighter has one name for primitive types, such as `usize`,
        // and types of the standard library.
        "type" if rest == "builtin" && text.starts_with(char::is_lowercase) => Kind::Primitive,
        "type" if rest == "builtin" => Kind::Library,
        "type" if text == "Self" => Kind::SelfType,
        "type" | "constructor" if around.is_in_type() => variant(around),
        "type" if is_declared(around) => Kind::Declared,
        "type" | "constructor" => Kind::Type,
        "namespace" => Kind::Namespace,
        "string" if rest == "escape" => Kind::Escape,
        "string" => Kind::String,
        // A character literal is colored like a string.
        "constant" if text.starts_with(['\'', 'b']) && text.ends_with('\'') => Kind::String,
        "constant" if text.starts_with('\\') => Kind::Escape,
        "constant" if rest == "builtin" => Kind::Boolean,
        "constant" if rest == "numeric" => Kind::Number,
        "constant" => Kind::Constant,
        "number" => Kind::Number,
        "variable" if rest == "builtin" => Kind::Receiver,
        "variable" if rest == "parameter" => Kind::Parameter,
        "variable" if rest == "other.member" => match around.before().next() {
            Some(".") => Kind::Access,
            _ => Kind::Field,
        },
        // Within a macro, the highlighter doesn't distinguish fields from
        // variables.
        "variable" if around.before().next() == Some(".") => Kind::Access,
        "variable" => Kind::Variable,
        _ => Kind::Plain,
    }
}

fn keyword(text: &str) -> Kind {
    match text {
        "let" | "struct" | "enum" | "union" | "type" | "trait" | "mod" | "extern" => Kind::Storage,
        "const" | "static" => Kind::Const,
        "pub" => Kind::Pub,
        "mut" => Kind::Mut,
        "fn" => Kind::Fn,
        "use" => Kind::Import,
        "if" | "else" | "match" | "for" | "in" | "while" | "loop" | "return" | "break"
        | "continue" | "await" | "yield" | "try" => Kind::Control,
        _ => Kind::Keyword,
    }
}

fn variant(around: &Around<'_>) -> Kind {
    if around.next() == Some("(") {
        Kind::Filled
    } else {
        Kind::Variant
    }
}

fn is_declared(around: &Around<'_>) -> bool {
    let before = around.before().next();
    matches!(before, Some("struct" | "enum" | "union" | "trait" | "type"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Code with many kinds of words.
    const DUCKS: &str = r##"//! Docs
#![allow(dead_code)]
use std::collections::{HashMap, hash_map::Entry};
use crate::model::User as Person;
mod inner;
/* block
   goes on */
/// A duck.
#[derive(Debug, Clone, Default)]
#[serde(rename = "a")]
pub struct Duck<'a, T: Clone + 'static> where T: Send { name: &'a str, hour: u8, all: Vec<T>, of: Option<Box<dyn Fn(u8) -> bool>> }
enum Mood { Happy, Sad(u32), Odd { x: f64 } }
const MAX: usize = 1_000;
static NAMES: &[&str] = &["a\n", r"b", "c"];
macro_rules! quack { ($e:expr) => { println!("{}", $e) }; }
impl<'a, T: Clone> Iterator for Duck<'a, T> {
    type Item = Self;
    async fn next(&mut self, mut n: i64) -> Result<Option<Self>, String> {
        let c = 'x'; let d = '\n'; let e = b'q'; let ok = true;
        let mut map: HashMap<String, Vec<u8>> = HashMap::new();
        if n >= 3 && !ok || n != 4 { n += 1; return Err("no".into()); }
        for i in 0..10 { map.insert(format!("{i:?}"), vec![1, 2]); }
        let (a, _) = (*self.name, -1.5e3);
        match Mood::Sad(3) { Mood::Happy | Mood::Odd { .. } => None, Mood::Sad(x @ 1..=5) => Some(x), _ => unreachable!() };
        let v = std::mem::size_of::<T>(); drop(v); let f = |x: u8| x as u32 << 2;
        'outer: loop { break 'outer; }
        unsafe { inner::go(&map, &mut n)?.await }; self.x.y = MAX; Ok(Some(self.clone()))
    }
}"##;

    fn content(source: &str) -> super::super::Content {
        crate::testing::load_highlighter();
        super::super::parse(source)
    }

    /// The words of a block of Rust, with their kinds.
    fn kinds(code: &str) -> Vec<(&str, Kind)> {
        let lines = read(code, &mut Highlighter::new()).unwrap();
        let pieces = lines.into_iter().flatten();
        pieces
            .map(|(range, kind)| (code[range].trim(), kind))
            .collect()
    }

    fn assert_kinds(code: &str, expected: &[(&str, Kind)]) {
        let found = kinds(code);
        for wanted in expected {
            assert!(found.contains(wanted), "{wanted:?} in {found:?}");
        }
    }

    #[test]
    fn every_word_of_a_method_has_its_kind() {
        let code = r#"impl Pond {
    // Counts the ducks that are awake.
    pub fn awake(&self, hour: u8) -> usize {
        let mut name: String = "mal\nlard".into();
        println!("{name} is up at {hour}");
        self.ducks(name).filter(|duck| duck.hour < 22).count()
    }
}"#;
        assert_kinds(
            code,
            &[
                ("impl", Kind::Keyword),
                ("Pond", Kind::Type),
                ("// Counts the ducks that are awake.", Kind::Comment),
                ("pub", Kind::Pub),
                ("fn", Kind::Fn),
                ("awake", Kind::Function),
                ("&", Kind::Borrow),
                ("self", Kind::Receiver),
                ("hour", Kind::Parameter),
                (":", Kind::Colon),
                ("u8", Kind::Primitive),
                ("->", Kind::Arrow),
                ("let", Kind::Storage),
                ("mut", Kind::Mut),
                ("name", Kind::Variable),
                ("String", Kind::Library),
                ("=", Kind::Operator),
                ("\"", Kind::Quote),
                ("mal", Kind::String),
                ("\\", Kind::Backslash),
                ("n", Kind::Escape),
                ("into", Kind::Function),
                ("println!", Kind::Macro),
                ("{name} is up at {hour}", Kind::String),
                ("|", Kind::Bar),
                ("hour", Kind::Access),
                ("<", Kind::Comparison),
                ("22", Kind::Number),
                (";", Kind::Separator),
            ],
        );
    }

    #[test]
    fn rarer_words_have_their_kind_too() {
        assert_kinds(
            DUCKS,
            &[
                ("derive", Kind::Attribute),
                ("serde", Kind::Attribute),
                ("goes on */", Kind::Comment),
                ("Happy", Kind::Variant),
                ("Sad", Kind::Filled),
                ("None", Kind::Prelude),
                ("Self", Kind::SelfType),
                ("x", Kind::String),
                ("true", Kind::Boolean),
                ("MAX", Kind::Constant),
                ("size_of", Kind::Function),
                ("'", Kind::Tick),
                ("outer", Kind::Lifetime),
                ("for", Kind::Control),
                ("?", Kind::Operator),
            ],
        );
    }

    #[test]
    fn an_attribute_ends_with_its_bracket() {
        assert_kinds(
            "#[derive(Debug, Clone)]\n#[cfg(any(a = [1], b))] struct Duck([u8; 2]);\nfn f() { a[0] }",
            &[
                ("#", Kind::Hash),
                ("[", Kind::Frame),
                ("Clone", Kind::Derived),
                ("[", Kind::Punctuation),
                ("struct", Kind::Storage),
                ("Duck", Kind::Declared),
                ("f", Kind::Function),
            ],
        );
        let frames = |code| {
            let kinds = kinds(code).into_iter();
            kinds.filter(|it| it.1 == Kind::Frame).count()
        };
        assert_eq!(frames("#[a([1])] struct B([u8; 2]);"), 2);
        assert_eq!(frames("#![a]\nfn f() { b[0] }"), 2);
    }

    #[test]
    fn a_type_within_a_type_is_no_variant() {
        assert_kinds(
            "fn a(b: Self::Item, c: T::Key) { Mood::Sad; std::fmt::Error }",
            &[
                ("Item", Kind::Type),
                ("Key", Kind::Type),
                ("Sad", Kind::Variant),
                ("Error", Kind::Type),
            ],
        );
    }

    #[test]
    fn the_text_of_a_block_stays_as_it_is() {
        let palette = crate::testing::palette();
        for code in [
            DUCKS,
            "fn a() {\n\n\n    b\n}",
            "\n\n  fn a() {}\n\n",
            "\tlet é = \"🦆\n  open",
            "fn unfinished(a: &'",
            "/* never closed\n\n  x",
            "]})>> ?? fn fn",
            "   ",
        ] {
            let code = &format!("{code}\n");
            let lines = read(code, &mut Highlighter::new()).expect(code);
            let drawn: Vec<String> = lines
                .iter()
                .map(|line| spans(code, line, &palette, crate::font::MONO))
                .map(|line| line.iter().map(|span| span.text.as_ref()).collect())
                .collect();
            assert_eq!(drawn, code.lines().collect::<Vec<_>>());
        }
        assert!(read("", &mut Highlighter::new()).is_none());
    }

    #[test]
    fn only_blocks_of_rust_are_read_wherever_they_are() {
        let found = |source: &str| content(source).rust().unwrap().0.len();
        for source in [
            "```rust\na\n```",
            "```rs\na\n```",
            "```Rust,ignore\na\n```",
            "> ```rust\n> a\n> ```",
            "- ```rust\n  a\n  ```",
        ] {
            assert_eq!(found(source), 1, "{source}");
        }
        for source in [
            "```\nfn a() {}\n```",
            "```python\na\n```",
            "```rust\n```",
            "    fn a() {}",
            "`fn a()`",
        ] {
            assert_eq!(found(source), 0, "{source}");
        }
        // The same code in another language isn't highlighted as Rust.
        let both = content("```rust\na\n```\n\n```python\na\n```");
        let Item::CodeBlock { code, .. } = &both.parsed.items()[0] else {
            panic!("a block");
        };
        let blocks = both.rust().unwrap();
        assert!(blocks.get(Some(NAME), code).is_some());
        assert!(blocks.get(Some("python"), code).is_none());
        assert!(blocks.get(None, code).is_none());
    }

    #[test]
    fn another_theme_colors_the_same_pieces() {
        let content = content("```rust\nlet a = self.b(1);\n```");
        let Item::CodeBlock { code, .. } = &content.parsed.items()[0] else {
            panic!("a block");
        };
        let lines = content.rust().unwrap().get(Some(NAME), code).unwrap();
        let color = |id: &str, word: &str| {
            let palette = Palette::from(&crate::theme::scheme::find(id).unwrap());
            // Drawing gets the highlighted words, and no highlighter.
            let spans = spans(code, &lines[0], &palette, crate::font::MONO);
            let span = spans.iter().find(|it| it.text.trim() == word);
            span.unwrap().color
        };
        for word in ["let", "b", "1"] {
            assert_ne!(color("paper-light", word), color("classic-dracula", word));
        }
        assert!(color("paper-light", "self").is_some());
        assert!(color("canard", "self").is_none());
    }

    #[test]
    fn only_comments_are_italic() {
        let code = "// a\nlet b;\n";
        let lines = read(code, &mut Highlighter::new()).unwrap();
        let palette = crate::testing::palette();
        let base = crate::font::MONO.weight(iced::font::Weight::Bold);
        let [comment, other] = [0, 1].map(|at| spans(code, &lines[at], &palette, base)[0].font);
        let font = comment.unwrap();
        assert_eq!(font.style, iced::font::Style::Italic);
        assert_eq!(font.weight, base.weight);
        assert_eq!(font.family, base.family);
        assert_eq!(other, None);
    }

    #[test]
    #[ignore = "measures"]
    fn measure_the_time_to_highlight() {
        use std::time::Instant;
        let long: String = std::iter::repeat_n(DUCKS, 12)
            .collect::<Vec<_>>()
            .join("\n");
        let long: String = long
            .lines()
            .take(300)
            .map(|line| format!("{line}\n"))
            .collect();
        let [source, plain] = ["rust", NAME].map(|name| format!("```{name}\n{long}```"));
        let now = Instant::now();
        assert!(read("fn a() {}\n", &mut Highlighter::new()).is_some());
        println!("first use {:?}", now.elapsed());
        for _ in 0..3 {
            let now = Instant::now();
            assert_eq!(read(&long, &mut Highlighter::new()).unwrap().len(), 300);
            let ours = now.elapsed();
            let now = Instant::now();
            let parsed = iced::widget::markdown::Content::parse(&source);
            println!("300 lines {ours:?}, iced {:?}", now.elapsed());
            drop(parsed);
            let now = Instant::now();
            let parsed = iced::widget::markdown::Content::parse(&plain);
            println!("iced without {:?}", now.elapsed());
            let blocks = Blocks::read(parsed.items());
            let Item::CodeBlock { code, .. } = &parsed.items()[0] else {
                panic!()
            };
            let palette = crate::testing::palette();
            let now = Instant::now();
            let lines = blocks.get(Some(NAME), code).unwrap();
            let count: usize = lines
                .iter()
                .map(|it| spans(code, it, &palette, crate::font::MONO).len())
                .sum();
            println!("coloring {count} pieces {:?}", now.elapsed());
        }
        let now = Instant::now();
        for _ in 0..100 {
            read(
                "fn a(b: u8) -> u8 {\n    b + 1\n}\n",
                &mut Highlighter::new(),
            );
        }
        println!("100 short ones {:?}", now.elapsed());
    }
}
