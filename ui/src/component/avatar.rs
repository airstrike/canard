//! A person's profile picture, or their initials on their own color.

use std::borrow::Cow;

use iced::widget::image;
use iced::widget::image::Handle;
use icedcn::{Bottom, Right, Weight};

use super::{Presence, Tone, container, glyph, text};
use crate::theme::container::Ground;
use crate::{Element, Fill, Widget, icon, layout, theme};

/// A round picture of a person, or an icon for a group.
pub struct Avatar<'a> {
    id: i64,
    is_group: bool,
    name: Cow<'a, str>,
    picture: Option<&'a Handle>,
    presence: Option<Presence>,
    size: f32,
    ground: Ground,
}

/// The avatar of the person with this id and name, at the size it has beside
/// a message.
pub fn avatar<'a>(id: i64, name: impl Into<Cow<'a, str>>) -> Avatar<'a> {
    Avatar {
        id,
        is_group: false,
        name: name.into(),
        picture: None,
        presence: None,
        size: theme::AVATAR,
        ground: Ground::Page,
    }
}

/// The icon for a group conversation. The `id` decides its color.
pub fn group<'a>(id: i64) -> Avatar<'a> {
    Avatar {
        is_group: true,
        ..avatar(id, "")
    }
}

impl<'a> Avatar<'a> {
    /// Show this picture. Without one, the initials show.
    pub fn picture(mut self, picture: Option<&'a Handle>) -> Self {
        self.picture = picture;
        self
    }

    /// Remove the presence dot.
    pub fn alone(mut self) -> Self {
        self.presence = None;
        self
    }

    /// Add a presence dot. The avatar of someone offline is dimmed.
    pub fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// Set the diameter in pixels.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Put the avatar on a card, where it isn't dimmed while the person is
    /// offline.
    pub(super) fn on_card(mut self) -> Self {
        self.ground = Ground::Card;
        self
    }

    /// Match the presence ring to the account card at the foot of the sidebar.
    pub(super) fn on_account(mut self) -> Self {
        self.ground = Ground::Account;
        self
    }

    /// Put the avatar in the sidebar, on a row that is selected (`active`) or
    /// not.
    pub(super) fn in_sidebar(mut self, active: bool) -> Self {
        self.ground = if active { Ground::Row } else { Ground::Sidebar };
        self
    }

    fn opacity(&self) -> f32 {
        match (self.presence, self.ground) {
            (Some(Presence::Offline), Ground::Page | Ground::Sidebar | Ground::Row) => {
                theme::OFFLINE_OPACITY
            }
            _ => 1.0,
        }
    }

    fn element<Message: 'a>(self) -> Element<'a, Message> {
        let size = self.size;
        let avatar: Element<'a, Message> = match self.picture {
            Some(picture) => image(picture.clone())
                .width(size)
                .height(size)
                .opacity(self.opacity())
                .boxed(),
            None if self.is_group => {
                let mark = glyph(icon::users()).size((size * 0.55).round());
                container(mark.tone(Tone::Inherit))
                    .center(size)
                    .style(theme::container::initials(self.id, 1.0))
                    .into()
            }
            None => {
                // A small avatar only has room for one letter beside the
                // presence dot.
                let most = if size < theme::AVATAR { 1 } else { 2 };
                let initials = text::fixed(
                    text::initials(&self.name, most),
                    (size * 0.38).round(),
                    Weight::Semibold,
                    Tone::Inherit,
                );
                container(initials)
                    .center(size)
                    .style(theme::container::initials(self.id, self.opacity()))
                    .into()
            }
        };
        let Some(presence) = self.presence else {
            return avatar;
        };
        layout::stack![
            avatar,
            container(presence.mark(self.ground, size))
                .align_x(Right)
                .align_y(Bottom)
                .width(Fill)
                .height(Fill),
        ]
        .width(size)
        .height(size)
        .into()
    }
}

super::element!(silent Avatar);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn is_drawn(avatar: Avatar<'_>, words: &str) -> bool {
        let mut ui = simulator(Element::<()>::from(avatar));
        ui.draw(&crate::testing::theme());
        ui.find(words).is_ok()
    }

    #[test]
    fn a_missing_picture_falls_back_to_the_initials() {
        assert!(is_drawn(avatar(7, "ada king lovelace"), "AK"));
    }

    #[test]
    fn a_loaded_picture_replaces_the_initials() {
        let picture = Handle::from_rgba(2, 2, vec![255; 16]);
        assert!(!is_drawn(
            avatar(7, "Ada Lovelace").picture(Some(&picture)),
            "AL"
        ));
    }

    #[test]
    fn a_presence_dot_keeps_the_initials() {
        for presence in [Presence::Active, Presence::Idle, Presence::Offline] {
            assert!(is_drawn(avatar(7, "Ada").presence(presence), "A"));
        }
    }

    #[test]
    fn initials_show_whose_they_are_and_whether_they_are_around() {
        let surface = |avatar: Avatar<'_>| {
            theme::container::initials(avatar.id, avatar.opacity())(&crate::testing::theme())
                .background
        };
        let ada = surface(avatar(7, "Ada"));
        assert_eq!(ada, surface(avatar(7, "Ada L.")));
        assert_ne!(ada, surface(avatar(8, "Ada")));
        assert_ne!(ada, surface(avatar(7, "Ada").presence(Presence::Offline)));
    }
}
