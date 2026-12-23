//! Canard's own mark: a duck's head, left empty in a speech bubble.

use std::sync::LazyLock;

use iced::advanced::svg::Handle;

use super::Tone;
use super::drawing::{Drawing, drawing};

static MARK: LazyLock<Handle> =
    LazyLock::new(|| Handle::from_memory(include_bytes!("../../assets/logo/mark.svg").as_slice()));

/// The mark in one color, as wide and high as `size`. It fills that from side
/// to side, so a multiple of 4 keeps its straight edges sharp on a screen of any
/// usual scale.
pub(super) fn mark(size: f32, tone: Tone) -> Drawing {
    drawing(Handle::clone(&MARK), size, tone)
}
