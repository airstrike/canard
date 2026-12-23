//! Subscription event op.

/// The operation conveyed by a `subscription` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Op {
    /// A stream was subscribed.
    Add,
    /// A stream was unsubscribed.
    Remove,
    /// Metadata on an existing subscription changed.
    Update,
}

impl Op {
    /// Parse the wire value of a subscription op.
    pub(crate) fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "add" => Some(Self::Add),
            "remove" => Some(Self::Remove),
            "update" => Some(Self::Update),
            _ => None,
        }
    }
}
