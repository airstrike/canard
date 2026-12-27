//! Blood uses the colors of Hemoglobin 0.4.2 for VS Code. See `licenses/Themes.txt`.

use super::colors::{Colors, rgb};
use crate::theme::code::{self, Swatches};

pub(super) fn dark() -> Colors {
    let theme = code::find("blood").expect("Blood has a code theme");
    let accent = rgb(0xdc1f3a);
    Colors {
        sidebar: rgb(0x0f0f0f),
        page: theme.background(),
        card: rgb(0x161616),
        popover: rgb(0x161616),
        text: theme.text(),
        muted: rgb(0xa2a2a2),
        accent,
        selection: Some(accent.alpha(89.0 / 255.0)),
        link: rgb(0xf4475f),
        focus: accent,
        success: rgb(0x9db07b),
        warning: rgb(0xd1bc8c),
        danger: rgb(0xf4475f),
        code: rgb(0x161616),
        swatches: Swatches::Published(theme),
    }
}
