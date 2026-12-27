//! Fonts supplied with Canard and the families a user can choose.

mod catalog;
pub mod typography;

pub(crate) use catalog::Item;
pub use catalog::{Catalog, catalog};

use iced::font::Weight;
use iced::{Font, Task};

use crate::{Theme, icon};

/// The family of the interface and of messages.
pub const UI_FAMILY: &str = "Hanken Grotesk";
/// The family of code.
pub const MONO_FAMILY: &str = "IBM Plex Mono";

/// The font of the interface and of messages.
pub const UI: Font = Font::new(UI_FAMILY);

/// The font of messages and other paragraphs, a little heavier than the rest.
/// It is also the app's default font, because the numbers of a list in a
/// message are drawn without a font of their own.
pub const BODY: Font = UI.weight(Weight::Medium);

/// The font of code.
pub const MONO: Font = Font::new(MONO_FAMILY);

/// Set the families used by themed controls, messages and code. Each
/// selection is independent, with `None` for the corresponding bundled face.
pub fn apply(theme: &mut Theme, interface: Option<&str>, code: Option<&str>) {
    let design = theme
        .design()
        .clone()
        .with_font_sans(interface.map_or(UI, Font::with_family))
        .with_font_mono(code.map_or(MONO, Font::with_family));
    *theme = Theme::new(design);
}

/// Update the renderer too, for controls whose font is inherited at layout
/// time (including the composer). This asks iced to lay out every window again.
pub fn defaults<Message>(interface: Option<&str>) -> Task<Message> {
    let body = interface
        .map_or(UI, Font::with_family)
        .weight(Weight::Medium);
    iced::font::set_defaults(body, iced::Settings::default().text_size)
}

/// Canard's color emoji.
pub(crate) const EMOJI: Font = Font::new("Canard Emoji");

/// The system's color font for sequences outside Canard Emoji.
pub(crate) const SYSTEM_EMOJI: Font = Font::new(if cfg!(target_os = "macos") {
    "Apple Color Emoji"
} else if cfg!(target_os = "windows") {
    "Segoe UI Emoji"
} else {
    "Noto Color Emoji"
});

/// The files of all fonts, icons included, which the app loads at startup.
///
/// The license of IBM Plex Mono only allows its name for unmodified files, so
/// don't change or subset them.
pub const FILES: [&[u8]; 16] = [
    icon::FONT,
    include_bytes!("../assets/fonts/canard-emoji/CanardEmoji-App.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-Regular.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-Italic.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-Medium.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-MediumItalic.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-SemiBold.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-Bold.ttf"),
    include_bytes!("../assets/fonts/hanken-grotesk/HankenGrotesk-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-Italic.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-Medium.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-MediumItalic.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-SemiBold.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-Bold.ttf"),
    include_bytes!("../assets/fonts/ibm-plex-mono/IBMPlexMono-BoldItalic.ttf"),
];

#[cfg(test)]
mod tests {
    use iced::advanced::graphics::text::font_system;
    use iced::font::Style;

    use super::*;
    use crate::{Widget, layout, testing};

    #[test]
    fn every_weight_of_both_families_comes_with_the_app() {
        // Loads the fonts.
        let space = layout::space().boxed();
        drop(testing::view::<()>(space, (1.0, 1.0)));
        let mut fonts = font_system().write().unwrap();
        let db = fonts.raw().db();
        for family in [UI_FAMILY, MONO_FAMILY] {
            let upright = [400, 500, 600, 700].map(|weight| (weight, Style::Normal));
            let slanted = [400, 500, 700].map(|weight| (weight, Style::Italic));
            for (weight, style) in upright.into_iter().chain(slanted) {
                let is_there = db.faces().any(|face| {
                    face.families.iter().any(|(name, _)| name == family)
                        && face.weight.0 == weight
                        && format!("{:?}", face.style) == format!("{style:?}")
                });
                assert!(is_there, "{family} {weight} {style:?}");
            }
        }
    }
}
