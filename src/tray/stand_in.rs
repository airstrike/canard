//! Stands in for the icon in tests, and on systems that have none yet.

use std::error::Error;

use super::Sender;

pub struct Icon;

impl Icon {
    pub fn show(_sender: Sender) -> Result<Self, Box<dyn Error>> {
        super::HAS_ICON
            .then_some(Self)
            .ok_or_else(|| "there is none on this system".into())
    }
}
