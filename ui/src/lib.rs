//! Canard's interface library and the only crate that names iced, icedcn or
//! the fonts. Every screen in the app is built from the exports of `ui`.
//!
//! The root has the vocabulary used in every view: [`Element`], [`Widget`] and
//! [`Theme`]. Everything else has one path, and that path says what it is.
//! Colors, fonts and sizes stay in here: a screen names what it shows, and a
//! component decides how it looks.

/// What a screen's `update` returns to its parent.
pub mod action;
/// Controls with Canard's own sizing and appearance.
pub mod component;
/// Widgets that show or edit content: text, images, Markdown and text fields.
pub mod content;
/// The font families Canard uses, which come with it.
pub mod font;
/// Lucide icons as text glyphs, generated from `assets/fonts/icons.toml`.
pub mod icon;
/// Focus operations and visibility sensors.
pub mod interaction;
/// Containers that arrange other widgets.
mod layout;
/// The application's lifecycle and its platform.
pub mod runtime;
/// Rendering without a window, for tests.
#[cfg(any(test, feature = "testing"))]
pub mod testing;
/// How things look: Canard's design and its measurements.
pub mod theme;

pub use action::Action;
pub use iced::Widget;
use iced::{Alignment, Center, ContentFit, Fill, Shrink, padding};
pub use icedcn::Theme;

/// The renderer that draws every widget.
pub type Renderer = iced::Renderer;

/// A widget of any kind, themed with [`Theme`].
pub type Element<'a, Message> = iced::Element<'a, Message, Theme, Renderer>;
