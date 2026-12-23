//! A word that says what something is.

use icedcn::Weight;

use super::{Tone, View, container, text};
use crate::{padding, theme};

const SIZE: f32 = 11.0;

/// Says that a program writes under this name, not a person.
pub(super) fn app<'a, Message: 'a>() -> View<'a, Message> {
    let word = text::role("APP", SIZE, Weight::Semibold, Tone::Inherit);
    container(word)
        .padding(padding::vertical(1).horizontal(4))
        .style(theme::container::tag)
        .into()
}
