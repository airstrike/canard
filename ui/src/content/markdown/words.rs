//! Code as words of a [`Kind`], whichever highlighter read it.

use std::ops::Range;

use iced::Font;
use iced::advanced::text::Span;
use iced::font::Style;
use iced::widget::markdown::Uri;
use iced::widget::span;

use crate::theme::code::{Inks, Kind};

/// A word in the colors of a theme. Only comments lean.
pub(super) fn word<'a>(
    text: impl Into<std::borrow::Cow<'a, str>>,
    kind: Kind,
    inks: &Inks,
    font: Font,
) -> Span<'a, Uri> {
    let style = Style::Italic;
    span(text.into())
        .color_maybe(inks.get(kind))
        .font_maybe((kind == Kind::Comment).then_some(Font { style, ..font }))
}

/// The marks around a string set apart from it, and so what an escape starts
/// with. `range` is where the `text` is.
pub(super) fn split(text: &str, range: Range<usize>, kind: Kind) -> Vec<(Range<usize>, Kind)> {
    const MARKS: [char; 3] = ['"', '\'', '`'];

    let Range { start, end } = range;
    let parts = match kind {
        Kind::Escape if text.starts_with('\\') => {
            vec![(start..start + 1, Kind::Backslash), (start + 1..end, kind)]
        }
        Kind::String => {
            let from = start + usize::from(text.starts_with(MARKS));
            let to = end - usize::from(text.ends_with(MARKS));
            vec![
                (start..from, Kind::Quote),
                (from..to.max(from), kind),
                (to.max(from)..end, Kind::Quote),
            ]
        }
        _ => vec![(range, kind)],
    };
    parts.into_iter().filter(|(it, _)| !it.is_empty()).collect()
}

/// Whether an operator compares, or combines what was compared.
pub(super) fn compares(text: &str) -> bool {
    matches!(
        text,
        "<" | ">" | "<=" | ">=" | "==" | "!=" | "===" | "!==" | "&&" | "||" | "!"
    )
}
