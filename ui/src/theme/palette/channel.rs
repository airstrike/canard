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
    /// pressed.
    pub(crate) fn new(theme: &Theme, color: [u8; 3]) -> Self {
        const OPACITIES: [f32; 3] = [0.13, 0.16, 0.24];
        /// The strongest highlight of the channel or the topic, when pressed.
        const HIGHLIGHT: f32 = 0.09;

        let color = picked(color);
        // With the same lightness and a similar chroma, no channel stands out
        // more than another, and a pale color doesn't look gray.
        let tint = Color {
            l: 0.6,
            c: (color.c * 1.6).min(0.14),
            ..color
        };
        let fills = OPACITIES.map(|opacity| tint.alpha(opacity));
        let highlight = theme.neutral.foreground.alpha(HIGHLIGHT);
        let plain = backdrop::page_ends(theme).map(|page| fills.map(|fill| fill.over(page)));
        let highlighted = plain.map(|grounds| grounds.map(|ground| highlight.over(ground)));
        let all = [plain, highlighted];
        let mode = mode(theme);

        // The icon is recognized by its color, so it keeps all of its chroma on
        // the first half of the way to white or black.
        let chroma = |part: f32| (2.0 * (1.0 - part)).min(1.0);
        let icon = contrast::shifted(color, all.as_flattened().as_flattened(), mode, ICON, chroma);
        let name = theme.muted.foreground;
        let [rest, hovered, pressed] = fills;
        Self {
            rest,
            hovered,
            pressed,
            icon,
            name: contrast::readable(name, plain.as_flattened(), mode, contrast::TEXT),
        }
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
