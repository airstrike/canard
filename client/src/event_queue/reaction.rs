//! Reaction event op.

/// The operation conveyed by a `reaction` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Op {
    /// A reaction was added.
    Add,
    /// A reaction was removed.
    Remove,
}

impl Op {
    /// Parse the wire value of a reaction op.
    pub(crate) fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "add" => Some(Self::Add),
            "remove" => Some(Self::Remove),
            _ => None,
        }
    }
}
