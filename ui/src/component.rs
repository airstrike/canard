//! Canard's UI components. icedcn's components come with Canard's design, and
//! the parts of the app are built from them.
//!
//! A component is a builder that converts into an [`Element`](crate::Element)
//! or a [`View`]. This module's `row!`, `column!` and `container` take either,
//! so builders go into them without a conversion.

pub mod about;
pub mod activity;
pub mod anchor;
pub mod attachment;
pub mod avatar;
pub mod button;
pub mod color;
pub mod community;
pub mod composer;
mod connector;
pub mod context;
pub mod conversation;
pub mod destination;
pub mod direct;
mod distance;
mod divider;
mod drawing;
mod edge;
pub mod embed;
pub mod emoji;
mod entry;
mod footer;
pub mod form;
pub mod forum;
pub mod glyph;
mod grip;
pub mod header;
mod layer;
pub mod lightbox;
pub mod lines;
mod listener;
mod mark;
pub mod menu;
pub mod message;
mod mixed;
pub mod modal;
pub mod navigation;
pub mod notice;
pub mod organization;
mod pane;
pub mod people;
pub mod person;
pub mod picker;
pub mod presence;
pub mod profile;
pub mod rank;
pub mod reaction;
pub mod reply;
mod reveal;
mod scroll_area;
pub mod search;
pub mod section;
pub mod settings;
pub mod shortcuts;
pub mod swatch;
pub mod switcher;
pub mod tabs;
mod tag;
pub mod text;
pub mod thread;
pub mod thumbnail;
pub mod tone;
pub mod toolbar;
mod tooltip;
mod transient;
pub mod typing;
mod unread;
pub mod update;
pub mod window;

pub use attachment::{Attachment, attachment};
pub use avatar::{Avatar, avatar};
pub use composer::{Composer, composer};
pub use destination::{Destination, destination};
pub use embed::{Embed, embed};
pub use glyph::{Glyph, glyph};
pub use header::{Header, header};
pub use lightbox::lightbox;
pub use lines::lines;
pub use modal::modal;
pub use picker::Picker;
pub use presence::Presence;
pub use profile::profile;
pub use rank::Rank;
pub use switcher::Switcher;
pub use thumbnail::thumbnail;
pub use tone::Tone;
pub use toolbar::{Toolbar, toolbar};
pub use typing::typing;

pub use icedcn::widget::{View, column, container, row};

pub(crate) use icedcn::widget::container::Container;
use icedcn::widget::skeleton;
use scroll_area::scroll_area;

/// Implements the conversions from a component to an `Element` and a `View`.
macro_rules! element {
    ($component:ident) => {
        impl<'a, Message: Clone + 'static> From<$component<'a, Message>>
            for $crate::Element<'a, Message>
        {
            fn from(component: $component<'a, Message>) -> Self {
                component.element()
            }
        }

        impl<'a, Message: Clone + 'static> From<$component<'a, Message>>
            for $crate::component::View<'a, Message>
        {
            fn from(component: $component<'a, Message>) -> Self {
                component.element().into()
            }
        }
    };
    // For components that publish no messages, so they fit any message type.
    (silent $component:ident) => {
        impl<'a, Message: 'a> From<$component<'a>> for $crate::Element<'a, Message> {
            fn from(component: $component<'a>) -> Self {
                component.element()
            }
        }

        impl<'a, Message: 'a> From<$component<'a>> for $crate::component::View<'a, Message> {
            fn from(component: $component<'a>) -> Self {
                $crate::Element::from(component).into()
            }
        }
    };
}

use element;
