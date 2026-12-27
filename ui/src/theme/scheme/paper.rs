//! Ink on paper, by day and by lamplight. By Andy Terra, modified from Paper by
//! Yorick Peterse.
//!
//! Five colors of the light one are those of Paper by Yorick Peterse,
//! <https://github.com/yorickpeterse/vim-paper>, which is under the Mozilla
//! Public License 2.0: the background, green, red, orange and purple. Only the
//! values of the colors were taken, no code. See `licenses/Themes.txt`.

use super::colors::{Colors, rgb};
use crate::theme::code::Swatches;

pub(super) fn light() -> Colors {
    Colors {
        sidebar: rgb(0xe9e3d2),
        page: rgb(0xf2eede),
        card: rgb(0xf7f3e3),
        popover: rgb(0xf7f3e3),
        text: rgb(0x2b2620),
        muted: rgb(0x6e6450),
        accent: rgb(0xb5651d),
        selection: None,
        link: rgb(0x1e5fa8),
        focus: rgb(0xb5651d),
        success: rgb(0x216609),
        warning: rgb(0xc2850c),
        danger: rgb(0xcc3e28),
        // Grays that lean toward sepia as little as those of icedcn lean toward
        // blue.
        code: rgb(0xebe7da),
        swatches: Swatches::Plain {
            parts: [0x5a5751, 0x1e5fa8, 0x2b2620, 0x216609, 0xa55000, 0x6a6760].map(rgb),
            macros: Some(rgb(0x5c21a5)),
            receiver: Some(rgb(0xcc3e28)),
        },
    }
}

pub(super) fn dark() -> Colors {
    Colors {
        sidebar: rgb(0x181713),
        page: rgb(0x1f1e1a),
        card: rgb(0x26231d),
        popover: rgb(0x2a2722),
        text: rgb(0xe3d8bf),
        muted: rgb(0x9a917c),
        accent: rgb(0xd98a3d),
        selection: None,
        link: rgb(0x79a7ad),
        focus: rgb(0xd98a3d),
        success: rgb(0x5fae45),
        warning: rgb(0xd6a132),
        danger: rgb(0xe0593f),
        code: rgb(0x181713).alpha(0.6),
        swatches: Swatches::Plain {
            parts: [0xb07396, 0x79a7ad, 0xd6a132, 0xa3b35f, 0xe0593f, 0x9a917c].map(rgb),
            macros: None,
            receiver: Some(rgb(0xe0593f)),
        },
    }
}
