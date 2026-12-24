//! The bar with the signed-in user, and the member list.

use std::borrow::Cow;
use std::iter;

use iced::widget::image::Handle;
use icedcn::Weight;

use super::{
    Avatar, Presence, Rank, Tone, View, avatar, column, container, rank, row, scroll_area, tag,
    text,
};
use crate::{Center, Element, Fill, padding, theme};

/// The box at the bottom left with the signed-in user, with `controls` such as
/// the settings button at its end.
pub fn bar<'a, Message: 'a>(
    id: i64,
    name: &'a str,
    picture: Option<&'a Handle>,
    presence: Presence,
    controls: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let who = column![
        text::line(text::role(
            name,
            theme::TEXT_BASE,
            Weight::Medium,
            Tone::Title
        )),
        text::caption(presence.label()),
    ]
    .spacing(1)
    .width(Fill);
    let avatar = avatar(id, name)
        .size(theme::AVATAR_ROW)
        .picture(picture)
        .presence(presence)
        .on_card();
    let bar = container(
        row![avatar, who, row(controls).spacing(4)]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill),
    )
    .padding(padding::horizontal(theme::MARGIN))
    .width(Fill)
    .center_y(theme::DOCK)
    .style(theme::container::card);
    container(bar)
        .padding(padding::all(theme::MARGIN).top(0))
        .width(Fill)
        .into()
}

/// A person in the member list.
pub struct Member<'a> {
    name: Cow<'a, str>,
    avatar: Avatar<'a>,
    presence: Presence,
    tone: Tone,
    rank: Option<Rank>,
    is_app: bool,
}

/// The row of the person with this id. It is dimmed while the person is
/// offline.
pub fn member<'a>(
    id: i64,
    name: &'a str,
    picture: Option<&'a Handle>,
    presence: Presence,
) -> Member<'a> {
    Member {
        name: name.into(),
        avatar: avatar(id, name)
            .size(theme::AVATAR_ROW)
            .picture(picture)
            .presence(presence),
        presence,
        tone: Tone::Body,
        rank: None,
        is_app: false,
    }
}

impl<'a> Member<'a> {
    /// Set the color of the name. [`Tone::Body`] becomes [`Tone::Soft`] in this
    /// list, so that ordinary names stay in the background.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Show the icon for an owner, an administrator or a moderator.
    pub fn rank(mut self, rank: Option<Rank>) -> Self {
        self.rank = rank;
        self
    }

    /// Whether this is a bot, which shows an "APP" tag.
    pub fn app(mut self, is_app: bool) -> Self {
        self.is_app = is_app;
        self
    }

    fn element<Message: 'a>(self) -> Element<'a, Message> {
        let tone = match (self.tone, self.presence) {
            (Tone::Rank(rank), _) => Tone::Rank(rank),
            (_, Presence::Offline) => Tone::Muted,
            (Tone::Body, _) => Tone::Soft,
            (tone, _) => tone,
        };
        let name = text::snug(text::name(self.name).style(tone));
        let mark = self.rank.map(|rank| rank::mark(rank).into());
        let tag = self.is_app.then(tag::app);
        let name = row(iter::once(View::from(name)).chain(mark).chain(tag))
            .spacing(6)
            .align_y(Center)
            .width(Fill);
        container(
            row![self.avatar, name]
                .spacing(12)
                .align_y(Center)
                .width(Fill),
        )
        .padding(padding::horizontal(2.0 * theme::MARGIN))
        .width(Fill)
        .center_y(42)
        .into()
    }
}

super::element!(silent Member);

/// The member list at the right edge.
pub fn members<'a, Message: 'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = column(rows).width(Fill).padding(padding::bottom(16));
    container(scroll_area(rows).width(Fill).height(Fill))
        .width(theme::MEMBERS)
        .height(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn the_bar_names_the_person_and_their_presence() {
        let control = super::super::button::icon(crate::icon::settings())
            .on_press(())
            .into();
        let mut ui = simulator(bar(7, "Ada Lovelace", None, Presence::Idle, vec![control]));
        assert!(ui.find("Ada Lovelace").is_ok());
        assert!(ui.find("Idle").is_ok());
        ui.click(crate::testing::symbol("settings")).unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }

    #[test]
    fn a_member_shows_what_sets_them_apart() {
        let ada = || member(7, "Ada", None, Presence::Active);
        let mut plain = simulator(Element::<()>::from(ada()));
        assert!(plain.find("APP").is_err());
        let mut app = simulator(Element::<()>::from(ada().app(true)));
        assert!(app.find("APP").is_ok());
    }
}
