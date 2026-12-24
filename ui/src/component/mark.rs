//! Canard's logo: a speech bubble with the head of a duck cut out of it.

use std::sync::LazyLock;

use iced::advanced::svg::Handle;

use super::Tone;
use super::drawing::{Drawing, drawing};

static MARK: LazyLock<Handle> =
    LazyLock::new(|| Handle::from_memory(include_bytes!("../../assets/logo/mark.svg").as_slice()));

/// The logo in one color, as wide and high as `size`. It has no margin, so with
/// a multiple of 4 its straight edges are sharp at all usual display scales.
pub(super) fn mark(size: f32, tone: Tone) -> Drawing {
    drawing(Handle::clone(&MARK), size, tone)
}
