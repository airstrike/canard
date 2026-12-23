//! Keeping text readable on whatever is behind it.

use icedcn::Color;

use super::scheme::Mode;

/// What small text needs against its background.
pub(super) const TEXT: f32 = 4.5;

/// How far apart two opaque colors are, from 1 to 21, as WCAG defines it.
pub(crate) fn ratio(a: Color, b: Color) -> f32 {
    iced::Color::from(a).relative_contrast(iced::Color::from(b))
}

/// The least contrast that `ink` has with any of `grounds`.
pub(crate) fn worst(ink: Color, grounds: &[Color]) -> f32 {
    grounds
        .iter()
        .map(|ground| ratio(ink, *ground))
        .fold(f32::INFINITY, f32::min)
}

/// `ink`, moved towards white or black only as far as it takes to read it on
/// all of `grounds`.
pub(super) fn readable(ink: Color, grounds: &[Color], mode: Mode, needed: f32) -> Color {
    const STEPS: u8 = 50;

    let end = match mode {
        Mode::Dark => Color::WHITE,
        Mode::Light => Color::BLACK,
    };
    (0..=STEPS)
        .map(|step| {
            let part = f32::from(step) / f32::from(STEPS);
            Color {
                l: ink.l + (end.l - ink.l) * part,
                // Very light and very dark colors have little room for hue.
                c: ink.c * (1.0 - part),
                ..ink
            }
        })
        .find(|color| worst(*color, grounds) >= needed)
        .unwrap_or(end)
}

/// `fill`, only as much darker as it takes to read white text on it.
pub(super) fn under_white(fill: Color) -> Color {
    readable(fill, &[Color::WHITE], Mode::Light, TEXT)
}

/// `fill`, and a color to read on it. That is the first of `inks` that can be
/// read there, or else white or black. A fill where white falls a little short
/// gets darker by as much, which looks better than black on a deep color.
pub(super) fn filled(fill: Color, inks: [Color; 2]) -> (Color, Color) {
    const NEARLY: f32 = 3.5;

    if let Some(ink) = inks.into_iter().find(|ink| ratio(*ink, fill) >= TEXT) {
        (fill, ink)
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
        for (lightness, ink) in [
            (0.95, page),
            (0.75, page),
            (0.3, text),
            (0.55, Color::WHITE),
        ] {
            let fill = oklch(lightness, 0.1, 280.0);
            let (filled, found) = filled(fill, [page, text]);
            assert_eq!(found, ink, "{lightness}");
            assert!(ratio(filled, found) >= TEXT);
            assert_eq!(filled.h, fill.h);
        }
    }
}
