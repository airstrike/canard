//! Helpers for the words of highlighted code, used with both highlighters.

use std::ops::Range;

use iced::Font;
use iced::advanced::text::Span;
use iced::font::Style;
use iced::widget::markdown::Uri;
use iced::widget::span;

use crate::theme::code::{Kind, Palette};

/// A word of code in the colors of a theme. Only comments are italic.
pub(super) fn word<'a>(
    text: impl Into<std::borrow::Cow<'a, str>>,
    kind: Kind,
    palette: &Palette,
    font: Font,
) -> Span<'a, Uri> {
    let style = Style::Italic;
    span(text.into())
        .color_maybe(palette.get(kind))
        .font_maybe((kind == Kind::Comment).then_some(Font { style, ..font }))
}

/// Split the quotation marks from a string, and the backslash from an escape
/// sequence. `range` is the position of `text` in the code.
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

/// Whether this is a comparison or a logical operator.
pub(super) fn compares(text: &str) -> bool {
    matches!(
        text,
        "<" | ">" | "<=" | ">=" | "==" | "!=" | "===" | "!==" | "&&" | "||" | "!"
    )
}
