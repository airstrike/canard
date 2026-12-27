//! Emoji: their sizes, finding them in a text, and the picker.

mod grid;
mod picker;

use std::borrow::Cow;
use std::sync::LazyLock;

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Paragraph as _, Text};
use iced::widget::image::{Handle, Image};
use iced::{ContentFit, Font};
use icedcn::Weight;
use unicode_segmentation::UnicodeSegmentation as _;

pub(super) use picker::WIDTH;
pub use picker::{Choice, Picker, Section, focus, picker, scroll_to_start};

use super::{Tone, View, text};
use crate::{font, theme};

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
        .into()
}

const COLOR: char = '\u{FE0F}';
const TEXT: char = '\u{FE0E}';

/// Complete sequences, sorted when the font is built.
static COVERAGE: LazyLock<Vec<&str>> = LazyLock::new(|| {
    include_str!("../../assets/fonts/canard-emoji/coverage.txt")
        .lines()
        .collect()
});

/// Pick one face for the entire emoji. Ignore presentation selectors only
/// for lookup so that the original string reaches the shaper and clipboard.
fn face(characters: &str) -> Font {
    if characters.contains(TEXT) {
        return font::UI;
    }
    let key = characters.chars().filter(|&c| c != COLOR);
    if COVERAGE
        .binary_search_by(|entry| entry.chars().cmp(key.clone()))
        .is_ok()
    {
        font::EMOJI
    } else {
        font::SYSTEM_EMOJI
    }
}

/// Whether Canard can draw this emoji. Probe the system font only for
/// sequences that the bundled font doesn't cover.
pub fn can_draw(characters: &str) -> bool {
    let font = face(characters);
    if font == font::EMOJI {
        return true;
    }
    let paragraph = shape(characters, font);
    let mut glyphs = paragraph.buffer().layout_runs().flat_map(|run| run.glyphs);
    glyphs.next().is_some_and(|glyph| glyph.glyph_id != 0) && glyphs.next().is_none()
}

/// Shape the emoji as the picker would.
fn shape(characters: &str, font: Font) -> Paragraph {
    let words = grid::words(characters, Size::Choice.pixels(), font);
    Paragraph::with_text(Text {
        content: characters,
        ..words.as_ref()
    })
}

/// The sizes at which Canard draws emoji.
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
    text::fixed(emoji.to_owned(), size.pixels(), Weight::Normal, Tone::Body)
        .font(face(emoji))
        .letter_spacing(0)
}

/// A part of a text: either an emoji, or text without any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Run<'a> {
    Emoji(&'a str, Font),
    Words(&'a str),
}

/// Keep adjacent graphemes in one span while they share the same font.
pub(crate) fn runs(text: &str) -> Vec<Run<'_>> {
    if text.is_empty() {
        return Vec::new();
    }
    let indicates_emoji = |c| matches!(c, COLOR | '\u{20E3}') || has_color(c);
    if text.is_ascii() || !text.chars().any(indicates_emoji) {
        return vec![Run::Words(text)];
    }

    let mut runs = Vec::new();
    let mut start = 0;
    let mut previous = None;
    let mut push = |range: std::ops::Range<usize>, font| {
        let part = &text[range];
        if !part.is_empty() {
            runs.push(match font {
                Some(font) => Run::Emoji(part, font),
                None => Run::Words(part),
            });
        }
    };
    for (index, grapheme) in text.grapheme_indices(true) {
        let font = grapheme
            .chars()
            .any(indicates_emoji)
            .then(|| face(grapheme))
            .filter(|&face| face != font::UI);
        if font != previous {
            push(start..index, previous);
            start = index;
            previous = font;
        }
    }
    push(start..text.len(), previous);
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
    use std::collections::{BTreeMap, HashSet};

    use iced::advanced::graphics::text::font_system;

    use super::*;
    use crate::{Widget, layout, testing};
    use Run::{Emoji, Words};

    #[test]
    fn emoji_are_told_from_words() {
        assert!(runs("").is_empty());
        for plain in [
            "no 1 # at all",
            "a ↔ b ↕ c",
            "☀ ☝ ☺ ✌",
            "© ® ™",
            "❤\u{FE0E}",
            "1\u{FE0E}\u{20E3}",
        ] {
            assert_eq!(runs(plain), [Words(plain)]);
        }
        assert_eq!(
            runs("so 😂, yes"),
            [Words("so "), Emoji("😂", font::EMOJI), Words(", yes")]
        );
    }

    #[test]
    fn adjacent_emoji_share_a_run_only_when_their_fonts_match() {
        assert_eq!(
            runs("a❤❤️❤️‍🔥👍🏽🦆‍🚀🇽🇽🦆b"),
            [
                Words("a"),
                Emoji("❤❤️❤️‍🔥👍🏽", font::EMOJI),
                Emoji("🦆‍🚀🇽🇽", font::SYSTEM_EMOJI),
                Emoji("🦆", font::EMOJI),
                Words("b")
            ]
        );
        for one in ["☝🏻", "✌🏿", "↔️", "🙂‍↔️", "👁️‍🗨️", "👩‍⚕️", "🫱🏽‍🫲🏿", "👩‍❤️‍👨", "🚶🏽‍♀️‍➡️"]
        {
            assert_eq!(runs(one), [Emoji(one, font::EMOJI)]);
        }
        // These include characters Canard can draw, but the system must
        // shape the whole sequence, even when it has no glyph for it.
        for one in ["🦆‍🚀", "👍🏽‍🔥", "🇽🇽"] {
            assert_eq!(runs(one), [Emoji(one, font::SYSTEM_EMOJI)]);
        }
    }

    /// The official Emoji 18.0 keyboard test data groups the alternate
    /// spellings of each sequence under its fully qualified form.
    fn spellings() -> BTreeMap<String, Vec<&'static str>> {
        let mut forms = BTreeMap::<String, Vec<_>>::new();
        for row in include_str!("../../tests/data/emoji-test.txt").lines() {
            if row.is_empty() || row.starts_with('#') {
                continue;
            }
            let (_, description) = row.split_once(';').unwrap();
            let (status, example) = description.split_once('#').unwrap();
            let sequence = example.split_whitespace().next().unwrap();
            let key = sequence.replace(COLOR, "");
            if matches!(status.trim(), "fully-qualified" | "component") {
                assert!(forms.insert(key, vec![sequence]).is_none());
            } else {
                forms.get_mut(&key).unwrap().push(sequence);
            }
        }
        assert_eq!(forms.len(), 3972);
        forms
    }

    fn load_fonts() {
        drop(testing::view::<()>(layout::space().boxed(), (1.0, 1.0)));
    }

    #[test]
    fn every_unicode_18_emoji_shapes_to_one_canard_glyph() {
        load_fonts();
        let id = {
            let mut fonts = font_system().write().unwrap();
            let db = fonts.raw().db();
            let face = db
                .faces()
                .find(|face| face.families.iter().any(|(name, _)| name == "Canard Emoji"));
            face.unwrap().id
        };
        let forms = spellings();
        assert_eq!(COVERAGE.len(), forms.len());
        let mut seen = HashSet::new();
        for (&entry, (key, variants)) in COVERAGE.iter().zip(forms) {
            assert_eq!(entry, key);
            assert_eq!(runs(variants[0]), [Emoji(variants[0], font::EMOJI)]);
            let mut first = None;
            for sequence in variants {
                assert_eq!(sequence.graphemes(true).count(), 1, "{sequence}");
                assert_eq!(face(sequence), font::EMOJI, "{sequence}");
                assert!(can_draw(sequence), "{sequence}");
                let paragraph = shape(sequence, face(sequence));
                let mut glyphs = paragraph.buffer().layout_runs().flat_map(|run| run.glyphs);
                let glyph = glyphs.next().expect(sequence);
                assert_eq!(glyph.font_id, id, "{sequence}");
                assert_ne!(glyph.glyph_id, 0, "{sequence}");
                assert_eq!(glyph.w, Size::Choice.pixels(), "{sequence}");
                assert!(glyphs.next().is_none(), "{sequence}");
                assert_eq!(
                    *first.get_or_insert(glyph.glyph_id),
                    glyph.glyph_id,
                    "{sequence}"
                );
            }
            assert!(seen.insert(first.unwrap()), "shared glyph for {key}");
        }
    }

    #[test]
    fn the_face_has_soft_edges_against_a_light_background() {
        let theme = crate::Theme::from(&theme::scheme::LIGHT);
        let face = glyph("🙂", Size::Large);
        let picture = testing::picture::<()>(face.into(), (48.0, 48.0), None, &theme, 1.0);
        let pixels = picture.pixels.as_chunks::<4>().0;
        // Find the four edges through the center of the 32 px face.
        // Yellow has less blue than the background, even at partial coverage.
        let rows: Vec<_> = pixels
            .as_chunks::<48>()
            .0
            .iter()
            .filter(|row| row[16][2] < 230)
            .collect();
        let middle = rows[rows.len() / 2];
        let mut across = middle.iter().filter(|pixel| pixel[2] < 230);
        let edges = [
            rows.first().unwrap()[16],
            rows.last().unwrap()[16],
            *across.next().unwrap(),
            *across.next_back().unwrap(),
        ];
        // A clipped edge ends in solid yellow. Applying alpha twice makes
        // the red channel darker than either yellow or the background.
        assert!(
            edges.iter().all(|pixel| pixel[2] > 100),
            "clipped edge {edges:?}"
        );
        assert!(
            edges.iter().all(|pixel| pixel[0] > 240),
            "dark fringe {edges:?}"
        );
    }

    #[test]
    fn the_sunlit_rim_of_the_moon_stays_bright() {
        let theme = crate::Theme::from(&theme::scheme::LIGHT);
        for scale in [1.0, 2.0] {
            for phase in ["🌒", "🌓", "🌔", "🌖", "🌗", "🌘"] {
                let moon = glyph(phase, Size::Large);
                let picture =
                    testing::picture::<()>(moon.into(), (48.0, 48.0), None, &theme, scale);
                let pixels = picture.pixels.as_chunks::<4>().0;
                // Both halves have less blue than the background. Sample the outer
                // edge facing the sun, away from where the two halves meet.
                let edges: Vec<_> = pixels
                    .chunks_exact(picture.width as usize)
                    .filter_map(|row| {
                        let mut disk = row.iter().filter(|pixel| pixel[2] < 230);
                        if matches!(phase, "🌒" | "🌓" | "🌔") {
                            disk.next_back()
                        } else {
                            disk.next()
                        }
                    })
                    .collect();
                let end = edges.len() / 4;
                let rim = &edges[end..edges.len() - end];
                // If the night side extends under the gold rim, antialiasing
                // mixes in blue and lowers the red channel.
                let red = rim.iter().map(|pixel| pixel[0]).min().unwrap();
                assert!(red > 240, "{phase} at {scale}× red {red}");
            }
        }
    }

    #[test]
    fn the_face_and_tears_keep_their_colors_at_every_size() {
        let theme = testing::theme();
        for size in [
            Size::Text,
            Size::Quick,
            Size::Choice,
            Size::Large,
            Size::Huge,
        ] {
            let face = glyph("😂", size);
            let picture = testing::picture::<()>(face.into(), (64.0, 64.0), None, &theme, 1.0);
            let pixels = picture.pixels.as_chunks::<4>().0;
            let yellow = pixels
                .iter()
                .any(|&[r, g, b, _]| r > 240 && g > 180 && b < 100);
            let blue = pixels
                .iter()
                .any(|&[r, g, b, _]| r < 100 && g > 155 && b > 220);
            assert!(yellow && blue, "{size:?}");
        }
    }

    fn glyphs(characters: &str) -> Vec<u16> {
        let paragraph = shape(characters, face(characters));
        let runs = paragraph.buffer().layout_runs();
        runs.flat_map(|run| run.glyphs.iter().map(|glyph| glyph.glyph_id))
            .collect()
    }

    #[test]
    fn an_emoji_the_system_lacks_is_not_drawn() {
        load_fonts();
        for emoji in ["\u{1F602}", "\u{2764}\u{FE0F}", "1\u{FE0F}\u{20E3}"] {
            assert!(can_draw(emoji), "{emoji}: {:?}", glyphs(emoji));
        }
        // A joined sequence that doesn't exist, an unassigned character and an
        // empty text.
        for emoji in ["\u{1F986}\u{200D}\u{1F680}", "\u{1FAFF}", ""] {
            assert!(!can_draw(emoji), "{emoji}: {:?}", glyphs(emoji));
        }
    }

    #[test]
    fn keycaps_with_or_without_a_selector_use_the_same_glyph() {
        load_fonts();
        for digit in "#*0123456789".chars() {
            let bare = format!("{digit}\u{20E3}");
            let colored = format!("{digit}\u{FE0F}\u{20E3}");
            assert_eq!(runs(&bare), [Emoji(&bare, font::EMOJI)]);
            assert_eq!(runs(&colored), [Emoji(&colored, font::EMOJI)]);
            assert_eq!(glyphs(&bare), glyphs(&colored));
        }
    }

    #[test]
    fn country_and_subdivision_flags_each_use_one_bundled_glyph() {
        load_fonts();
        let england = "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
        for flag in ["🇵🇹", england] {
            assert_eq!(runs(flag), [Emoji(flag, font::EMOJI)]);
            assert!(can_draw(flag));
            assert!(matches!(glyphs(flag).as_slice(), [id] if *id != 0));
        }
        assert_ne!(glyphs(england), glyphs("🏴"));
    }
}
