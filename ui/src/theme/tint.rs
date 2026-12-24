//! The colors that the user picks for a custom theme.

use icedcn::{Color, oklch};

use super::scheme::{Mode, Part};

/// A color as a hue, a strength and a lightness, which the user can change one
/// at a time. A gray keeps its hue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint {
    /// In degrees, from 0 to 360.
    hue: f32,
    /// From 0 (gray) to 1, the maximum at this hue and lightness.
    strength: f32,
    /// From 0 (black) to 1 (white).
    lightness: f32,
}

impl Tint {
    /// A color with a hue in degrees, and a strength and a lightness from 0 to
    /// 1. Values outside of 0 to 1 are clamped.
    pub const fn new(hue: f32, strength: f32, lightness: f32) -> Self {
        let hue = match hue {
            // 360 stays 360, so a slider at its end doesn't jump to its start.
            0.0..=360.0 => hue,
            _ => (hue % 360.0 + 360.0) % 360.0,
        };
        Self {
            hue,
            strength: strength.clamp(0.0, 1.0),
            lightness: lightness.clamp(0.0, 1.0),
        }
    }

    /// The hue in degrees.
    pub const fn hue(self) -> f32 {
        self.hue
    }

    /// From 0 (gray) to 1, the maximum at this hue and lightness.
    pub const fn strength(self) -> f32 {
        self.strength
    }

    /// From 0 (black) to 1 (white).
    pub const fn lightness(self) -> f32 {
        self.lightness
    }

    /// The same color with another hue.
    pub const fn with_hue(self, hue: f32) -> Self {
        Self::new(hue, self.strength, self.lightness)
    }

    /// The same color, stronger or weaker.
    pub const fn with_strength(self, strength: f32) -> Self {
        Self::new(self.hue, strength, self.lightness)
    }

    /// The same color, lighter or darker.
    pub const fn with_lightness(self, lightness: f32) -> Self {
        Self::new(self.hue, self.strength, lightness)
    }

    /// A color with the usual lightness for a part of a theme. `strength` is
    /// relative to the usual strength of that part.
    pub fn fitting(part: Part, mode: Mode, hue: f32, strength: f32) -> Self {
        let (lightness, chroma) = match (part, mode) {
            (Part::First, Mode::Light) => (0.93, 0.08),
            (Part::First, Mode::Dark) => (0.25, 0.12),
            (Part::Second, Mode::Light) => (0.89, 0.08),
            (Part::Second, Mode::Dark) => (0.35, 0.12),
            _ => (0.57, 0.21),
        };
        let strongest = strongest(lightness, hue);
        Self::new(hue, strength * chroma / strongest, lightness)
    }

    /// The closest tint to an opaque color.
    pub(crate) fn of(color: Color) -> Self {
        let strength = color.c / strongest(color.l, color.h);
        Self::new(color.h, strength, color.l)
    }

    /// Parse a color of three or six hexadecimal digits, with or without a `#`.
    /// A gray keeps the hue of `self`.
    pub fn with_hex(self, text: &str) -> Option<Self> {
        let digits = text.trim();
        let digits = digits.strip_prefix('#').unwrap_or(digits);
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let digits: String = match digits.len() {
            3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
            6 => digits.to_owned(),
            _ => return None,
        };
        let number = u32::from_str_radix(&digits, 16).ok()?;
        let [_, red, green, blue] = number.to_be_bytes();
        let color = Color::from_srgb(iced::Color::from_rgb8(red, green, blue));
        if color.c < 0.001 {
            return Some(Self::new(self.hue, 0.0, color.l));
        }
        Some(Self::of(color))
    }

    /// The color as `#rrggbb`.
    pub fn hex(self) -> String {
        let [red, green, blue, _] = iced::Color::from(self.color()).into_rgba8();
        format!("#{red:02x}{green:02x}{blue:02x}")
    }

    /// The color to draw with.
    pub(crate) fn color(self) -> Color {
        let Self {
            hue,
            strength,
            lightness,
        } = self;
        let hue = hue.rem_euclid(360.0);
        oklch(lightness, strength * strongest(lightness, hue), hue)
    }

    /// A suggested accent for a window color.
    pub fn accent_of(window: Self, mode: Mode) -> Self {
        /// How far the hue of the accent is from the window's, in degrees.
        const TURN: f32 = 12.0;

        Self::fitting(Part::Accent, mode, window.hue + TURN, 0.9)
    }

    /// A suggested second color for a gradient with this one.
    pub(super) fn neighbor(self) -> Self {
        const TURN: f32 = 65.0;

        // Towards the middle lightness, where the hue is easier to see.
        let step = if self.lightness > 0.5 { -0.06 } else { 0.1 };
        self.with_hue(self.hue + TURN)
            .with_lightness(self.lightness + step)
    }
}

/// The maximum chroma that sRGB can show at a lightness and a hue.
fn strongest(lightness: f32, hue: f32) -> f32 {
    /// More than any color in sRGB has.
    const MOST: f32 = 0.4;
    const STEPS: u8 = 16;

    let shows = |chroma: f32| {
        let color = oklch(lightness, chroma, hue);
        // A color outside of sRGB is clipped, so converting it back gives
        // another color.
        let shown = Color::from_srgb(iced::Color::from(color));
        (shown.c - chroma).abs() < 0.002 && (shown.l - lightness).abs() < 0.002
    };
    let (mut low, mut high) = (0.0, MOST);
    for _ in 0..STEPS {
        let middle = (low + high) / 2.0;
        if shows(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    // Black and white have no chroma, and nothing may be divided by zero.
    low.max(0.001)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: Tint = Tint::new(200.0, 0.5, 0.5);

    #[test]
    fn a_written_color_comes_back_as_it_was() {
        let steps = [0_u8, 14, 38, 93, 128, 200, 255];
        let colors = steps
            .iter()
            .flat_map(|red| steps.iter().map(move |green| (*red, *green)))
            .flat_map(|(red, green)| steps.iter().map(move |blue| (red, green, *blue)));
        for (red, green, blue) in colors {
            let hex = format!("#{red:02x}{green:02x}{blue:02x}");
            assert_eq!(ANY.with_hex(&hex).unwrap().hex(), hex);
        }
    }

    #[test]
    fn a_color_can_be_written_in_several_ways() {
        for text in ["#1E475D", "1e475d", "  #1e475d\n"] {
            assert_eq!(ANY.with_hex(text).unwrap().hex(), "#1e475d", "{text}");
        }
        assert_eq!(ANY.with_hex("#abc").unwrap().hex(), "#aabbcc");
        for text in [
            "",
            "#",
            "#12",
            "12345",
            "#1234567",
            "#gggggg",
            "+12345",
            "\u{1F980}",
        ] {
            assert_eq!(ANY.with_hex(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_beyond_a_color_become_the_closest_that_are_one() {
        assert_eq!(Tint::new(-90.0, 1.5, -1.0), Tint::new(270.0, 1.0, 0.0));
        assert_eq!(ANY.with_hue(360.0).hue(), 360.0);
        assert_eq!(ANY.with_hue(765.0).hue(), 45.0);
        assert_eq!(ANY.with_strength(7.0).strength(), 1.0);
        assert_eq!(ANY.with_lightness(2.0).lightness(), 1.0);
    }

    #[test]
    fn a_gray_keeps_the_hue_it_had() {
        let gray = ANY.with_hex("#808080").unwrap();
        assert_eq!((gray.hue, gray.strength), (200.0, 0.0));
    }
}
