//! Highlights code in all languages except Rust with the highlighter of iced.
//! It has fewer kinds of words than icedcn's, so some kinds are derived from
//! the words themselves.

use iced::advanced::text::Span;
use iced::widget::markdown::Uri;
use iced::widget::text::highlighter;
use iced::{Code, Font};

use super::words;
use crate::Theme;
use crate::theme::code::{Kind, Palette};

const CODES: [Code; 12] = [
    Code::Comment,
    Code::String,
    Code::Keyword,
    Code::Constant,
    Code::Function,
    Code::Type,
    Code::Variable,
    Code::Support,
    Code::Punctuation,
    Code::Path,
    Code::Invalid,
    Code::Other,
];

/// Store the class of a word in its color. iced passes on nothing but the color
/// of a word, so the red channel holds the index of the class in `CODES`, and
/// [`spans`] reads it back.
pub(super) fn mark(code: Code, _theme: &Theme) -> highlighter::Style {
    let place = CODES.iter().position(|it| *it == code);
    let number = place.and_then(|it| u8::try_from(it).ok());
    highlighter::Style {
        color: number.map(|it| iced::Color::from_rgb8(it, 0, 0)),
        style: None,
    }
}

fn marked(span: &Span<'static, Uri>) -> Code {
    let number = span.color.map(|color| usize::from(color.into_rgba8()[0]));
    let code = number.and_then(|it| CODES.get(it));
    code.copied().unwrap_or(Code::Other)
}

/// The spans of a line whose words were [marked](mark), in the colors of a
/// theme.
pub(super) fn spans(
    line: &[Span<'static, Uri>],
    palette: &Palette,
    font: Font,
) -> Vec<Span<'static, Uri>> {
    let mut drawn = Vec::with_capacity(line.len());
    for (place, span) in line.iter().enumerate() {
        let text = span.text.as_ref();
        let next = line.get(place + 1).map(|it| (marked(it), it.text.as_ref()));
        let kind = kind(marked(span), text, next);
        for (range, kind) in words::split(text, 0..text.len(), kind) {
            drawn.push(words::word(text[range].to_owned(), kind, palette, font));
        }
    }
    drawn
}

/// The kind of a word, by the class that iced gives it and by the next word.
fn kind(code: Code, text: &str, next: Option<(Code, &str)>) -> Kind {
    let word = text.trim();
    match code {
        Code::Comment => Kind::Comment,
        Code::String => Kind::String,
        Code::Keyword => keyword(word),
        Code::Constant => constant(word),
        Code::Function => Kind::Function,
        // Macros, types and functions that are built into a language.
        Code::Support if word.ends_with('!') => Kind::Macro,
        Code::Support if is_primitive(word) || word.starts_with(char::is_uppercase) => {
            Kind::Library
        }
        Code::Support => Kind::Function,
        Code::Type => Kind::Type,
        Code::Path => Kind::Namespace,
        Code::Variable if matches!(word, "self" | "this") => Kind::This,
        Code::Variable => Kind::Variable,
        Code::Punctuation => {
            let is_in_number = next.is_some_and(|(code, text)| {
                code == Code::Constant && text.starts_with(|it: char| it.is_ascii_hexdigit())
            });
            match word {
                "." | "0x" | "0X" | "0b" | "0B" | "0o" | "0O" if is_in_number => Kind::Radix,
                "," | ";" | ":" | "." => Kind::Separator,
                "->" | "=>" => Kind::Arrow,
                _ => Kind::Punctuation,
            }
        }
        Code::Invalid => Kind::Invalid,
        Code::Other => Kind::Plain,
    }
}

fn keyword(word: &str) -> Kind {
    match word {
        "if" | "else" | "elif" | "for" | "while" | "do" | "done" | "then" | "fi" | "return"
        | "break" | "continue" | "match" | "switch" | "case" | "default" | "try" | "except"
        | "finally" | "catch" | "throw" | "raise" | "with" | "yield" | "await" | "in"
        | "import" | "from" | "export" | "as" | "#include" => Kind::Control,
        "let" | "const" | "var" | "class" | "interface" | "struct" | "enum" | "type" | "def"
        | "function" | "lambda" | "fn" | "func" => Kind::Storage,
        "public" | "private" | "protected" | "readonly" | "static" | "abstract" | "async"
        | "extends" | "implements" => Kind::Pub,
        _ if is_primitive(word) => Kind::Primitive,
        _ if words::compares(word) => Kind::Comparison,
        _ if word.contains(|it: char| it.is_alphanumeric()) => Kind::Keyword,
        _ => Kind::Operator,
    }
}

fn constant(word: &str) -> Kind {
    match word {
        "true" | "false" | "null" | "undefined" | "nil" | "True" | "False" | "None" | "NULL" => {
            Kind::Boolean
        }
        _ if word.starts_with(['\\', '%']) => Kind::Escape,
        _ if word.starts_with(|it: char| it.is_ascii_digit() || matches!(it, '-' | '+' | '.')) => {
            Kind::Number
        }
        _ => Kind::Constant,
    }
}

/// Whether this is the name of a primitive type.
fn is_primitive(word: &str) -> bool {
    matches!(
        word,
        "bool"
            | "boolean"
            | "string"
            | "str"
            | "number"
            | "int"
            | "float"
            | "double"
            | "char"
            | "long"
            | "short"
            | "unsigned"
            | "void"
            | "any"
            | "object"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::markdown::{Content, Item};

    /// The words of some code, with their kinds.
    fn kinds(language: &str, code: &str) -> Vec<(String, Kind)> {
        let content = Content::parse(&format!("```{language}\n{code}\n```"));
        let Item::CodeBlock { lines, .. } = &content.items()[0] else {
            panic!("a block");
        };
        let theme = crate::testing::theme();
        let mut found = Vec::new();
        for line in lines {
            let line = line.spans(super::super::settings(&theme), &theme, &mark);
            for (place, span) in line.iter().enumerate() {
                let next = line.get(place + 1).map(|it| (marked(it), it.text.as_ref()));
                let kind = kind(marked(span), &span.text, next);
                found.push((span.text.trim().to_owned(), kind));
            }
        }
        found
    }

    fn assert_kinds(language: &str, code: &str, expected: &[(&str, Kind)]) {
        let found = kinds(language, code);
        for (word, kind) in expected {
            let is_there = found.contains(&((*word).to_owned(), *kind));
            assert!(is_there, "{word} is {kind:?} in {found:?}");
        }
    }

    #[test]
    fn every_class_of_iced_is_read_from_its_mark() {
        let theme = crate::testing::theme();
        for code in CODES {
            let style = mark(code, &theme);
            let span = iced::widget::span("a").color_maybe(style.color);
            assert_eq!(marked(&span), code);
        }
    }

    #[test]
    fn python_has_the_kinds_that_fit() {
        assert_kinds(
            "python",
            "class Duck(Bird):\n    async def quack(self, loud: bool = True) -> str:\n        # a\n        return f\"{len(word)}\\n\" if 3.5 >= 0x1F else self.name(None)\nraise ValueError(1)",
            &[
                ("class", Kind::Storage),
                ("Duck", Kind::Type),
                ("async", Kind::Pub),
                ("def", Kind::Storage),
                ("quack", Kind::Function),
                ("self", Kind::This),
                ("loud", Kind::Variable),
                (":", Kind::Separator),
                ("bool", Kind::Library),
                ("=", Kind::Operator),
                ("True", Kind::Boolean),
                ("->", Kind::Arrow),
                ("return", Kind::Control),
                ("len", Kind::Function),
                ("\\n", Kind::Escape),
                ("3", Kind::Number),
                (".", Kind::Radix),
                (">=", Kind::Comparison),
                ("0x", Kind::Radix),
                ("1F", Kind::Number),
                (".", Kind::Separator),
                ("None", Kind::Boolean),
                ("ValueError", Kind::Library),
                ("(", Kind::Punctuation),
            ],
        );
    }

    #[test]
    fn typescript_and_json_have_the_kinds_that_fit() {
        assert_kinds(
            "ts",
            "export class Pond implements Water {\n  private ducks: Map<string, number> = new Map();\n  awake(hour = 6) { return this.ducks && hour < 3 ? 'a' : null; }\n}",
            &[
                ("export", Kind::Control),
                ("class", Kind::Storage),
                ("Water", Kind::Type),
                ("private", Kind::Pub),
                (":", Kind::Operator),
                ("string", Kind::Library),
                ("new", Kind::Keyword),
                ("this", Kind::This),
                ("&&", Kind::Comparison),
                ("null", Kind::Boolean),
                (";", Kind::Separator),
            ],
        );
        assert_kinds(
            "json",
            "{ \"a\": [1, -2.5e3, true] }",
            &[
                ("a", Kind::String),
                (":", Kind::Separator),
                ("[", Kind::Punctuation),
                ("-2", Kind::Number),
                (".", Kind::Radix),
                ("5e3", Kind::Number),
                ("true", Kind::Boolean),
            ],
        );
    }

    #[test]
    fn the_text_of_a_line_stays_as_it_is() {
        let palette = crate::testing::palette();
        for text in ["", "'", "\"\"", "a 'b' `c`", "\\", "\\n", "é'"] {
            for code in CODES {
                let style = mark(code, &crate::testing::theme());
                let line = [iced::widget::span(text.to_owned()).color_maybe(style.color)];
                let drawn = spans(&line, &palette, crate::font::MONO);
                let words: String = drawn.iter().map(|it| it.text.as_ref()).collect();
                assert_eq!(words, text);
            }
        }
    }
}
