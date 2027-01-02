//! Stands in for the icon in tests, and on systems that have none yet.

use std::error::Error;

use tokio::sync::mpsc::UnboundedSender;

pub struct Icon;

impl Icon {
    pub fn show<Message>(
        _clicks: &UnboundedSender<Message>,
        _toggle: Message,
        _open: Message,
        _quit: Message,
    ) -> Result<Self, Box<dyn Error>> {
        super::HAS_ICON
            .then_some(Self)
            .ok_or_else(|| "there is none on this system".into())
    }
}
