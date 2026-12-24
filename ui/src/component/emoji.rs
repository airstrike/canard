//! Emoji: their sizes, finding them in a text, and the picker.

mod grid;
mod picker;

use std::borrow::Cow;

use iced::ContentFit;
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Paragraph as _, Text};
use iced::widget::image::{Handle, Image};
use icedcn::Weight;

pub(super) use picker::WIDTH;
pub use picker::{Choice, Picker, Section, focus, picker, scroll_to_start};

use super::{Tone, View, text};
use crate::{Widget, font, theme};

/// What to draw for an emoji.
#[derive(Debug, Clone, PartialEq)]
pub enum Symbol<'a> {
    /// A Unicode emoji.
    Characters(Cow<'a, str>),
    /// A custom emoji, which is a picture.
    Picture(Handle),
    /// The name, for an emoji without a picture.
    Name(Cow<'a, str>),
}

impl<'a> Symbol<'a> {
    /// The emoji on a reaction chip. A picture is drawn higher than a Unicode
    /// emoji there, and keeps its proportions.
    pub(super) fn on_chip<Message: 'a>(self) -> View<'a, Message> {
        const HEIGHT: f32 = 20.0;
        const WIDEST: f32 = 2.0 * HEIGHT;

        match self {
            Self::Picture(picture) => {
                let shape = match &picture {
                    Handle::Rgba { width, height, .. } => *width as f32 / (*height).max(1) as f32,
                    _ => 1.0,
                };
                drawing(picture, (HEIGHT * shape).min(WIDEST), HEIGHT)
            }
            other => other.view(Size::Text),
        }
    }

    /// The emoji at this `size`.
    pub(super) fn view<Message: 'a>(self, size: Size) -> View<'a, Message> {
        match self {
            Self::Characters(characters) => glyph(&characters, size).into(),
            Self::Picture(picture) => drawing(picture, size.pixels(), size.pixels()),
            Self::Name(name) => {
                let name = format!(":{name}:");
                text::role(name, theme::TEXT_SMALL, Weight::Medium, Tone::Muted).into()
            }
        }
    }
}

/// A picture as large as fits, with its own proportions.
fn drawing<'a, Message: 'a>(picture: Handle, width: f32, height: f32) -> View<'a, Message> {
    Image::<Handle>::new(picture)
        .width(width)
        .height(height)
        .content_fit(ContentFit::Contain)
        .boxed()
        .into()
}

/// Whether the system can draw this emoji. One that is too new for its font
/// shows as several emoji, or as an empty box.
pub fn can_draw(characters: &str) -> bool {
    matches!(glyphs(characters)[..], [glyph] if glyph != 0)
}

/// The glyph ids of an emoji in its fonts. An empty box is zero.
fn glyphs(characters: &str) -> Vec<u16> {
    let words = grid::words(characters, Size::Choice.pixels(), font::EMOJI);
    let paragraph = Paragraph::with_text(Text {
        content: characters,
        ..words.as_ref()
    });
    let runs = paragraph.buffer().layout_runs();
    runs.flat_map(|run| run.glyphs.iter().map(|glyph| glyph.glyph_id))
        .collect()
}

/// The sizes to draw emoji at. The font has pictures of only a few sizes. Any
/// other size is scaled down from a larger picture, so it stays sharp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    /// In text, and on a reaction chip.
    Text = 16,
    /// In a toolbar.
    Quick = 18,
    /// In the emoji picker.
    Choice = 22,
    /// In a message that contains only emoji.
    Large = 32,
    /// On the card that shows who reacted.
    Huge = 48,
}

impl Size {
    /// The height of an emoji at this size.
    pub(crate) fn pixels(self) -> f32 {
        f32::from(self as u8)
    }
}

/// An emoji in the color emoji font. Other fonts have some emoji too, such as
/// the heart, as symbols in the color of the text.
pub(super) fn glyph(emoji: &str, size: Size) -> text::Text<'static> {
    text::role(emoji.to_owned(), size.pixels(), Weight::Normal, Tone::Body)
        .font(font::EMOJI)
        .letter_spacing(0)
}

/// A part of a text: either an emoji, or text without any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Run<'a> {
    Emoji(&'a str),
    Words(&'a str),
}

/// Split a text into emoji and the text between them.
pub(crate) fn runs(text: &str) -> Vec<Run<'_>> {
    const VARIATION: char = '\u{FE0F}';
    const JOINER: char = '\u{200D}';

    let mut runs = Vec::new();
    let mut start = 0;
    let mut was_emoji = false;
    let mut last = None;
    let mut push = |range: std::ops::Range<usize>, is_emoji: bool| {
        let part = &text[range];
        if !part.is_empty() {
            runs.push(if is_emoji {
                Run::Emoji(part)
            } else {
                Run::Words(part)
            });
        }
    };
    let mut chars = text.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        let is_asked_for = chars.peek().is_some_and(|(_, next)| *next == VARIATION);
        let goes_on = was_emoji
            && (last == Some(JOINER)
                || matches!(
                    c,
                    VARIATION | JOINER | '\u{20E3}' | '\u{E0020}'..='\u{E007F}'
                ));
        let is_emoji = goes_on || is_asked_for || has_color(c);
        if is_emoji != was_emoji {
            push(start..index, was_emoji);
            start = index;
            was_emoji = is_emoji;
        }
        last = Some(c);
    }
    push(start..text.len(), was_emoji);
    runs
}

/// Whether a character is shown as an emoji without a variation selector.
fn has_color(c: char) -> bool {
    matches!(c,
        '\u{1F004}' | '\u{1F0CF}' | '\u{1F18E}' | '\u{1F191}'..='\u{1F19A}'
        | '\u{1F1E6}'..='\u{1F1FF}' | '\u{1F201}' | '\u{1F21A}' | '\u{1F22F}'
        | '\u{1F232}'..='\u{1F236}' | '\u{1F238}'..='\u{1F23A}' | '\u{1F250}'..='\u{1F251}'
        | '\u{1F300}'..='\u{1FAFF}'
        | '\u{231A}'..='\u{231B}' | '\u{23E9}'..='\u{23EC}' | '\u{23F0}' | '\u{23F3}'
        | '\u{25FD}'..='\u{25FE}' | '\u{2614}'..='\u{2615}' | '\u{2648}'..='\u{2653}'
        | '\u{267F}' | '\u{2693}' | '\u{26A1}' | '\u{26AA}'..='\u{26AB}'
        | '\u{26BD}'..='\u{26BE}' | '\u{26C4}'..='\u{26C5}' | '\u{26CE}' | '\u{26D4}'
        | '\u{26EA}' | '\u{26F2}'..='\u{26F3}' | '\u{26F5}' | '\u{26FA}' | '\u{26FD}'
        | '\u{2705}' | '\u{270A}'..='\u{270B}' | '\u{2728}' | '\u{274C}' | '\u{274E}'
        | '\u{2753}'..='\u{2755}' | '\u{2757}' | '\u{2795}'..='\u{2797}' | '\u{27B0}'
        | '\u{27BF}' | '\u{2B1B}'..='\u{2B1C}' | '\u{2B50}' | '\u{2B55}'
        // Zulip sends the heart without a variation selector.
        | '\u{2764}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_are_told_from_words() {
        use Run::{Emoji, Words};
        assert_eq!(runs("no 1 # at all"), [Words("no 1 # at all")]);
        assert_eq!(
            runs("so \u{1F602}, yes"),
            [Words("so "), Emoji("\u{1F602}"), Words(", yes")]
        );
        // A joined sequence, a red heart, a keycap, a flag and a skin tone.
        for one in [
            "\u{1F469}\u{200D}\u{2695}\u{FE0F}",
            "\u{2764}\u{FE0F}",
            "1\u{FE0F}\u{20E3}",
            "\u{1F1F5}\u{1F1F9}",
            "\u{1F44D}\u{1F3FD}",
        ] {
            assert_eq!(runs(one), [Emoji(one)]);
        }
        assert!(runs("").is_empty());
    }

    #[test]
    fn an_emoji_the_system_lacks_is_not_drawn() {
        for emoji in ["\u{1F602}", "\u{2764}\u{FE0F}", "1\u{FE0F}\u{20E3}"] {
            assert!(can_draw(emoji), "{emoji}: {:?}", glyphs(emoji));
        }
        // A joined sequence that doesn't exist, an unassigned character and an
        // empty text.
        for emoji in ["\u{1F986}\u{200D}\u{1F680}", "\u{1FAFF}", ""] {
            assert!(!can_draw(emoji), "{emoji}: {:?}", glyphs(emoji));
        }
    }

    /// Windows shows the two letters of the country instead of a flag, so the
    /// picker leaves these flags out there.
    #[test]
    fn flags_of_countries_are_drawn_except_on_windows() {
        let flag = "\u{1F1F5}\u{1F1F9}";
        let glyphs = glyphs(flag);
        assert_eq!(can_draw(flag), !cfg!(windows), "{glyphs:?}");
        assert!(!glyphs.is_empty() && !glyphs.contains(&0), "{glyphs:?}");
    }
}
