//! The four weights included with Canard and requested for new families.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular = 400,
    Medium = 500,
    Semibold = 600,
    Bold = 700,
}

impl Weight {
    pub(crate) const ALL: [Self; 4] = [Self::Regular, Self::Medium, Self::Semibold, Self::Bold];

    /// The number used in typography settings and font files.
    pub fn value(self) -> f32 {
        f32::from(self as u16)
    }

    pub(super) fn set(&mut self, value: f32) {
        if let Some(weight) = Self::ALL.into_iter().find(|weight| weight.value() == value) {
            *self = weight;
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Regular => "Regular",
            Self::Medium => "Medium",
            Self::Semibold => "Semibold",
            Self::Bold => "Bold",
        }
    }

    /// One step of emphasis, capped at the heaviest available weight.
    pub(crate) fn stronger(self) -> Self {
        match self {
            Self::Regular => Self::Medium,
            Self::Medium => Self::Semibold,
            Self::Semibold | Self::Bold => Self::Bold,
        }
    }

    /// One step down for secondary text.
    pub(crate) fn weaker(self) -> Self {
        match self {
            Self::Regular | Self::Medium => Self::Regular,
            Self::Semibold => Self::Medium,
            Self::Bold => Self::Semibold,
        }
    }

    pub(crate) fn ui(self) -> icedcn::Weight {
        match self {
            Self::Regular => icedcn::Weight::Normal,
            Self::Medium => icedcn::Weight::Medium,
            Self::Semibold => icedcn::Weight::Semibold,
            Self::Bold => icedcn::Weight::Bold,
        }
    }

    pub(crate) fn iced(self) -> iced::font::Weight {
        self.ui().into()
    }
}
