//! The color of a channel.

use serde::{Deserialize, Deserializer, Serialize};

/// The color that the signed-in user picked for a channel in Zulip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub struct Color([u8; 3]);

impl Color {
    /// Parse `#rgb` or `#rrggbb`, which are the two forms that Zulip accepts.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let number = u32::from_str_radix(digits, 16).ok()?;
        let [_, red, green, blue] = match digits.len() {
            // Each digit stands for two of the same: `#fa0` is `#ffaa00`.
            3 => [0, number >> 8, number >> 4 & 0xf, number & 0xf].map(|digit| digit as u8 * 0x11),
            6 => number.to_be_bytes(),
            _ => return None,
        };
        Some(Self([red, green, blue]))
    }

    /// Red, green and blue.
    pub fn rgb(self) -> [u8; 3] {
        self.0
    }
}

impl From<Color> for String {
    fn from(Color([red, green, blue]): Color) -> Self {
        format!("#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Read the color of a channel from the cache. A value that isn't a color
/// becomes `None`, so the rest of the cache still loads.
pub(super) fn lenient<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Color>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    Ok(text.and_then(|text| Color::from_hex(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_forms_that_zulip_accepts_are_colors() {
        for (text, rgb) in [
            ("#76ce90", Some([0x76, 0xce, 0x90])),
            ("#C2C2C2", Some([0xc2, 0xc2, 0xc2])),
            ("#fa0", Some([0xff, 0xaa, 0x00])),
            ("76ce90", None),
            ("#76ce9", None),
            ("#+6ce90", None),
            ("#", None),
            ("", None),
            ("teal", None),
        ] {
            assert_eq!(Color::from_hex(text).map(Color::rgb), rgb, "{text}");
        }
    }
}
