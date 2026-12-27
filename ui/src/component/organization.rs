//! The rail of organizations at the left edge of the window.

use std::borrow::Cow;

use iced::widget::Text;
use iced::widget::image;
use iced::widget::image::Handle;
use icedcn::Weight;

use super::tooltip::{Side, tooltip};
use super::{
    Avatar, Glyph, Tone, View, button, column, container, divider, glyph, header, menu, row,
    scroll_area, text, unread, window,
};
use crate::{Center, Element, Fill, Theme, icon, layout, padding, theme};

/// How far to raise the initials of a tile that also has a badge.
const ROOM: f32 = 6.0;

/// A tile in the rail, such as an organization to switch to.
pub struct Tile<'a, Message> {
    name: Cow<'a, str>,
    mark: Mark<'a>,
    active: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Option<Message>,
}

/// What a tile shows.
enum Mark<'a> {
    Initials,
    Picture(&'a Handle),
    Icon(Text<'a, Theme>),
    /// The avatar of a person or a group.
    Avatar(Avatar<'a>),
}

/// The tile of the organization with this name.
pub fn tile<'a, Message>(name: impl Into<Cow<'a, str>>) -> Tile<'a, Message> {
    Tile::new(Mark::Initials, name.into())
}

/// A tile that belongs to no organization, such as "Direct Messages".
pub fn icon<'a, Message>(icon: Text<'a, Theme>, name: &'a str) -> Tile<'a, Message> {
    Tile::new(Mark::Icon(icon), name.into())
}

/// The tile of a direct conversation with unread messages.
pub fn conversation<'a, Message>(
    avatar: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
) -> Tile<'a, Message> {
    Tile::new(Mark::Avatar(avatar), name.into())
}

/// The icon of a tile. It inherits the color of the tile's button.
fn tile_icon(icon: Text<'_, Theme>) -> Glyph<'_> {
    glyph(icon).size(22.0).tone(Tone::Inherit)
}

/// The button that adds an organization.
pub fn add<'a, Message: Clone + 'static>(on_press: Message) -> Element<'a, Message> {
    let add = button::square(tile_icon(icon::plus()), theme::TILE)
        .style(theme::button::add_tile)
        .on_press(on_press);
    container(tooltip(add, Side::Right, "Add an organization"))
        .center_x(theme::RAIL)
        .into()
}

/// The rail: the tiles of `places`, a divider, the other `tiles`, and the `add`
/// button.
pub fn rail<'a, Message: 'a>(
    places: impl IntoIterator<Item = Element<'a, Message>>,
    tiles: impl IntoIterator<Item = Element<'a, Message>>,
    add: Element<'a, Message>,
) -> Element<'a, Message> {
    let line = container(container(divider::sidebar()).width(32)).center_x(theme::RAIL);
    // With a native title, Back and Forward sit above the scrolling tiles
    // whenever there is an organization to navigate.
    let mut tiles = tiles.into_iter().peekable();
    let top = if !window::HAS_TITLE_BAR && tiles.peek().is_some() {
        theme::TITLE_BAR
    } else {
        0.0
    };
    // Keep the divider in its own slot. A new unread conversation would
    // otherwise inherit the horizontal offset of its centered line.
    let mut places = places.into_iter().peekable();
    let places = places
        .peek()
        .is_some()
        .then(|| column(places).spacing(theme::MARGIN).into());
    let tiles = places
        .into_iter()
        .chain([line.into()])
        .chain(tiles)
        .chain([add]);
    let tiles = column(tiles).spacing(theme::MARGIN);
    container(scroll_area(container(tiles).padding([4.0, 0.0])).height(Fill))
        .padding(padding::top(top))
        .width(theme::RAIL)
        .height(Fill)
        .into()
}

/// The name of the open organization at the top of the sidebar. Pressing it
/// opens a menu of `groups`. The name is dimmed if the organization `is_muted`.
pub fn heading<'a, Message: Clone + 'static>(
    name: &'a str,
    is_muted: bool,
    groups: Vec<Vec<menu::Item<'a, Message>>>,
) -> Element<'a, Message> {
    let tone = if is_muted { Tone::Muted } else { Tone::Title };
    let trigger = move |is_open| {
        let mark = if is_open {
            icon::chevron_up()
        } else {
            icon::chevron_down()
        };
        let content = row![
            text::snug(text::heading(name).style(tone)),
            glyph(mark).size(16.0).tone(tone),
        ]
        .spacing(4)
        .align_y(Center)
        .width(Fill);
        button::row(content).style(theme::button::quiet)
    };
    container(header::bar(
        View::from(menu::menu(trigger, groups)),
        divider::sidebar(),
    ))
    .width(Fill)
    .into()
}

impl<'a, Message> Tile<'a, Message> {
    fn new(mark: Mark<'a>, name: Cow<'a, str>) -> Self {
        Self {
            name,
            mark,
            active: false,
            is_unread: false,
            mentions: 0,
            on_press: None,
        }
    }

    /// Show the icon of the organization. Without one, its initials show.
    pub fn picture(mut self, picture: Option<&'a Handle>) -> Self {
        self.mark = picture.map_or(Mark::Initials, Mark::Picture);
        self
    }

    /// Whether this tile is open, which shows a bar at its left.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Whether this has unread messages, which shows a small bar at its left.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Set the number on the badge. For an organization, that is how many
    /// unread messages mention the signed-in user. For direct messages, it is
    /// how many are unread.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }

    /// Set the message published when the tile is pressed.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'static> Tile<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let is_icon = matches!(self.mark, Mark::Icon(_));
        let (content, pictured): (View<'a, Message>, bool) = match self.mark {
            Mark::Picture(picture) => {
                let picture = image(picture.clone())
                    .width(theme::TILE)
                    .height(theme::TILE)
                    .border_radius(theme::RADIUS_TILE);
                (picture.into(), true)
            }
            Mark::Icon(icon) => (tile_icon(icon).into(), false),
            Mark::Avatar(avatar) => (avatar.size(theme::TILE).into(), true),
            Mark::Initials => {
                let initials = text::initials(&self.name, 3);
                let text = text::fixed(initials, theme::TEXT_BODY, Weight::Medium, Tone::Inherit);
                // The badge covers the lower corner. The initials move up just
                // enough to keep the last letter readable.
                let room = if self.mentions > 0 { ROOM } else { 0.0 };
                (container(text).padding(padding::bottom(room)).into(), false)
            }
        };
        let tile = button::square(content, theme::TILE);
        let tile = if pictured {
            tile.padding(0).style(theme::button::picture_tile)
        } else if is_icon {
            tile.style(theme::button::icon_tile(self.active))
        } else {
            tile.style(theme::button::tile(self.active))
        }
        .disabled(self.on_press.is_none())
        .on_press_maybe(self.on_press);
        let tile =
            Element::from(container(tooltip(tile, Side::Right, self.name)).center_x(theme::RAIL));

        let tile = match unread::badge(self.mentions) {
            Some(count) => {
                // Put the badge at the corner of the tile, a bit over its edge.
                let count = container(count)
                    .padding(3)
                    .style(theme::container::cutout(theme::container::Ground::Page));
                let side = (theme::RAIL - theme::TILE) / 2.0 - 6.0;
                let count = layout::right(count)
                    .height(Fill)
                    .align_y(icedcn::Bottom)
                    .padding(padding::right(side));
                layout::stack![tile, count].into()
            }
            None => tile,
        };
        if self.active {
            layout::stack![tile, unread::edge(theme::TILE)].into()
        } else if self.is_unread {
            layout::stack![tile, unread::edge(unread::DOT)].into()
        } else {
            layout::hover(tile, unread::edge(theme::TILE / 2.0)).into()
        }
    }
}

super::element!(Tile);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_tile_publishes_its_message_whether_or_not_it_is_active() {
        for active in [false, true] {
            let mut ui = simulator(Element::from(tile("Zoo").active(active).on_press(())));
            ui.draw(&crate::testing::theme());
            ui.click("Z").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn a_tile_with_mentions_counts_them_and_can_still_be_pressed() {
        for (count, words) in [(3, "3"), (12, "12"), (100, "99+")] {
            let tile = tile("Zoo").unread(true).mentions(count).on_press(());
            let mut ui = simulator(Element::from(tile));
            ui.click(words).unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn initials_stay_near_the_middle_beside_a_count() {
        let middle = |mentions| {
            let mut ui = simulator(Element::<()>::from(tile("Zoo").mentions(mentions)));
            ui.find("Z").unwrap().bounds().center_y()
        };
        let lift = middle(0) - middle(1);
        assert!((1.0..=3.0).contains(&lift), "{lift}");
    }

    #[test]
    fn a_place_and_a_conversation_are_pressed_too() {
        let ada = super::super::avatar(7, "Ada");
        let place = icon(icon::users(), "Direct Messages").on_press(1);
        let conversation = conversation(ada, "Ada Lovelace").mentions(2).on_press(2);
        let rail = rail([place.into(), conversation.into()], [], add(3));
        let mut ui = simulator(rail);
        ui.click(crate::testing::symbol("users")).unwrap();
        ui.click("2").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn an_unread_conversation_keeps_its_avatar_and_badge_in_place_when_the_rail_changes() {
        use crate::testing::Frames;

        let size = (theme::RAIL, 300.0);
        let show = |frames: &mut Frames, unread: bool| {
            let view = || {
                let inbox = icon(icon::messages_square(), "Direct Messages").on_press(());
                let mut places = vec![inbox.into()];
                if unread {
                    let ada = super::super::avatar(7, "Ada");
                    let tile = conversation(ada, "Ada")
                        .unread(true)
                        .mentions(2)
                        .on_press(());
                    places.push(tile.into());
                }
                rail(
                    places,
                    [tile("Zoo").active(true).on_press(()).into()],
                    add(()),
                )
            };
            ["A", "2", "Z"].map(|words| frames.find(view(), words))
        };
        let mut frames = Frames::new(size);
        let empty = show(&mut frames, false);
        let fresh = show(&mut Frames::new(size), true);
        assert_eq!(fresh[0].unwrap().center_x(), theme::RAIL / 2.0);
        assert!(fresh[1].is_some());
        assert_eq!(show(&mut frames, true), fresh);
        assert_eq!(show(&mut frames, false), empty);
        assert_eq!(show(&mut frames, true), fresh);
    }

    #[test]
    fn the_name_opens_a_menu_and_its_mark_flips() {
        let items = vec![vec![menu::item(icon::copy, "Copy", ())]];
        let mut ui = simulator(heading("Zoo", false, items));
        assert!(ui.find(crate::testing::symbol("chevron_down")).is_ok());
        ui.click("Zoo").unwrap();
        assert!(ui.find(crate::testing::symbol("chevron_up")).is_ok());
        ui.click("Copy").unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }

    #[test]
    fn a_picture_replaces_the_letter() {
        let picture = Handle::from_rgba(2, 2, vec![255; 16]);
        let mut ui = simulator(Element::<()>::from(tile("Zoo").picture(Some(&picture))));
        assert!(ui.find("Z").is_err());
    }

    #[test]
    fn the_plus_has_the_text_color_of_its_tile() {
        const SIZE: (f32, f32) = (theme::RAIL, theme::TILE);

        let theme = crate::testing::theme();
        // The lines of the plus cross in the middle.
        let middle = |pointer| {
            let shown = crate::testing::picture(add(()), SIZE, pointer, &theme, 1.0);
            let start = (shown.width * (shown.height / 2) + shown.width / 2) as usize * 4;
            shown.pixels[start]
        };
        let [white, muted] = [theme.primary.foreground, theme.muted.foreground]
            .map(|color| iced::Color::from(color).into_rgba8()[0]);
        let (rest, hovered) = (middle(None), middle(Some((SIZE.0 / 2.0, SIZE.1 / 2.0))));
        assert!(hovered >= white - 4, "{hovered}");
        assert!(rest > muted && rest < hovered, "{rest}");
    }

    #[test]
    fn the_add_button_publishes_its_message() {
        let mut ui = simulator(add(()));
        ui.click(crate::testing::symbol("plus")).unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }
}
