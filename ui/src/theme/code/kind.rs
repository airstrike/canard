//! What a word of code is, as finely as the themes for code tell it.

/// The kinds of words that have a color of their own in some theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Whatever has no other kind.
    Plain,
    Comment,
    Keyword,
    /// A word that says what is declared: `let`, `struct`, `enum`.
    Storage,
    /// `const` and `static`.
    Const,
    /// `pub`, and what other languages have for it.
    Pub,
    Mut,
    Fn,
    /// `use`.
    Import,
    /// A word that decides what runs next: `if`, `for`, `return`.
    Control,
    Function,
    Macro,
    /// The words of an attribute.
    Attribute,
    /// The `#` of an attribute.
    Hash,
    /// The brackets around an attribute.
    Frame,
    Type,
    /// The name of a type where it is declared.
    Declared,
    /// A trait that is derived.
    Derived,
    /// A type from the library of the language, such as `String`.
    Library,
    /// A type that is a word of the language, such as `u8`.
    Primitive,
    /// `Self`.
    SelfType,
    Variant,
    /// A variant that is followed by its fields in parentheses.
    Filled,
    /// `Some`, `None`, `Ok` and `Err`.
    Prelude,
    Namespace,
    /// The name of a lifetime.
    Lifetime,
    /// The mark before that name.
    Tick,
    /// `self`.
    Receiver,
    /// What other languages have for `self`.
    This,
    String,
    /// The marks around a string.
    Quote,
    Escape,
    /// What an escape starts with.
    Backslash,
    Number,
    /// The point and the `0x` of a number, where they come apart from it.
    Radix,
    Boolean,
    Constant,
    Operator,
    /// An operator that compares, or combines what was compared.
    Comparison,
    /// The `&` of a reference.
    Borrow,
    Arrow,
    /// `::`.
    Path,
    /// `:` and `.`.
    Colon,
    /// What is around the parameters of a closure.
    Bar,
    /// Brackets, and other punctuation that has no kind of its own.
    Punctuation,
    /// The brackets around parameters of a type.
    Angle,
    /// `,` and `;`.
    Separator,
    Variable,
    Parameter,
    /// A field where it is declared or set.
    Field,
    /// A field that is read from something.
    Access,
    /// What the language doesn't allow.
    Invalid,
}

impl Kind {
    pub(crate) const COUNT: usize = Self::ALL.len();

    /// In the order they are declared in.
    pub(crate) const ALL: [Self; 52] = [
        Self::Plain,
        Self::Comment,
        Self::Keyword,
        Self::Storage,
        Self::Const,
        Self::Pub,
        Self::Mut,
        Self::Fn,
        Self::Import,
        Self::Control,
        Self::Function,
        Self::Macro,
        Self::Attribute,
        Self::Hash,
        Self::Frame,
        Self::Type,
        Self::Declared,
        Self::Derived,
        Self::Library,
        Self::Primitive,
        Self::SelfType,
        Self::Variant,
        Self::Filled,
        Self::Prelude,
        Self::Namespace,
        Self::Lifetime,
        Self::Tick,
        Self::Receiver,
        Self::This,
        Self::String,
        Self::Quote,
        Self::Escape,
        Self::Backslash,
        Self::Number,
        Self::Radix,
        Self::Boolean,
        Self::Constant,
        Self::Operator,
        Self::Comparison,
        Self::Borrow,
        Self::Arrow,
        Self::Path,
        Self::Colon,
        Self::Bar,
        Self::Punctuation,
        Self::Angle,
        Self::Separator,
        Self::Variable,
        Self::Parameter,
        Self::Field,
        Self::Access,
        Self::Invalid,
    ];

    /// The kind whose color it has in a theme that doesn't name it. The first
    /// ones of these chains are the parts of [`Part`](super::Part), and what
    /// looks like text.
    pub(super) fn broader(self) -> Option<Self> {
        Some(match self {
            Self::Plain
            | Self::Comment
            | Self::Keyword
            | Self::Function
            | Self::Type
            | Self::String
            | Self::Number
            | Self::Invalid => return None,
            Self::Storage
            | Self::Pub
            | Self::Fn
            | Self::Import
            | Self::Control
            | Self::Lifetime
            | Self::Receiver
            | Self::Operator => Self::Keyword,
            Self::Const => Self::Storage,
            Self::Mut => Self::Pub,
            Self::Tick => Self::Lifetime,
            Self::This => Self::Receiver,
            Self::Comparison | Self::Borrow | Self::Arrow | Self::Path | Self::Bar => {
                Self::Operator
            }
            Self::Colon => Self::Path,
            Self::Macro => Self::Function,
            Self::Attribute => Self::Macro,
            Self::Declared
            | Self::Derived
            | Self::Library
            | Self::Primitive
            | Self::SelfType
            | Self::Variant
            | Self::Namespace => Self::Type,
            Self::Filled | Self::Prelude => Self::Variant,
            Self::Quote => Self::String,
            Self::Escape | Self::Radix | Self::Boolean | Self::Constant => Self::Number,
            Self::Backslash => Self::Escape,
            Self::Hash | Self::Frame | Self::Angle | Self::Separator => Self::Punctuation,
            Self::Parameter | Self::Field => Self::Variable,
            Self::Access => Self::Field,
            Self::Punctuation | Self::Variable => Self::Plain,
        })
    }

    /// The last of the kinds that [`broader`](Self::broader) leads to.
    pub(super) fn broadest(self) -> Self {
        std::iter::successors(Some(self), |kind| kind.broader())
            .last()
            .unwrap_or(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_listed_at_its_place() {
        for (place, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, place, "{kind:?}");
        }
        assert_eq!(Kind::Invalid as usize + 1, Kind::COUNT);
    }

    #[test]
    fn every_kind_without_a_color_leads_to_one_that_every_theme_has() {
        for kind in Kind::ALL {
            assert_eq!(kind.broadest().broader(), None);
        }
        assert_eq!(Kind::Backslash.broadest(), Kind::Number);
        assert_eq!(Kind::Access.broadest(), Kind::Plain);
    }
}
