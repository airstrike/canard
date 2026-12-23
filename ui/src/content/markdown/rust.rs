//! Rust in blocks of code, read by the highlighter of icedcn. It knows the
//! language better than the one of iced, which all other languages go through.

use std::collections::HashMap;
use std::ops::Range;

use iced::advanced::text::Span;
use iced::widget::markdown::{Bullet, Item, Uri};
use iced::widget::span;
use iced::widget::text::highlighter::Style;
use iced::{Code, Font};
use icedcn::widget::markdown::highlighter::{CAPTURE_NAMES, Highlighter};

use crate::{Theme, theme};

/// What a block of Rust is called in the text that iced reads.
pub(super) const NAME: &str = "canard-rust";

/// What a piece of code is, which decides its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// One that iced has as well.
    Known(Code),
    /// `self`.
    Receiver,
}

/// The pieces of a line, as places in the code of its block. What has no kind
/// looks like other text.
pub(super) type Line = Vec<(Range<usize>, Option<Kind>)>;

/// The blocks of Rust in a text, by their code. They are read once, and get
/// their colors when they are drawn.
#[derive(Debug, Default)]
pub(super) struct Blocks(HashMap<String, Vec<Line>>);

impl Blocks {
    pub(super) fn read(items: &[Item]) -> Self {
        let mut blocks = Self::default();
        blocks.gather(items, &mut Highlighter::new());
        blocks
    }

    /// The lines of this code, unless it is in another language.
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

/// Whether a block is in Rust by what follows its fence, such as `rust,ignore`.
pub(super) fn is_named(language: &str) -> bool {
    let name = language.split(',').next().unwrap_or_default().trim();
    ["rust", "rs"]
        .iter()
        .any(|it| name.eq_ignore_ascii_case(it))
}

pub(super) fn warm_up() {
    Highlighter::new().highlight("", "rust");
}

/// Read the lines of `code`, or nothing if they are not all there.
fn read(code: &str, highlighter: &mut Highlighter) -> Option<Vec<Line>> {
    let found = highlighter.highlight(code, "rust");
    let mut lines = Vec::with_capacity(found.len());
    let mut start = 0;
    for (text, pieces) in code.lines().zip(&found) {
        let mut line: Line = Vec::with_capacity(pieces.len());
        let mut at = start;
        for piece in pieces {
            let end = at + piece.text.len();
            if code.get(at..end) != Some(piece.text.as_str()) {
                return None;
            }
            let kind = piece
                .capture
                .and_then(|capture| CAPTURE_NAMES.get(capture as usize))
                .and_then(|name| kind(name, &piece.text));
            match line.last_mut() {
                Some((range, last)) if *last == kind => range.end = end,
                _ => line.push((at..end, kind)),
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

/// The pieces of a line of `code` in the colors of a theme.
pub(super) fn spans<'a>(
    code: &'a str,
    line: &Line,
    theme: &Theme,
    font: Font,
) -> Vec<Span<'a, Uri>> {
    line.iter()
        .map(|(range, kind)| {
            let style = match kind {
                Some(Kind::Known(code)) => super::highlight(*code, theme),
                Some(Kind::Receiver) => Style {
                    color: theme::receiver(theme).map(Into::into),
                    ..Style::default()
                },
                None => Style::default(),
            };
            span(&code[range.clone()])
                .color_maybe(style.color)
                .font_maybe(style.style.map(|style| Font { style, ..font }))
        })
        .collect()
}

/// What a piece of code is by the name that icedcn has for it.
fn kind(name: &str, text: &str) -> Option<Kind> {
    let (family, rest) = name.split_once('.').unwrap_or((name, ""));
    let code = match family {
        // `_` for what is left out.
        "comment" if text == "_" => return None,
        "comment" => Code::Comment,
        "keyword" | "label" | "operator" => Code::Keyword,
        // Of a reference and of a lifetime. The arrow is there too.
        "punctuation" if matches!(text, "&" | "'") => Code::Keyword,
        "special" if text == "?" => Code::Keyword,
        "function" if rest == "macro" => Code::Support,
        "function" => Code::Function,
        // `derive` is the other special one.
        "attribute" | "special" => Code::Support,
        // Of the types that come with the language, some are words of it, such
        // as `usize`, and the others are from its library.
        "type" if rest == "builtin" => {
            if text.starts_with(char::is_lowercase) {
                Code::Keyword
            } else {
                Code::Function
            }
        }
        "type" if text == "Self" => Code::Keyword,
        "type" | "constructor" | "namespace" => Code::Type,
        "string" if rest == "escape" => Code::Constant,
        "string" => Code::String,
        // One character is a string as well.
        "constant" if text.starts_with(['\'', 'b']) && text.ends_with('\'') => Code::String,
        "constant" | "number" => Code::Constant,
        "variable" if rest == "builtin" => return Some(Kind::Receiver),
        _ => return None,
    };
    Some(Kind::Known(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Some of everything.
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
        super::super::parse(source)
    }

    /// The words of a block of Rust with their kinds.
    fn kinds(code: &str) -> Vec<(&str, Option<Kind>)> {
        let lines = read(code, &mut Highlighter::new()).unwrap();
        let pieces = lines.into_iter().flatten();
        pieces
            .map(|(range, kind)| (code[range].trim(), kind))
            .collect()
    }

    fn assert_kinds(code: &str, expected: &[(&str, Option<Kind>)]) {
        let found = kinds(code);
        for wanted in expected {
            assert!(found.contains(wanted), "{wanted:?} in {found:?}");
        }
    }

    const fn known(code: Code) -> Option<Kind> {
        Some(Kind::Known(code))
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
                ("impl", known(Code::Keyword)),
                ("Pond", known(Code::Type)),
                ("// Counts the ducks that are awake.", known(Code::Comment)),
                ("pub", known(Code::Keyword)),
                ("awake", known(Code::Function)),
                ("&", known(Code::Keyword)),
                ("self", Some(Kind::Receiver)),
                ("u8", known(Code::Keyword)),
                (") ->", None),
                ("usize", known(Code::Keyword)),
                ("mut", known(Code::Keyword)),
                ("String", known(Code::Function)),
                ("=", known(Code::Keyword)),
                ("\"mal", known(Code::String)),
                ("\\n", known(Code::Constant)),
                ("into", known(Code::Function)),
                ("println!", known(Code::Support)),
                ("\"{name} is up at {hour}\"", known(Code::String)),
                ("ducks", known(Code::Function)),
                ("<", known(Code::Keyword)),
                ("22", known(Code::Constant)),
                ("count", known(Code::Function)),
            ],
        );
    }

    #[test]
    fn rarer_words_have_their_kind_too() {
        assert_kinds(
            DUCKS,
            &[
                ("derive", known(Code::Support)),
                ("serde", known(Code::Support)),
                ("goes on */", known(Code::Comment)),
                ("Happy", known(Code::Type)),
                ("None", known(Code::Type)),
                ("Self", known(Code::Keyword)),
                ("'x'", known(Code::String)),
                ("b'q'", known(Code::String)),
                ("true", known(Code::Constant)),
                ("MAX", known(Code::Constant)),
                ("size_of", known(Code::Function)),
                ("'outer", known(Code::Keyword)),
                ("?", known(Code::Keyword)),
            ],
        );
    }

    #[test]
    fn the_text_of_a_block_stays_as_it_is() {
        let theme = crate::testing::theme();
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
                .map(|line| spans(code, line, &theme, crate::font::MONO))
                .map(|line| line.iter().map(|span| span.text.as_ref()).collect())
                .collect();
            assert_eq!(drawn, code.lines().collect::<Vec<_>>());
        }
        assert!(read("", &mut Highlighter::new()).is_none());
    }

    #[test]
    fn only_blocks_of_rust_are_read_wherever_they_are() {
        let found = |source: &str| content(source).rust.0.len();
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
        // The same words in another language are not those.
        let both = content("```rust\na\n```\n\n```python\na\n```");
        let Item::CodeBlock { code, .. } = &both.parsed.items()[0] else {
            panic!("a block");
        };
        assert!(both.rust.get(Some(NAME), code).is_some());
        assert!(both.rust.get(Some("python"), code).is_none());
        assert!(both.rust.get(None, code).is_none());
    }

    #[test]
    fn another_theme_colors_the_same_pieces() {
        let content = content("```rust\nlet a = self.b(1);\n```");
        let Item::CodeBlock { code, .. } = &content.parsed.items()[0] else {
            panic!("a block");
        };
        let lines = content.rust.get(Some(NAME), code).unwrap();
        let color = |id: &str, word: &str| {
            let theme = Theme::from(&theme::scheme::find(id).unwrap());
            // Drawing only has the pieces, and nothing to read them again with.
            let spans = spans(code, &lines[0], &theme, crate::font::MONO);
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
    fn a_comment_leans_and_other_code_stands() {
        let code = "// a\nlet b;\n";
        let lines = read(code, &mut Highlighter::new()).unwrap();
        let theme = crate::testing::theme();
        let [comment, other] =
            [0, 1].map(|at| spans(code, &lines[at], &theme, crate::font::MONO)[0].font);
        let font = comment.unwrap();
        assert_eq!(font.style, iced::font::Style::Italic);
        assert_eq!(font.family, crate::font::MONO.family);
        assert_eq!(other, None);
    }

    #[test]
    #[ignore = "measures"]
    fn time_to_read() {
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
            let theme = crate::testing::theme();
            let now = Instant::now();
            let lines = blocks.get(Some(NAME), code).unwrap();
            let count: usize = lines
                .iter()
                .map(|it| spans(code, it, &theme, crate::font::MONO).len())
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
