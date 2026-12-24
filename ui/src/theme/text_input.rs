//! Styles of text fields with one line.

use icedcn::Color;
use icedcn::core::Border;
use icedcn::theme::text_input::{Status, Style};

use crate::{Theme, theme};

/// The title of a new post. It is transparent, since the card around it has the
/// background and the border.
pub fn title(theme: &Theme, status: Status) -> Style {
    Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        ..field(theme, status)
    }
}

/// A field of a form.
pub fn field(theme: &Theme, status: Status) -> Style {
    let edge = match status {
        Status::Focused { .. } => theme.neutral.ring,
        Status::Hovered => theme.input,
        Status::Active | Status::Disabled => theme.card.border,
    };
    Style {
        background: theme.neutral.base.into(),
        border: Border {
            radius: theme::RADIUS.into(),
            width: 1.0,
            color: edge,
        },
        icon: theme.muted.foreground,
        placeholder: theme.muted.foreground.alpha(0.7),
        value: theme.neutral.foreground,
        selection: theme::selection(theme),
        ring: None,
    }
}
