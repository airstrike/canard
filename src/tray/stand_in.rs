//! Stands in for the icon in tests, and on systems that have none yet.

use super::Sender;

pub struct Icon;

impl Icon {
    pub fn show(_sender: Sender) -> Option<Self> {
        super::HAS_ICON.then_some(Self)
    }
}
