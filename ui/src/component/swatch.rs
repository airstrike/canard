//! The tiles for choosing a theme.

use iced::widget::Id;
use icedcn::{Bottom, Right};

use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, column, container, glyph, row};
use crate::theme::scheme::Scheme;
use crate::{Element, Fill, Widget, icon, layout, theme};

/// The width and height of a tile.
const TILE: f32 = 44.0;
/// The width and height of the corner in the accent color.
const CORNER: f32 = 20.0;
/// The space around a tile, for the ring around the theme in use. The gap
/// between two tiles is twice this.
const MARGIN: f32 = 4.0;
/// The maximum number of tiles in a row. This many fit when the settings are at
/// their narrowest.
const MAX: usize = 9;

/// The tile of a theme, with its name as the tooltip. The theme in use is
/// `active`. The name is also the id of the tile's container, so that the tile
/// can be found by it.
pub fn swatch<'a, Message: Clone + 'static>(
    scheme: &Scheme,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let mark: View<'a, Message> = if active {
        glyph(icon::check()).size(14.0).tone(Tone::Inherit).into()
    } else {
        layout::space().into()
    };
    let accent = container(layout::space())
        .width(CORNER)
        .height(CORNER)
        .style(theme::container::accent(scheme));
    let accent = container(accent)
        .width(Fill)
        .height(Fill)
        .align_x(Right)
        .align_y(Bottom);
    let mark = container(mark).center(Fill);
    let colors = container(layout::stack![Element::from(accent), Element::from(mark)].boxed())
        .padding(1)
        .width(TILE)
        .height(TILE)
        .style(theme::container::swatch(scheme));
    let tile = button::square(colors, TILE + 2.0 * MARGIN)
        // The focus ring isn't in the accent color, since that marks the theme
        // in use.
        .focus_ring(2, |theme| theme.neutral.foreground)
        .style(theme::button::swatch(active))
        .on_press(on_press);
    let tile = iced::widget::container(Element::from(tile)).id(Id::new(scheme.name));
    tooltip(tile.boxed(), Side::Top, scheme.name)
}

/// Arrange tiles in as few rows as possible, with about the same number in
/// each.
pub fn swatches<'a, Message: 'a>(tiles: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = tiles.len().div_ceil(MAX).max(1);
    let columns = tiles.len().div_ceil(rows);
    let mut tiles = tiles.into_iter();
    let rows = (0..rows).map(|_| row(tiles.by_ref().take(columns)).into());
    let rows = column(rows.collect::<Vec<View<'a, Message>>>());
    // Left-align the tiles with the text above them.
    container(rows).padding(-MARGIN).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use crate::theme::scheme::Family;
    use std::time::Duration;

    const SIZE: (f32, f32) = (52.0, 52.0);

    #[test]
    fn a_tile_keeps_its_colors_while_the_pointer_enters() {
        let lilac = crate::theme::scheme::find("lilac").unwrap();
        // A pixel away from the check mark of the theme in use.
        let color = |active, pointer, after| {
            let tile = swatch(&lilac, active, ());
            let after = Duration::from_millis(after);
            let shown = testing::snapshot(tile, SIZE, pointer, &testing::theme(), after);
            let start = (12 * shown.width as usize + 24) * 4;
            shown.pixels[start..start + 4].to_vec()
        };
        for active in [false, true] {
            let still = color(active, None, 0);
            assert_ne!(still, ground(), "the tile is painted");
            for after in [0, 40, 80, 120, 400] {
                assert_eq!(
                    color(active, Some((24.0, 40.0)), after),
                    still,
                    "{after} ms"
                );
            }
        }
    }

    #[test]
    fn every_tile_shows_the_accent_in_its_corner_only() {
        let schemes = Family::ALL.into_iter().flat_map(Family::schemes);
        for (scheme, has_gradient) in schemes.flat_map(|it| [(it, false), (it, true)]) {
            let scheme = scheme.clone().with_gradient(has_gradient);
            let theme = testing::theme();
            let shown = testing::picture(swatch(&scheme, false, ()), SIZE, None, &theme, 1.0);
            let accent = iced::Color::from(scheme.primary().0).into_rgba8();
            let is_accent = |x: usize, y: usize| {
                let start = (y * shown.width as usize + x) * 4;
                let found = &shown.pixels[start..start + 3];
                (0..3).all(|part| found[part].abs_diff(accent[part]) <= 3)
            };
            assert!(is_accent(43, 43), "{}", scheme.name);
            assert!(!is_accent(35, 35), "{}", scheme.name);
        }
    }

    /// The color of the background behind the tile.
    fn ground() -> Vec<u8> {
        let empty = layout::space().width(48).height(48).boxed();
        let theme = testing::theme();
        testing::picture::<()>(empty, (48.0, 48.0), None, &theme, 1.0).pixels[..4].to_vec()
    }
}
