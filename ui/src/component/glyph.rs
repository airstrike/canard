//! An icon with a size and a tone.

use std::sync::LazyLock;

use iced::advanced::svg::Handle;
use iced::widget::Text;
use iced::widget::text::{LineHeight, StyleFn};

use super::conversation::Channel;
use super::{Rank, Tone, drawing};
use crate::{Element, Theme, Widget, icon};

enum Mark<'a> {
    /// A character of the icon font.
    Icon(Text<'a, Theme>),
    /// Canard's own drawing, for what the font has no filled icon of.
    Drawing(&'static LazyLock<Handle>),
    /// A drawing with straight edges, which are sharp only at the size that it
    /// was made for: one for 18 pixels, and one for 20.
    Fitted(&'static [LazyLock<Handle>; 2]),
}

macro_rules! drawing {
    ($file:literal) => {
        LazyLock::new(|| Handle::from_memory(include_bytes!($file).as_slice()))
    };
}

static OWNER: LazyLock<Handle> = drawing!("../../assets/rank/owner.svg");
static ADMINISTRATOR: LazyLock<Handle> = drawing!("../../assets/rank/administrator.svg");
static MODERATOR: LazyLock<Handle> = drawing!("../../assets/rank/moderator.svg");
static FORUM: LazyLock<Handle> = drawing!("../../assets/channel/forum.svg");
static PRIVATE: [LazyLock<Handle>; 2] = [
    drawing!("../../assets/channel/private.svg"),
    drawing!("../../assets/channel/private-20.svg"),
];
static ANNOUNCEMENTS: [LazyLock<Handle>; 2] = [
    drawing!("../../assets/channel/announcements.svg"),
    drawing!("../../assets/channel/announcements-20.svg"),
];
static RULES: [LazyLock<Handle>; 2] = [
    drawing!("../../assets/channel/rules.svg"),
    drawing!("../../assets/channel/rules-20.svg"),
];

/// An icon from [`icon`](crate::icon) at a chosen size and tone.
pub struct Glyph<'a> {
    mark: Mark<'a>,
    size: f32,
    tone: Tone,
}

/// Show `icon` at 20 pixels in the body color.
pub fn glyph<'a>(icon: Text<'a, Theme>) -> Glyph<'a> {
    Glyph::new(Mark::Icon(icon))
}

/// The mark of those who run the organization, each a filled drawing.
pub(super) fn rank<'a>(rank: Rank) -> Glyph<'a> {
    Glyph::new(Mark::Drawing(match rank {
        Rank::Owner => &OWNER,
        Rank::Administrator => &ADMINISTRATOR,
        Rank::Moderator => &MODERATOR,
    }))
}

/// The mark of a kind of channel: a hash, or a filled drawing as heavy as one.
pub(super) fn channel<'a>(channel: Channel) -> Glyph<'a> {
    Glyph::new(match channel {
        Channel::Public => Mark::Icon(icon::hash()),
        Channel::Private => Mark::Fitted(&PRIVATE),
        Channel::Forum => Mark::Drawing(&FORUM),
        Channel::Announcements => Mark::Fitted(&ANNOUNCEMENTS),
        Channel::Rules => Mark::Fitted(&RULES),
    })
}

impl<'a> Glyph<'a> {
    fn new(mark: Mark<'a>) -> Self {
        Self {
            mark,
            size: 20.0,
            tone: Tone::Body,
        }
    }

    /// Set the size in pixels.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Set the tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    fn element<Message: 'a>(self) -> Element<'a, Message> {
        match self.mark {
            Mark::Icon(icon) => icon
                .size(self.size)
                .width(self.size)
                .center()
                .line_height(LineHeight::Relative(1.0))
                .class(StyleFn::from(self.tone))
                .boxed(),
            Mark::Drawing(handle) => {
                drawing::drawing(Handle::clone(handle), self.size, self.tone).boxed()
            }
            Mark::Fitted([at_18, at_20]) => {
                let handle = if self.size % 20.0 == 0.0 {
                    at_20
                } else {
                    at_18
                };
                drawing::drawing(Handle::clone(handle), self.size, self.tone).boxed()
            }
        }
    }
}

super::element!(silent Glyph);
