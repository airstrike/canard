//! Keeps text readable on its background.

use icedcn::Color;

use super::scheme::Mode;

/// The minimum contrast of small text with its background (WCAG AA).
pub(super) const TEXT: f32 = 4.5;

/// The contrast ratio of two opaque colors, from 1 to 21, as WCAG defines it.
pub(crate) fn ratio(a: Color, b: Color) -> f32 {
    iced::Color::from(a).relative_contrast(iced::Color::from(b))
}

/// The lowest contrast of `text` with any of `grounds`.
pub(crate) fn worst(text: Color, grounds: &[Color]) -> f32 {
    grounds
        .iter()
        .map(|ground| ratio(text, *ground))
        .fold(f32::INFINITY, f32::min)
}

/// `text`, made lighter or darker by just enough to have a contrast of `needed`
/// with all of `grounds`.
pub(super) fn readable(text: Color, grounds: &[Color], mode: Mode, needed: f32) -> Color {
    // Very light and very dark colors have little room for hue.
    shifted(text, grounds, mode, needed, |part| 1.0 - part)
}

/// [`readable`] for an icon that is recognized by its color. It keeps all of its
/// chroma at first, and only loses it on the second half of the way to white or
/// black.
pub(super) fn vivid(icon: Color, grounds: &[Color], mode: Mode, needed: f32) -> Color {
    let chroma = |part: f32| (2.0 * (1.0 - part)).min(1.0);
    shifted(icon, grounds, mode, needed, chroma)
}

/// `color`, moved towards white or black by just enough. `chroma` is how much of
/// its chroma it keeps after a `part` of the way.
fn shifted(
    color: Color,
    grounds: &[Color],
    mode: Mode,
    needed: f32,
    chroma: impl Fn(f32) -> f32,
) -> Color {
    const STEPS: u8 = 50;

    let end = match mode {
        Mode::Dark => Color::WHITE,
        Mode::Light => Color::BLACK,
    };
    (0..=STEPS)
        .map(|step| {
            let part = f32::from(step) / f32::from(STEPS);
            Color {
                l: color.l + (end.l - color.l) * part,
                c: color.c * chroma(part),
                ..color
            }
        })
        .find(|color| worst(*color, grounds) >= needed)
        .unwrap_or(end)
}

/// `fill`, darkened by just enough to make white text readable on it.
pub(super) fn under_white(fill: Color) -> Color {
    readable(fill, &[Color::WHITE], Mode::Light, TEXT)
}

/// A background color and a text color that is readable on it: the first of
/// `texts` that is, or else white or black. If white is almost readable, `fill`
/// is darkened by just enough, which looks better than black text on a deep
/// color.
pub(super) fn filled(fill: Color, texts: [Color; 2]) -> (Color, Color) {
    const NEARLY: f32 = 3.5;

    if let Some(text) = texts.into_iter().find(|text| ratio(*text, fill) >= TEXT) {
        (fill, text)
    } else if ratio(Color::WHITE, fill) >= NEARLY {
        (under_white(fill), Color::WHITE)
    } else {
        (fill, Color::BLACK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icedcn::oklch;

    #[test]
    fn text_on_a_fill_is_light_or_dark_as_it_needs() {
        let (page, text) = (oklch(0.2, 0.02, 280.0), oklch(0.9, 0.02, 280.0));
        for (lightness, expected) in [
            (0.95, page),
            (0.75, page),
            (0.3, text),
            (0.55, Color::WHITE),
        ] {
            let fill = oklch(lightness, 0.1, 280.0);
            let (filled, found) = filled(fill, [page, text]);
            assert_eq!(found, expected, "{lightness}");
            assert!(ratio(filled, found) >= TEXT);
            assert_eq!(filled.h, fill.h);
        }
    }
}
