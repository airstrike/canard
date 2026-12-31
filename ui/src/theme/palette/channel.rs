//! The colors that show which channel something belongs to. They come from the
//! color that the user picked for the channel, given as red, green and blue.

use icedcn::{Color, Theme};

use super::hover;
use crate::theme::scheme::Mode;
use crate::theme::{backdrop, button, contrast};

/// The minimum contrast of an icon with its background (WCAG AA).
const ICON: f32 = 3.0;

/// The color of a channel's icon: the one that the user picked, made lighter or
/// darker by just enough to be seen. The icon can be on a row of the sidebar, on
/// a page or in the quick switcher.
pub(crate) fn icon(theme: &Theme, color: [u8; 3]) -> Color {
    let hover = hover(theme);
    let selected = theme.sidebar.accent.base;
    let [top, bottom] = backdrop::sidebar_ends(theme);
    let [start, end] = backdrop::page_ends(theme);
    let popover = theme.popover.base;
    let grounds = [
        top,
        bottom,
        hover.over(top),
        hover.over(bottom),
        selected.over(top),
        selected.over(bottom),
        start,
        end,
        hover.over(start),
        hover.over(end),
        popover,
        button::section_fill(theme).over(popover),
    ];
    contrast::readable(picked(color), &grounds, mode(theme), ICON)
}

/// The colors of a button in Feed that is filled with the color of a channel.
/// The topic on it keeps its normal color.
pub(crate) struct Fill {
    pub(crate) rest: Color,
    pub(crate) hovered: Color,
    pub(crate) pressed: Color,
    /// The icon of the channel. It is the same for all three backgrounds.
    pub(crate) icon: Color,
    /// The name of the channel, and the arrow after it.
    pub(crate) name: Color,
}

impl Fill {
    /// The same opacities for every channel: 13% at rest, 16% hovered and 24%
    /// pressed. All three are lower, in the same proportion, if the topic would
    /// be hard to read, or if the icon could only be seen without its color.
    pub(crate) fn new(theme: &Theme, color: [u8; 3]) -> Self {
        /// The parts of the opacities to try. With the last one, the fill has 8%
        /// at rest, which can still be seen.
        const PARTS: [f32; 5] = [1.0, 0.9, 0.8, 0.7, WEAKEST];
        const WEAKEST: f32 = 0.6;
        /// How much of its chroma the icon has to keep.
        const KEPT: f32 = 0.75;
        /// A color with less chroma is a gray, which has no color to lose.
        const GRAY: f32 = 0.02;

        let color = picked(color);
        let fill = PARTS.into_iter().find_map(|part| {
            let fill = Self::with_part(theme, color, part);
            let topic = contrast::worst(theme.sidebar.foreground, &fill.grounds(theme));
            let is_colored = color.c < GRAY || fill.icon.c >= color.c * KEPT;
            (topic >= contrast::TEXT && is_colored).then_some(fill)
        });
        fill.unwrap_or_else(|| Self::with_part(theme, color, WEAKEST))
    }

    /// The fill with a `part` of its normal opacities.
    fn with_part(theme: &Theme, color: Color, part: f32) -> Self {
        const REST: f32 = 0.13;
        const HOVERED: f32 = 0.16;
        const PRESSED: f32 = 0.24;

        // With the same lightness and a similar chroma, no channel stands out
        // more than another, and a pale color doesn't look gray.
        let tint = Color {
            l: 0.6,
            c: (color.c * 1.6).min(0.14),
            ..color
        };
        let mut fill = Self {
            rest: tint.alpha(REST * part),
            hovered: tint.alpha(HOVERED * part),
            pressed: tint.alpha(PRESSED * part),
            icon: color,
            name: theme.muted.foreground,
        };
        let mode = mode(theme);
        fill.icon = contrast::vivid(fill.icon, &fill.grounds(theme), mode, ICON);
        fill.name = contrast::readable(fill.name, &fill.plain(theme), mode, contrast::TEXT);
        fill
    }

    /// The three backgrounds, on the page.
    fn plain(&self, theme: &Theme) -> [Color; 6] {
        let [start, end] = backdrop::page_ends(theme);
        [
            self.rest.over(start),
            self.rest.over(end),
            self.hovered.over(start),
            self.hovered.over(end),
            self.pressed.over(start),
            self.pressed.over(end),
        ]
    }

    /// The same, and those of the channel and the topic under the pointer.
    fn grounds(&self, theme: &Theme) -> [Color; 12] {
        /// The strongest highlight of a part of the button, when it is pressed.
        const PART: f32 = 0.09;

        let plain = self.plain(theme);
        let part = theme.neutral.foreground.alpha(PART);
        std::array::from_fn(|at| match plain.get(at) {
            Some(ground) => *ground,
            None => part.over(plain[at - plain.len()]),
        })
    }
}

/// The color that the user picked.
fn picked([red, green, blue]: [u8; 3]) -> Color {
    Color::from_srgb(iced::Color::from_rgb8(red, green, blue))
}

fn mode(theme: &Theme) -> Mode {
    if theme.neutral.is_dark {
        Mode::Dark
    } else {
        Mode::Light
    }
}
