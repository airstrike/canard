//! Choosing a theme: a tile for each.

use iced::widget::Id;
use icedcn::{Bottom, Right};

use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, column, container, glyph, row};
use crate::theme::scheme::Scheme;
use crate::{Element, Widget, icon, layout, padding, theme};

/// The side of a tile.
const TILE: f32 = 44.0;
/// Around a tile, for the ring of the one in use. Two of these part the tiles.
const MARGIN: f32 = 4.0;
/// The most tiles in a row. So many fit in the narrowest settings.
const MOST: usize = 9;

/// The tile of a theme, with its name in a hint. The one in use is `active`.
/// The tile can be found by its name, too.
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
    // In the corner with the accent.
    let colors = container(mark)
        .padding(padding::right(4).bottom(4))
        .width(TILE)
        .height(TILE)
        .align_x(Right)
        .align_y(Bottom)
        .style(theme::container::swatch(scheme));
    let tile = button::square(colors, TILE + 2.0 * MARGIN)
        // Not the accent, which is for the one in use.
        .focus_ring(2, |theme| theme.neutral.foreground)
        .style(theme::button::swatch(active))
        .on_press(on_press);
    let tile = iced::widget::container(Element::from(tile)).id(Id::new(scheme.name));
    tooltip(tile.boxed(), Side::Top, scheme.name)
}

/// Tiles in as few rows as they fit in, which are about as long as each other.
pub fn swatches<'a, Message: 'a>(tiles: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = tiles.len().div_ceil(MOST).max(1);
    let columns = tiles.len().div_ceil(rows);
    let mut tiles = tiles.into_iter();
    let rows = (0..rows).map(|_| row(tiles.by_ref().take(columns)).into());
    let rows = column(rows.collect::<Vec<View<'a, Message>>>());
    // The tiles start where the words above them do.
    container(rows).padding(-MARGIN).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use std::time::Duration;

    #[test]
    fn a_tile_keeps_its_colors_while_the_pointer_enters() {
        const SIZE: (f32, f32) = (52.0, 52.0);

        let lilac = crate::theme::scheme::find("lilac").unwrap();
        // Away from the check mark of the one in use.
        let color = |active, pointer, after| {
            let tile = swatch(&lilac, active, ());
            let after = Duration::from_millis(after);
            let shown = testing::moment(tile, SIZE, pointer, &testing::theme(), after);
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

    /// The color that shows where nothing is painted.
    fn ground() -> Vec<u8> {
        let empty = layout::space().width(48).height(48).boxed();
        let theme = testing::theme();
        testing::picture::<()>(empty, (48.0, 48.0), None, &theme, 1.0).pixels[..4].to_vec()
    }
}
