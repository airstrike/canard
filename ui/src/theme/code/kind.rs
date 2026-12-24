//! The kinds of words in code, as finely as any of the published themes colors
//! them.

/// The kinds of words that have a color of their own in some theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Any text without another kind.
    Plain,
    Comment,
    Keyword,
    /// A keyword that starts a declaration: `let`, `struct`, `enum`.
    Storage,
    /// `const` and `static`.
    Const,
    /// `pub`, and similar keywords of other languages.
    Pub,
    Mut,
    Fn,
    /// `use`.
    Import,
    /// A keyword for control flow: `if`, `for`, `return`.
    Control,
    Function,
    Macro,
    /// The names in an attribute.
    Attribute,
    /// The `#` of an attribute.
    Hash,
    /// The brackets around an attribute.
    Frame,
    Type,
    /// The name of a type where it is declared.
    Declared,
    /// A trait in a `derive`.
    Derived,
    /// A type of the standard library, such as `String`.
    Library,
    /// A primitive type, such as `u8`.
    Primitive,
    /// `Self`.
    SelfType,
    Variant,
    /// An enum variant that is followed by fields in parentheses.
    Filled,
    /// `Some`, `None`, `Ok` and `Err`.
    Prelude,
    Namespace,
    /// The name of a lifetime, without the `'`.
    Lifetime,
    /// The `'` of a lifetime.
    Tick,
    /// `self`.
    Receiver,
    /// The equivalent of `self` in other languages, such as `this`.
    This,
    String,
    /// The quotation marks around a string.
    Quote,
    Escape,
    /// The backslash of an escape sequence.
    Backslash,
    Number,
    /// The decimal point and the `0x` of a number, where a theme colors them
    /// differently.
    Radix,
    Boolean,
    Constant,
    Operator,
    /// A comparison or logical operator, such as `==` and `&&`.
    Comparison,
    /// The `&` of a reference.
    Borrow,
    Arrow,
    /// `::`.
    Path,
    /// `:` and `.`.
    Colon,
    /// The `|` on both sides of a closure's parameters.
    Bar,
    /// Brackets, and any punctuation without another kind.
    Punctuation,
    /// The angle brackets around type parameters.
    Angle,
    /// `,` and `;`.
    Separator,
    Variable,
    Parameter,
    /// A field in a declaration or a struct literal.
    Field,
    /// A field that is accessed, as in `value.field`.
    Access,
    /// Invalid syntax.
    Invalid,
}

impl Kind {
    pub(crate) const COUNT: usize = Self::ALL.len();

    /// All kinds, in the order they are declared in.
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

    /// The kind whose color this one gets in a theme that has none for it.
    /// These chains end at the kinds of [`Part`](super::Part), at `Plain` or at
    /// `Invalid`.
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

    /// The last kind in the chain of [`broader`](Self::broader) kinds.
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
