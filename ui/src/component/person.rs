//! The bar with the signed-in user, and the member list.

use std::iter;

use iced::widget::image::Handle;
use icedcn::Weight;

use super::{
    Avatar, Presence, Rank, Tone, View, avatar, column, container, rank, row, scroll_area, tag,
    text,
};
use crate::theme::container::Ground;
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
        .on_account();
    let bar = container(
        row![avatar, who, row(controls).spacing(4)]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill),
    )
    .padding(padding::horizontal(theme::MARGIN))
    .width(Fill)
    .center_y(theme::DOCK)
    .style(theme::container::dock);
    // Keep the open settings dialog in the same slot as in the compact
    // footer, so switching layouts preserves its focus and scroll position.
    super::footer::card(bar)
}

/// Presence and controls at the left of the footer. The compact composer
/// already shows the name of the person writing.
pub fn compact<'a, Message: 'a>(
    presence: Presence,
    controls: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mark = presence.mark(Ground::Card, theme::AVATAR_ROW);
    let status = text::line(text::small(presence.label()).style(Tone::Body));
    let content = row![mark, status, row(controls).spacing(4)]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill);
    super::footer::footer(
        container(content)
            .padding(padding::left(theme::GUTTER_INSET).right(theme::MARGIN))
            .width(Fill)
            .center_y(theme::compact_dock()),
    )
}

/// A person in the member list.
pub struct Member<'a> {
    name: &'a str,
    avatar: Option<Avatar<'a>>,
    presence: Presence,
    tone: Tone,
    rank: Option<Rank>,
    is_app: bool,
}

/// A compact row with just a presence indicator beside the name.
pub fn member(name: &str, presence: Presence) -> Member<'_> {
    Member {
        name,
        avatar: None,
        presence,
        tone: Tone::Body,
        rank: None,
        is_app: false,
    }
}

impl<'a> Member<'a> {
    /// Use the standard row with the presence indicator on the picture or initials.
    pub fn avatar(mut self, id: i64, picture: Option<&'a Handle>) -> Self {
        self.avatar = Some(
            avatar(id, self.name)
                .size(theme::AVATAR_ROW)
                .picture(picture)
                .presence(self.presence),
        );
        self
    }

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
        let (leading, gap, height) = match self.avatar {
            Some(avatar) => (View::from(avatar), 12.0, 42.0),
            None => {
                let status = self.presence.mark(Ground::Page, theme::AVATAR_ROW);
                let line = theme::interface(theme::TEXT_BODY) * theme::LEADING;
                (status, theme::MARGIN, (line.ceil() + 8.0).max(28.0))
            }
        };
        container(row![leading, name].spacing(gap).align_y(Center).width(Fill))
            .padding(padding::horizontal(2.0 * theme::MARGIN))
            .width(Fill)
            .center_y(height)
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
    use crate::component::{button, entry, modal, update};
    use crate::font::typography::{Field, Settings};
    use crate::{icon, testing};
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
    fn the_account_bar_matches_the_composer_across_the_rail() {
        use crate::Widget;
        use crate::component::{composer, window};

        let theme = crate::Theme::from(&theme::scheme::CANARD);
        let size = (720.0, 180.0);
        let text = composer::Content::new();
        for scale in [1.0, 2.0] {
            let blank = || crate::layout::space().width(Fill).height(Fill).boxed();
            let account = bar::<()>(7, "Ada", None, Presence::Active, Vec::new());
            let draft = composer("message", &text).on_action(|_| ());
            let chat = crate::component::column![blank(), draft]
                .width(Fill)
                .height(Fill);
            let panes = window::panes(blank(), blank(), account, window::page(chat.into()), false);
            let view = container(panes).style(theme::container::window);
            let picture = testing::picture(view.into(), size, None, &theme, scale);
            // Sample the empty strip above the name, across the rail boundary.
            let y = (scale * (size.1 - theme::MARGIN - theme::DOCK + 4.0)) as u32;
            let at = |x: u32| {
                let index = ((y * picture.width + x) * 4) as usize;
                &picture.pixels[index..index + 4]
            };
            let seam = (theme::RAIL * scale) as u32;
            let input = at(picture.width - 40);
            assert!((seam - 8..=seam + 8).all(|x| at(x) == input), "{scale}×");
        }
    }

    #[test]
    fn the_compact_footer_shows_only_the_status_without_a_name_or_initials() {
        for presence in [Presence::Active, Presence::Idle, Presence::Offline] {
            let bar = compact::<()>(presence, Vec::new());
            let mut ui = testing::view(bar, (theme::SIDEBAR, 60.0));
            assert_eq!(testing::words(&mut ui), [presence.label()]);
            let label = ui.find(presence.label()).unwrap().bounds();
            // The presence mark occupies 15 px under the channel icons.
            assert_eq!(label.x, theme::GUTTER_INSET + 15.0 + theme::MARGIN);
            assert!((label.center_y() - 19.0).abs() < 1.0);
        }
    }

    #[test]
    fn compact_footer_controls_stay_centered_as_the_type_size_changes() {
        let mut large = Settings::default();
        large.set(Field::InterfaceSize, Field::InterfaceSize.max());
        large.set(Field::MessageSize, 20.0);
        large.set(Field::MessageHeight, 1.8);
        for metrics in [Settings::default(), large] {
            let bar = metrics.with(|| {
                let gear = button::round(icon::settings()).on_press("settings").into();
                let download = update::button("Update Canard", "update");
                compact(Presence::Offline, vec![download, gear])
            });
            let content = crate::component::column![bar, text::label("below")].width(Fill);
            let mut ui = testing::view(content.into(), (theme::SIDEBAR, 120.0));
            let height = metrics.with(theme::compact_dock);
            let label = ui.find("Offline").unwrap().bounds();
            let download = ui.find(testing::symbol("download")).unwrap().bounds();
            let gear = ui.find(testing::symbol("settings")).unwrap().bounds();
            assert!(label.width > 0.0 && label.x + label.width < download.x);
            assert!(download.x + download.width < gear.x);
            assert!(gear.x + gear.width <= theme::SIDEBAR - theme::MARGIN);
            for part in [label, download, gear] {
                assert!(
                    (part.center_y() - (height / 2.0 + 1.0)).abs() < 1.0,
                    "{part:?}"
                );
            }
            assert_eq!(ui.find("below").unwrap().bounds().y, height + 1.0);
            ui.click(testing::symbol("download")).unwrap();
            ui.click(testing::symbol("settings")).unwrap();
            assert_eq!(
                ui.into_messages().collect::<Vec<_>>(),
                ["update", "settings"]
            );
        }
    }

    #[test]
    fn the_open_settings_dialog_keeps_its_focus_when_switching_to_the_compact_footer() {
        let view = |is_compact| {
            let gear = modal::modal(
                modal::Size::Large,
                || button::round(icon::settings()),
                true,
                |_| (),
                || {
                    let input = |id: &'static str| entry::field("").id(id).on_input(|_| ());
                    crate::component::column![input("search"), input("size")].into()
                },
            );
            if is_compact {
                compact(Presence::Active, vec![gear])
            } else {
                bar(7, "Ada", None, Presence::Active, vec![gear])
            }
        };
        let mut frames = testing::Frames::new((600.0, 300.0));
        frames.send(view(false), []);
        let tab = testing::press_named(
            iced::keyboard::Modifiers::empty(),
            iced::keyboard::key::Named::Tab,
        );
        frames.send(view(false), [tab]);
        for is_compact in [false, true, false] {
            assert!(frames.is_focused(view(is_compact), "size"));
        }
    }

    #[test]
    fn compact_members_align_their_names_and_make_room_for_larger_type() {
        let mut large = Settings::default();
        large.set(Field::InterfaceSize, Field::InterfaceSize.max());
        for settings in [Settings::default(), large] {
            let content: Element<'_, ()> = settings.with(|| {
                crate::component::column![
                    super::super::section::label("Members"),
                    member("Ada", Presence::Active),
                    member("Imke", Presence::Idle),
                    member("Noor", Presence::Offline),
                    member("Teo", Presence::Active).avatar(3, None),
                    member("Finn", Presence::Offline).avatar(4, None),
                ]
                .width(Fill)
                .into()
            });
            let mut ui = testing::view(content, (theme::MEMBERS, 300.0));
            let [title, ada, imke, noor, teo, finn] =
                ["Members", "Ada", "Imke", "Noor", "Teo", "Finn"]
                    .map(|words| ui.find(words).unwrap().bounds());
            assert_eq!(ada.x, title.x + 15.0 + theme::MARGIN);
            assert_eq!(ada.x, imke.x);
            assert_eq!(ada.x, noor.x);
            assert_eq!(teo.x, title.x + theme::AVATAR_ROW + 12.0);
            let height = imke.center_y() - ada.center_y();
            assert!((noor.center_y() - imke.center_y() - height).abs() < 0.5);
            assert!(height > ada.height && height < 42.0);
            if settings == Settings::default() {
                assert!((height - 28.0).abs() < 0.5);
            } else {
                assert!(height > 28.0);
            }
            assert!((finn.center_y() - teo.center_y() - 42.0).abs() < 0.5);
        }
    }

    #[test]
    fn compact_members_show_the_active_idle_and_offline_marks_without_initials() {
        let theme = testing::theme();
        let content: Element<'_, ()> = crate::component::column![
            member("Ada", Presence::Active),
            member("Imke", Presence::Idle),
            member("Noor", Presence::Offline),
        ]
        .width(Fill)
        .into();
        let mut ui = testing::view(content, (theme::MEMBERS, 84.0));
        assert_eq!(testing::words(&mut ui), ["Ada", "Imke", "Noor"]);
        let image = ui.snapshot(&theme);
        let colors = [
            theme.success.base,
            theme.warning.base,
            theme.muted.foreground,
        ];
        for (index, color) in colors.into_iter().enumerate() {
            let [r, g, b, _] = iced::Color::from(color).into_rgba8();
            // At 2x the 15 px status indicator spans pixels 32..62.
            let rows = image.pixels.chunks_exact(image.width as usize * 4);
            let pixels = rows
                .skip(index * 56)
                .take(56)
                .flat_map(|row| row[32 * 4..62 * 4].as_chunks::<4>().0.iter());
            let count = pixels
                .filter(|[red, green, blue, _]| {
                    red.abs_diff(r) <= 2 && green.abs_diff(g) <= 2 && blue.abs_diff(b) <= 2
                })
                .count();
            assert!(count > 50, "row {index}, {count} pixels of {color:?}");
        }
    }

    #[test]
    fn a_member_shows_what_sets_them_apart() {
        for compact in [false, true] {
            let ada = || {
                let row = member("Ada", Presence::Active);
                if compact { row } else { row.avatar(7, None) }
            };
            let mut plain = simulator(Element::<()>::from(ada()));
            assert!(plain.find("APP").is_err());
            let app = ada().app(true).rank(Some(Rank::Administrator));
            let mut app = simulator(Element::<()>::from(app));
            assert!(app.find("APP").is_ok());
        }
    }
}
