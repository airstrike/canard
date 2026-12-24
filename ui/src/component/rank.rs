//! Who runs the organization: the icon and the color of each rank.

use super::tooltip::{Side, tooltip};
use super::{Tone, glyph};
use crate::Element;

/// The width and height of the icon.
const SIZE: f32 = 14.0;

/// A role with more permissions than other members have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Owner,
    Administrator,
    Moderator,
}

impl Rank {
    /// Every rank, the highest first.
    pub const ALL: [Self; 3] = [Self::Owner, Self::Administrator, Self::Moderator];

    /// The name of the rank.
    pub fn label(self) -> &'static str {
        match self {
            Self::Owner => "Owner",
            Self::Administrator => "Administrator",
            Self::Moderator => "Moderator",
        }
    }

    /// The heading above the members with this rank.
    pub fn plural(self) -> &'static str {
        match self {
            Self::Owner => "Owners",
            Self::Administrator => "Administrators",
            Self::Moderator => "Moderators",
        }
    }
}

/// The icon of a rank, with the name of the rank as its tooltip.
pub(super) fn mark<'a, Message: 'a>(rank: Rank) -> Element<'a, Message> {
    let mark = glyph::rank(rank).size(SIZE).tone(Tone::Rank(rank));
    tooltip(mark, Side::Top, rank.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn a_mark_says_its_rank_under_the_pointer() {
        for rank in Rank::ALL {
            let mut ui = testing::view(mark::<()>(rank), (200.0, 200.0));
            assert!(ui.find(rank.label()).is_err());
            testing::hover(&mut ui, 5.0, 5.0);
            testing::settle(&mut ui);
            assert!(ui.find(rank.label()).is_ok(), "{rank:?}");
        }
    }
}
