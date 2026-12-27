//! The type scale of one view. Sizes are logical pixels, spacing is in em,
//! and line height is a multiple of the font size.

use std::cell::Cell;

use iced::Em;

use crate::theme;

/// One numeric preference in Appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    InterfaceSize,
    MessageSize,
    MessageSpacing,
    MessageHeight,
    CodeSize,
    CodeSpacing,
    CodeHeight,
}

impl Field {
    pub const ALL: [Self; 7] = [
        Self::InterfaceSize,
        Self::MessageSize,
        Self::MessageSpacing,
        Self::MessageHeight,
        Self::CodeSize,
        Self::CodeSpacing,
        Self::CodeHeight,
    ];

    pub fn min(self) -> f32 {
        match self {
            Self::InterfaceSize => 11.0,
            Self::MessageSize | Self::CodeSize => 10.0,
            Self::MessageSpacing | Self::CodeSpacing => -0.05,
            Self::MessageHeight | Self::CodeHeight => 1.1,
        }
    }

    pub fn max(self) -> f32 {
        match self {
            Self::InterfaceSize => 18.0,
            Self::MessageSize | Self::CodeSize => 26.0,
            Self::MessageSpacing | Self::CodeSpacing => 0.2,
            Self::MessageHeight | Self::CodeHeight => 2.4,
        }
    }

    pub fn step(self) -> f32 {
        match self {
            Self::InterfaceSize | Self::MessageSize | Self::CodeSize => 1.0,
            Self::MessageSpacing | Self::CodeSpacing => 0.01,
            Self::MessageHeight | Self::CodeHeight => 0.1,
        }
    }
}

/// Text metrics for reading or writing a message, or for code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub size: f32,
    pub spacing: Em,
    pub height: f32,
}

impl Style {
    /// Line height in logical pixels.
    pub fn line(self) -> f32 {
        self.size * self.height
    }
}

/// A validated snapshot, independent of the selected font families.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    interface: f32,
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
        interface: theme::TEXT_BASE,
        message: Style {
            size: theme::TEXT_BODY,
            spacing: theme::TRACKING,
            height: theme::LINE / theme::TEXT_BODY,
        },
        code: Style {
            size: 13.0,
            spacing: Em::ZERO,
            height: 1.4,
        },
    };

    pub fn get(self, field: Field) -> f32 {
        match field {
            Field::InterfaceSize => self.interface,
            Field::MessageSize => self.message.size,
            Field::MessageSpacing => self.message.spacing.0,
            Field::MessageHeight => self.message.height,
            Field::CodeSize => self.code.size,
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
        let value = value.clamp(field.min(), field.max());
        match field {
            Field::InterfaceSize => self.interface = value,
            Field::MessageSize => self.message.size = value,
            Field::MessageSpacing => self.message.spacing = Em(value),
            // A trip through the two-decimal editor must preserve the exact
            // 22 px line at the default message size.
            Field::MessageHeight if value == 1.47 => {
                self.message.height = Self::DEFAULT.message.height;
            }
            Field::MessageHeight => self.message.height = value,
            Field::CodeSize => self.code.size = value,
            Field::CodeSpacing => self.code.spacing = Em(value),
            Field::CodeHeight => self.code.height = value,
        }
    }

    /// Scale a role in Canard's interface while preserving the type hierarchy.
    pub fn interface(self, size: f32) -> f32 {
        size * (self.interface / theme::TEXT_BASE)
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
        assert_eq!(settings.message().size, 15.0);
        assert_eq!(settings.message().spacing, Em(-0.01));
        assert_eq!(settings.message().line(), 22.0);
        assert_eq!(settings.code().size, 13.0);
        assert_eq!(settings.code().spacing, Em::ZERO);
        assert_eq!(settings.code().height, 1.4);
    }

    #[test]
    fn each_field_is_bounded_independently() {
        for field in Field::ALL {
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
