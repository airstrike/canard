//! The themes of icedcn: gray, with a main action that is nearly black or
//! nearly white.
//!
//! The colors are those of its theme for VS Code. The orange, and the raised
//! surfaces of the dark ones, are from its theme for the terminal.

use icedcn::{Color, Design};

use super::colors::{Colors, rgb};
use crate::theme::code::Swatches;

pub(super) fn light() -> Colors {
    let design = Design::light();
    Colors {
        sidebar: rgb(0xededed),
        page: Color::WHITE,
        card: rgb(0xf7f7f7),
        popover: Color::WHITE,
        text: rgb(0x0a0a0a),
        muted: rgb(0x737373),
        accent: rgb(0x171717),
        selection: None,
        link: rgb(0x528fd3),
        focus: rgb(0xa1a1a1),
        success: design.success.base,
        warning: rgb(0xaf6f3c),
        danger: design.destructive.base,
        code: rgb(0xededed).alpha(0.6),
        swatches: Swatches::Plain {
            parts: [0x7b8188, 0x4e77a7, 0x000000, 0x027334, 0xba6b2f, 0x737373].map(rgb),
            macros: None,
            receiver: Some(rgb(0xfc7785)),
        },
    }
}

pub(super) fn dark() -> Colors {
    let design = Design::dark();
    Colors {
        sidebar: rgb(0x0a0a0a),
        page: rgb(0x161616),
        card: rgb(0x222222),
        popover: rgb(0x1f1f1f),
        text: rgb(0xfafafa),
        muted: rgb(0xa1a1a1),
        accent: rgb(0xe5e5e5),
        selection: None,
        link: rgb(0x79b8ff),
        focus: rgb(0x737373),
        success: design.success.base,
        warning: rgb(0xf3af7a),
        danger: design.destructive.base,
        code: rgb(0x0a0a0a).alpha(0.6),
        swatches: Swatches::Plain {
            parts: [0xb8bfc6, 0x9ecbff, 0xffffff, 0x85e89d, 0xffab70, 0xa1a1a1].map(rgb),
            macros: None,
            receiver: Some(rgb(0xf97583)),
        },
    }
}

/// The colors of icedcn's own components, with a darker page than [`dark`].
pub(super) fn darker() -> Colors {
    let design = Design::dark();
    Colors {
        sidebar: design.sidebar.background,
        code: design.sidebar.background.alpha(0.6),
        page: design.neutral.base,
        card: design.card.base,
        popover: design.popover.base,
        ..dark()
    }
}
