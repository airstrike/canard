//! The type scale of one view. Sizes are logical pixels, spacing is in em,
//! and line height is a multiple of the font size.

mod weight;

pub use weight::Weight;

use std::cell::Cell;

use iced::Em;

use crate::theme;

/// One typography preference in Appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    InterfaceSize,
    InterfaceWeight,
    MessageSize,
    MessageWeight,
    MessageSpacing,
    MessageHeight,
    CodeSize,
    CodeWeight,
    CodeSpacing,
    CodeHeight,
}

impl Field {
    pub const ALL: [Self; 10] = [
        Self::InterfaceSize,
        Self::InterfaceWeight,
        Self::MessageSize,
        Self::MessageWeight,
        Self::MessageSpacing,
        Self::MessageHeight,
        Self::CodeSize,
        Self::CodeWeight,
        Self::CodeSpacing,
        Self::CodeHeight,
    ];

    pub fn is_weight(self) -> bool {
        matches!(
            self,
            Self::InterfaceWeight | Self::MessageWeight | Self::CodeWeight
        )
    }

    pub fn min(self) -> f32 {
        match self {
            Self::InterfaceSize => 11.0,
            Self::InterfaceWeight | Self::MessageWeight | Self::CodeWeight => {
                Weight::Regular.value()
            }
            Self::MessageSize | Self::CodeSize => 10.0,
            Self::MessageSpacing | Self::CodeSpacing => -0.05,
            Self::MessageHeight | Self::CodeHeight => 1.1,
        }
    }

    pub fn max(self) -> f32 {
        match self {
            Self::InterfaceSize => 18.0,
            Self::InterfaceWeight | Self::MessageWeight | Self::CodeWeight => Weight::Bold.value(),
            Self::MessageSize | Self::CodeSize => 26.0,
            Self::MessageSpacing | Self::CodeSpacing => 0.2,
            Self::MessageHeight | Self::CodeHeight => 2.4,
        }
    }

    pub fn step(self) -> f32 {
        match self {
            Self::InterfaceSize | Self::MessageSize | Self::CodeSize => 1.0,
            Self::InterfaceWeight | Self::MessageWeight | Self::CodeWeight => 100.0,
            Self::MessageSpacing | Self::CodeSpacing => 0.01,
            Self::MessageHeight | Self::CodeHeight => 0.1,
        }
    }
}

/// Text metrics for reading or writing a message, or for code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub size: f32,
    pub weight: Weight,
    pub spacing: Em,
    pub height: f32,
}

impl Style {
    /// Line height in logical pixels.
    pub fn line(self) -> f32 {
        self.size * self.height
    }
}

/// Validated preferences, plus the family resolved for one view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    family: iced::font::Family,
    interface: f32,
    interface_weight: Weight,
    message: Style,
    code: Style,
}

impl Default for Settings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Settings {
    const DEFAULT: Self = Self {
        family: crate::font::UI.family,
        interface: theme::TEXT_BASE,
        interface_weight: Weight::Medium,
        message: Style {
            size: theme::TEXT_BODY,
            weight: Weight::Medium,
            spacing: theme::TRACKING,
            height: theme::LINE / theme::TEXT_BODY,
        },
        code: Style {
            size: 13.0,
            weight: Weight::Regular,
            spacing: Em::ZERO,
            height: 1.4,
        },
    };

    pub fn get(self, field: Field) -> f32 {
        match field {
            Field::InterfaceSize => self.interface,
            Field::InterfaceWeight => self.interface_weight.value(),
            Field::MessageSize => self.message.size,
            Field::MessageWeight => self.message.weight.value(),
            Field::MessageSpacing => self.message.spacing.0,
            Field::MessageHeight => self.message.height,
            Field::CodeSize => self.code.size,
            Field::CodeWeight => self.code.weight.value(),
            Field::CodeSpacing => self.code.spacing.0,
            Field::CodeHeight => self.code.height,
        }
    }

    /// Keep the current value for invalid input, and limit valid numbers to
    /// the same range for both saved settings and live edits.
    pub fn set(&mut self, field: Field, value: f32) {
        if !value.is_finite() {
            return;
        }
        let bounded = value.clamp(field.min(), field.max());
        match field {
            Field::InterfaceSize => self.interface = bounded,
            Field::InterfaceWeight => self.interface_weight.set(value),
            Field::MessageSize => self.message.size = bounded,
            Field::MessageWeight => self.message.weight.set(value),
            Field::MessageSpacing => self.message.spacing = Em(bounded),
            // A trip through the two-decimal editor must preserve the exact
            // 22 px line at the default message size.
            Field::MessageHeight if value == 1.47 => {
                self.message.height = Self::DEFAULT.message.height;
            }
            Field::MessageHeight => self.message.height = bounded,
            Field::CodeSize => self.code.size = bounded,
            Field::CodeWeight => self.code.weight.set(value),
            Field::CodeSpacing => self.code.spacing = Em(bounded),
            Field::CodeHeight => self.code.height = bounded,
        }
    }

    /// Scale a role in Canard's interface while preserving the type hierarchy.
    pub fn interface(self, size: f32) -> f32 {
        size * (self.interface / theme::TEXT_BASE)
    }

    pub fn interface_weight(self) -> Weight {
        self.interface_weight
    }

    /// Carry the active family into editors that need a different weight
    /// from the interface. The stored settings keep no family override.
    pub fn for_theme(self, theme: &crate::Theme) -> Self {
        Self {
            family: theme.font_sans.medium.family,
            ..self
        }
    }

    pub(crate) fn message_font(self) -> iced::Font {
        iced::Font {
            family: self.family,
            weight: self.message.weight.iced(),
            ..crate::font::UI
        }
    }

    pub fn message(self) -> Style {
        self.message
    }

    pub fn code(self) -> Style {
        self.code
    }

    /// Build a view with this snapshot. A delayed builder captures the
    /// snapshot and re-enters this scope when iced calls it.
    pub fn with<T>(self, build: impl FnOnce() -> T) -> T {
        struct Restore(Settings);

        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.set(self.0);
            }
        }

        let _restore = Restore(CURRENT.replace(self));
        build()
    }
}

// The application owns the preferences. This slot exists only to pass them
// down the synchronous call stack, including nested views and tests.
thread_local! {
    static CURRENT: Cell<Settings> = const { Cell::new(Settings::DEFAULT) };
}

/// The typography of the view being built, or Canard's defaults when a
/// component is used on its own.
pub fn current() -> Settings {
    CURRENT.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_keep_the_original_measurements() {
        let settings = Settings::default();
        assert_eq!(settings.interface(14.0), 14.0);
        assert_eq!(settings.interface(26.0), 26.0);
        assert_eq!(settings.interface_weight(), Weight::Medium);
        assert_eq!(settings.message().size, 15.0);
        assert_eq!(settings.message().weight, Weight::Medium);
        assert_eq!(settings.message().spacing, Em(-0.01));
        assert_eq!(settings.message().line(), 22.0);
        assert_eq!(settings.code().size, 13.0);
        assert_eq!(settings.code().weight, Weight::Regular);
        assert_eq!(settings.code().spacing, Em::ZERO);
        assert_eq!(settings.code().height, 1.4);
    }

    #[test]
    fn each_numeric_field_is_bounded_independently() {
        for field in Field::ALL.into_iter().filter(|field| !field.is_weight()) {
            let mut settings = Settings::default();
            settings.set(field, f32::MIN);
            assert_eq!(settings.get(field), field.min());
            settings.set(field, f32::MAX);
            assert_eq!(settings.get(field), field.max());
            for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                settings.set(field, invalid);
                assert_eq!(settings.get(field), field.max());
            }
            settings.set(field, Settings::default().get(field));
            assert_eq!(settings, Settings::default());
        }
    }

    #[test]
    fn each_weight_accepts_only_the_four_choices() {
        for field in Field::ALL.into_iter().filter(|field| field.is_weight()) {
            let mut settings = Settings::default();
            for value in [400.0, 500.0, 600.0, 700.0] {
                settings.set(field, value);
                for invalid in [
                    f32::MIN,
                    300.0,
                    500.1,
                    550.0,
                    800.0,
                    f32::MAX,
                    f32::NAN,
                    f32::INFINITY,
                ] {
                    settings.set(field, invalid);
                    assert_eq!(settings.get(field), value);
                }
            }
            settings.set(field, Settings::default().get(field));
            assert_eq!(settings, Settings::default());
        }
    }

    #[test]
    fn messages_share_the_view_family_but_keep_their_own_weight() {
        let mut settings = Settings::default();
        settings.set(Field::InterfaceWeight, 400.0);
        settings.set(Field::MessageWeight, 700.0);
        let mut theme = crate::testing::theme();
        crate::font::apply(
            &mut theme,
            Some(crate::font::MONO_FAMILY),
            None,
            settings.interface_weight(),
        );
        let font = settings.for_theme(&theme).with(|| current().message_font());
        assert_eq!(font.family, crate::font::MONO.family);
        assert_eq!(font.weight, iced::font::Weight::Bold);
        assert_eq!(current().message_font(), crate::font::BODY);
    }

    #[test]
    fn displayed_heights_round_trip_without_changing_the_default_line() {
        let mut settings = Settings::default();
        settings.set(Field::MessageHeight, 1.57);
        assert_eq!(settings.message().height, 1.57);
        settings.set(Field::MessageHeight, 1.47);
        assert_eq!(settings, Settings::default());
        settings.set(Field::CodeHeight, 1.47);
        assert_eq!(settings.code().height, 1.47);
    }

    #[test]
    fn a_nested_view_always_restores_the_outer_typography() {
        let mut outer = Settings::default();
        outer.set(Field::InterfaceSize, 17.0);
        let mut inner = outer;
        inner.set(Field::MessageSize, 21.0);
        outer.with(|| {
            assert_eq!(current(), outer);
            assert_eq!(inner.with(current), inner);
            assert_eq!(current(), outer);
            let _ = std::panic::catch_unwind(|| inner.with(|| panic!("interrupted")));
            assert_eq!(current(), outer);
        });
        assert_eq!(current(), Settings::default());
    }
}
