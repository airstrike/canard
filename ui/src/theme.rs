//! How things look: Canard's design and the measurements shared by its
//! components.
//!
//! Every color comes from the [`Theme`] a widget is drawn with, and every
//! theme from a short description, a [`Scheme`].

pub(crate) mod backdrop;
pub mod button;
pub mod code;
pub mod container;
pub(crate) mod contrast;
mod palette;
pub mod rule;
pub mod scheme;
mod size;
pub mod slider;
pub mod text_editor;
pub mod text_input;
mod tint;

pub(crate) use palette::{
    DIM, bar, channel, code_link, hover, mark, markdown, mention, peer, peer_fill, rank, rank_fill,
    reply, ring, soft, strip,
};
pub use scheme::Scheme;
pub use size::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::Rank;
    use iced::widget::button::Status;
    use icedcn::{Color, Theme};
    use scheme::{Custom, Family, Mode, Part, Tint};

    /// Every built-in theme, and custom themes with hues all around the circle.
    fn schemes() -> Vec<Scheme> {
        let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
        let mut schemes: Vec<Scheme> = built_in
            .flat_map(|it| {
                [
                    it.clone().with_gradient(false),
                    it.clone().with_gradient(true),
                ]
            })
            .collect();
        for mode in [Mode::Light, Mode::Dark] {
            for step in 0..12_u8 {
                let hue = f32::from(step) * 30.0;
                for strength in [0.0, 0.5, 1.0] {
                    for turn in [None, Some(60.0), Some(180.0)] {
                        let tint = |part, hue, strength| Tint::fitting(part, mode, hue, strength);
                        schemes.push(
                            Custom {
                                first: tint(Part::First, hue, strength),
                                second: turn.map(|turn| tint(Part::Second, hue + turn, 1.0)),
                                accent: turn.map(|_| tint(Part::Accent, hue + 90.0, strength)),
                                ..Custom::new(mode)
                            }
                            .into(),
                        );
                    }
                }
            }
            let any = Tint::new(0.0, 0.0, 0.0);
            let colors = [
                "#1e475d", "#0e262e", "#000000", "#ffffff", "#808080", "#ff0000", "#ffff00",
                "#0000ff",
            ]
            .map(|hex| any.with_hex(hex).unwrap());
            for first in colors {
                schemes.extend(colors.map(|second| {
                    Scheme::from(Custom {
                        first,
                        second: (second != first).then_some(second),
                        accent: Some(second),
                        ..Custom::new(mode)
                    })
                }));
                // Custom themes with other colors for the text and the status
                // colors.
                schemes.extend(colors.map(|other| {
                    Scheme::from(Custom {
                        first,
                        second: None,
                        text: Some(other),
                        green: Some(other),
                        yellow: Some(other),
                        red: Some(other),
                        ..Custom::new(mode)
                    })
                }));
            }
        }
        schemes
    }

    fn assert_readable(scheme: &Scheme, what: &str, color: Color, grounds: &[Color], needed: f32) {
        let found = contrast::worst(color, grounds);
        assert!(found >= needed, "{what} in {} has {found}", scheme.id);
    }

    #[test]
    fn the_groups_of_a_menu_are_told_apart() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let menu = theme.popover.base;
            let line = theme.input.over(menu);
            assert_readable(&scheme, "a line", line, &[menu], 1.2);
        }
    }

    #[test]
    fn a_mention_can_be_read_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let page = theme.neutral.base;
            let (color, pill) = mention::normal(&theme, false);
            let highlight = theme.warning.base.alpha(mention::HIGHLIGHT);
            for under in [page, highlight.over(page), reply(&theme).over(page)] {
                let color = color.unwrap();
                assert_readable(&scheme, "a mention", color, &[pill.over(under)], 4.5);
            }
            let (fill, color) = mention::hovered(&theme);
            assert_readable(&scheme, "a mention under the pointer", color, &[fill], 4.5);
        }
    }

    #[test]
    fn a_message_that_is_answered_stands_out_and_can_be_read_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let pages = scheme.grounds().page;
            let rows: Vec<Color> = pages.iter().map(|it| reply(&theme).over(*it)).collect();
            for (page, row) in pages.iter().zip(&rows) {
                // The accent of a custom theme can be as light as the page.
                if scheme::find(&scheme.id).is_some() {
                    assert_readable(&scheme, "the row", *row, &[*page], 1.02);
                    assert_readable(&scheme, "its edge", mark(&theme), &[*page], 1.8);
                }
            }
            for (what, color) in [
                ("body", theme.neutral.foreground),
                ("muted", theme.muted.foreground),
                ("link", theme.primary.tint_text),
            ] {
                assert_readable(&scheme, what, color, &rows, 4.5);
            }
            // The "Replying to" bar shows the author's name in their color.
            let card = pages.iter().map(|page| theme.card.base.over(*page));
            let strip: Vec<Color> = card.map(|it| strip(&theme).over(it)).collect();
            let body = theme.neutral.foreground;
            assert_readable(&scheme, "the bar", body, &strip, 4.5);
            for grounds in [&rows, &strip] {
                for id in 0..12 {
                    assert_readable(&scheme, "a name", peer(&theme, id), grounds, 3.0);
                }
                for rank in Rank::ALL {
                    let color = super::rank(&theme, rank);
                    assert_readable(&scheme, rank.label(), color, grounds, 3.0);
                }
            }
        }
    }

    #[test]
    fn text_can_be_read_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let grounds = scheme.grounds();
            let window = backdrop::points(scheme.window());
            let behind = |fill: Color, under: &[Color]| -> Vec<Color> {
                under.iter().map(|under| fill.over(*under)).collect()
            };
            let check = |what, color, grounds: &[Color]| {
                assert_readable(&scheme, what, color, grounds, 4.5);
            };
            let body = theme.neutral.foreground;
            let muted = theme.muted.foreground;
            for (what, color) in [
                ("body", body),
                ("title", theme.sidebar.foreground),
                ("muted", muted),
                ("soft", soft(&theme)),
                ("link", theme.primary.tint_text),
                ("failure", theme.destructive.tint_text),
            ] {
                check(what, color, &window);
                check(what, color, &grounds.sidebar);
                check(what, color, &grounds.page);
                check(what, color, &behind(theme.card.base, &grounds.page));
                check(what, color, &behind(theme.card.base, &window));
                check(what, color, &[theme.popover.base]);
            }
            let hint = container::hint(&theme);
            let bubble = match hint.background {
                Some(icedcn::core::Background::Color(color)) => color,
                _ => panic!("a tooltip has one color"),
            };
            assert_eq!(bubble.a, 1.0, "nothing shows through a tooltip");
            let words = hint.text_color.expect("a tooltip colors its words");
            check("a tooltip", words, &[bubble]);
            let bar = behind(bar(&theme), &grounds.page);
            for color in [
                body,
                muted,
                theme.sidebar.foreground,
                theme.primary.tint_text,
            ] {
                check("the bar", color, &bar);
            }
            check("a chip", body, &behind(theme.secondary.base, &grounds.page));
            check("a control", body, &behind(theme.muted.base, &grounds.page));
            let selected = behind(theme.sidebar.accent.base, &grounds.sidebar);
            check("the open row", theme.sidebar.accent.foreground, &selected);
            let own = behind(theme.sidebar.primary.base, &grounds.page);
            check("an own reaction", theme.sidebar.primary.foreground, &own);
            let panel = theme.popover.base;
            for is_danger in [false, true] {
                let item = button::menu_item(is_danger)(&theme, Status::Pressed);
                let Some(iced::Background::Color(fill)) = item.background else {
                    panic!("an item under the pointer has one color");
                };
                let ground = Color::from_srgb(fill).over(panel);
                check("an item", Color::from_srgb(item.text_color), &[ground]);
            }
            check(
                "a choice",
                theme.accent.foreground,
                &behind(theme.accent.base, &[panel]),
            );
            let code = behind(theme.code.base, &grounds.page);
            // The authors of a published theme chose the contrast of its code.
            if scheme.published().is_none() {
                check("code", theme.code.foreground, &code);
            }
            for role in [&theme.primary, &theme.destructive] {
                check("a button", role.foreground, &[role.base]);
            }
            if scheme.name.starts_with("Custom") {
                for role in [&theme.success, &theme.warning] {
                    assert_readable(&scheme, "a dot", role.base, &grounds.page, 1.5);
                }
            }
        }
    }

    #[test]
    fn text_selection_stands_out_and_keeps_the_text_readable_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let body = theme.neutral.foreground;
            let selection = iced::widget::text::Catalog::selection(&theme);
            let wash = Color::from_srgb(selection);
            assert!(wash.a > 0.0 && wash.a < 0.5, "{}", scheme.id);
            let editor = text_editor::message(&theme, iced::widget::text_editor::Status::Active);
            assert_eq!(editor.selection, selection);
            assert_eq!(editor.value, iced::Color::from(body));

            let page = theme.neutral.base;
            let card = theme.card.base.over(page);
            let focused = icedcn::theme::text_input::Status::Focused { is_hovered: true };
            for (field, background) in [
                (text_input::field(&theme, focused), page),
                (text_input::title(&theme, focused), card),
            ] {
                // Passing the unmodified token would let icedcn recolor the glyphs.
                assert_ne!(iced::Color::from(field.selection), selection);
                assert_eq!(field.selection, wash.over(background));
                assert_eq!(field.value, body);
            }
            for page in scheme.grounds().page {
                for under in [page, theme.card.base.over(page), hover(&theme).over(page)] {
                    let selected = wash.over(under);
                    assert_eq!(selected.l > under.l, theme.neutral.is_dark, "{}", scheme.id);
                    assert_readable(&scheme, "the selection", selected, &[under], 1.1);
                    assert_readable(&scheme, "selected text", body, &[selected], contrast::TEXT);
                }
            }
        }
    }

    #[test]
    fn selection_stays_subtle_in_a_nearly_black_composer() {
        let scheme = scheme::find("icedcn-darker").unwrap().with_gradient(true);
        let theme = Theme::from(&scheme);
        let background = theme.card.base.over(theme.neutral.base);
        let selected = Color::from_srgb(theme.selection()).over(background);
        let [r, g, b, _] = iced::Color::from(selected).into_rgba8();
        assert_eq!([r, g, b], [r; 3]);
        assert!((0x2f..=0x33).contains(&r), "{}", hex(selected));
        assert!((1.39..=1.47).contains(&contrast::ratio(selected, background)));
    }

    #[test]
    fn selection_keeps_the_accent_hue_with_soft_contrast_in_the_composer() {
        for (id, expected) in [
            ("canard", 1.39..=1.49),
            ("blood", 1.39..=1.49),
            ("paper-light", 1.69..=1.80),
        ] {
            for gradient in [false, true] {
                let scheme = scheme::find(id).unwrap().with_gradient(gradient);
                let theme = Theme::from(&scheme);
                let wash = Color::from_srgb(theme.selection());
                let card = theme.card.base.over(theme.neutral.base);
                let selected = wash.over(card);
                let ratio = contrast::ratio(selected, card);
                assert!(expected.contains(&ratio), "{id} has {ratio}");
                assert!(wash.c > 0.06, "{id}");
                assert!((wash.h - theme.primary.base.h).abs() < 5.0, "{id}");
                assert_readable(
                    &scheme,
                    "selected text",
                    theme.neutral.foreground,
                    &[selected],
                    7.0,
                );
            }
        }
    }

    #[test]
    fn names_can_be_read_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let grounds = scheme.grounds();
            for id in 0..12 {
                assert_readable(&scheme, "a name", peer(&theme, id), &grounds.all, 3.0);
                let fill = peer_fill(&theme, id);
                assert_readable(&scheme, "initials", Color::WHITE, &[fill], 3.0);
            }
            let card = theme.card.base;
            let cards = grounds.page.iter().map(|page| card.over(*page));
            let behind: Vec<Color> = grounds.all.iter().copied().chain(cards).collect();
            for rank in Rank::ALL {
                let color = super::rank(&theme, rank);
                assert_readable(&scheme, rank.label(), color, &behind, 3.0);
            }
        }
    }

    /// Colors of channels, some of them hard to see in a light or a dark theme.
    const CHANNELS: [[u8; 3]; 7] = [
        [0x00, 0x00, 0x00],
        [0xff, 0xff, 0xff],
        [0x80, 0x80, 0x80],
        [0x0b, 0x1d, 0x8f],
        [0xf5, 0xe6, 0x3d],
        [0x76, 0xce, 0x90],
        [0xc2, 0x3a, 0x3a],
    ];

    #[test]
    fn a_channel_icon_of_any_color_can_be_seen_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let grounds = scheme.grounds();
            let popover = theme.popover.base;
            let clear = Color::TRANSPARENT;
            let row = [clear, hover(&theme), theme.sidebar.accent.base];
            let page = [clear, hover(&theme), theme.muted.base, bar(&theme)];
            let over = |under: &[Color], fills: &[Color]| -> Vec<Color> {
                let fills = fills.iter();
                fills
                    .flat_map(|fill| under.iter().map(|under| fill.over(*under)))
                    .collect()
            };
            let mut behind = over(&grounds.sidebar, &row);
            behind.extend(over(&grounds.page, &page));
            behind.extend([popover, hover(&theme).over(popover)]);
            for color in CHANNELS {
                let icon = channel::icon(&theme, color);
                assert_readable(&scheme, "a channel icon", icon, &behind, 3.0);
            }
        }
    }

    #[test]
    fn a_channel_and_a_topic_can_be_read_on_their_fill_in_every_theme() {
        let color_of = |background: Option<iced::Background>| match background {
            Some(iced::Background::Color(color)) => Color::from_srgb(color),
            _ => panic!("there is no plain background"),
        };
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let page = scheme.grounds().page;
            let topic = color_of(container::chip(&theme).background.map(Into::into));
            for color in CHANNELS {
                let icon = channel::Fill::new(&theme, color).icon;
                let name = button::link(color)(&theme, Status::Active).text_color;
                for status in [Status::Active, Status::Hovered, Status::Pressed] {
                    let fill = color_of(button::source(color)(&theme, status).background);
                    let link = button::link(color)(&theme, status);
                    let over = |part: Color| -> Vec<Color> {
                        let grounds = page.iter().map(|page| fill.over(*page));
                        grounds.map(|ground| part.over(ground)).collect()
                    };
                    let plain = over(Color::TRANSPARENT);
                    let linked = over(color_of(link.background));
                    let title = theme.sidebar.foreground;
                    let check = |what, color, grounds: &[Color], needed| {
                        assert_readable(&scheme, what, color, grounds, needed);
                    };
                    check("a channel's name", Color::from_srgb(name), &plain, 4.5);
                    let hovered = Color::from_srgb(link.text_color);
                    check("a channel under the pointer", hovered, &linked, 4.5);
                    check("a topic", title, &plain, 4.5);
                    check("a topic under the pointer", title, &over(topic), 4.5);
                    check("a filled channel's icon", icon, &plain, 3.0);
                    check("an icon under the pointer", icon, &linked, 3.0);
                }
            }
        }
    }

    fn hex(color: Color) -> String {
        let [red, green, blue, _] = iced::Color::from(color).into_rgba8();
        format!("#{red:02x}{green:02x}{blue:02x}")
    }

    #[test]
    fn blood_keeps_hemoglobins_surfaces_selection_and_syntax() {
        let scheme = scheme::find("blood").unwrap();
        let (theme, palette) = scheme.build();
        assert_eq!(hex(theme.sidebar.background), "#0f0f0f");
        assert_eq!(hex(theme.neutral.base), "#0a0a0a");
        assert_eq!(hex(theme.neutral.foreground), "#e3e1dd");
        assert_eq!(hex(theme.card.base), "#161616");
        assert_eq!(hex(theme.primary.base), "#dc1f3a");
        let wash = theme.marks.color;
        assert_eq!(
            iced::Color::from(wash).into_rgba8(),
            [0xdc, 0x1f, 0x3a, 0x59]
        );
        assert_eq!(
            theme.sidebar.accent.base,
            wash.over(theme.sidebar.background)
        );
        for (kind, expected) in [
            (code::Kind::Keyword, "#dc1f3a"),
            (code::Kind::Function, "#ffffff"),
            (code::Kind::Type, "#a8a195"),
            (code::Kind::String, "#d1bc8c"),
            (code::Kind::Punctuation, "#686868"),
        ] {
            assert_eq!(hex(palette.get(kind).unwrap()), expected);
        }
    }

    #[test]
    fn the_theme_of_the_app_has_the_colors_that_were_measured() {
        let near = |found: Color, wanted: (u8, u8, u8)| {
            let [red, green, blue, _] = iced::Color::from(found).into_rgba8();
            let is_near = [(red, wanted.0), (green, wanted.1), (blue, wanted.2)]
                .into_iter()
                .all(|(found, wanted)| found.abs_diff(wanted) <= 2);
            assert!(is_near, "{} is not {wanted:?}", hex(found));
        };
        let scheme = scheme::find("canard").unwrap();
        let grounds = scheme.grounds();
        for (points, top, bottom) in [
            (
                &backdrop::points(scheme.window()),
                (0x14, 0x30, 0x40),
                (0x09, 0x19, 0x1e),
            ),
            (&grounds.sidebar, (0x11, 0x2a, 0x37), (0x08, 0x16, 0x1a)),
            (&grounds.page, (0x0f, 0x25, 0x31), (0x07, 0x13, 0x17)),
        ] {
            near(points[0], top);
            near(points[points.len() - 1], bottom);
        }
    }

    #[test]
    fn the_theme_of_the_app_is_the_same_with_the_gradient_on() {
        let scheme = scheme::find("canard").unwrap().with_gradient(true);
        assert_eq!(
            scheme.window(),
            [
                icedcn::oklch(0.2954, 0.0447, 236.07),
                icedcn::oklch(0.2019, 0.0238, 220.34)
            ]
        );
        assert_eq!(scheme.angle(), backdrop::Direction::Down.angle());
        let overlay = |strength| Color::BLACK.alpha(strength);
        let theme = Theme::from(&scheme);
        assert_eq!(theme.info.tint_text, overlay(0.13));
        assert_eq!(theme.info.ring, overlay(0.235));
    }

    #[test]
    fn a_gradient_is_computed_as_in_the_theme_of_the_app() {
        let canard = scheme::find("canard").unwrap();
        for id in ["dark", "midnight", "paper-dark", "classic-dracula"] {
            let scheme = scheme::find(id).unwrap().with_gradient(true);
            assert!(scheme.is_gradient());
            assert_eq!(scheme.angle(), canard.angle());
            let step = |scheme: &Scheme| scheme.window()[0].l - scheme.window()[1].l;
            assert!((step(&scheme) - step(&canard)).abs() < 0.001, "{id}");
            let [theme, model] = [&scheme, &canard].map(Theme::from);
            assert_eq!(theme.info.tint_text, model.info.tint_text);
            assert_eq!(theme.info.ring, model.info.ring);
        }
        for scheme in Family::ALL.into_iter().flat_map(Family::schemes) {
            let is_blended = !scheme.is_gradient();
            let scheme = scheme.clone().with_gradient(true);
            let grounds = scheme.grounds();
            let middle = |colors: &[Color]| colors[colors.len() / 2].l;
            let panes = [
                middle(&backdrop::points(scheme.window())),
                middle(&grounds.sidebar),
                middle(&grounds.page),
            ];
            if is_blended {
                let is_stepped = match scheme.mode {
                    Mode::Dark => panes.is_sorted_by(|a, b| a > b),
                    Mode::Light => panes.is_sorted(),
                };
                assert!(is_stepped, "{}: {panes:?}", scheme.id);
            }
        }
    }

    #[test]
    fn a_theme_keeps_its_colors_in_a_gradient() {
        let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
        for flat in built_in.filter(|it| !it.is_gradient()) {
            let blended = flat.clone().with_gradient(true);
            assert!(blended.is_gradient() && blended.clone().with_gradient(true) == blended);
            assert_eq!(flat.clone().with_gradient(false), *flat);
            let lightness =
                |colors: &[Color]| -> Vec<f32> { colors.iter().map(|color| color.l).collect() };
            let [ground, page] = [flat, &blended].map(|it| lightness(&it.grounds().page));
            assert!(page.is_sorted_by(|a, b| a >= b), "{} gets darker", flat.id);
            let drop = page[0] - page[page.len() - 1];
            assert!((0.02..0.09).contains(&drop), "{}: {drop}", flat.id);
            let middle = page[page.len() / 2];
            assert!((middle - ground[0]).abs() < 0.025, "{}: {middle}", flat.id);

            let [before, after] = [flat, &blended].map(Theme::from);
            assert_eq!(before.primary.base, after.primary.base);
            let rise = (before.popover.base.l - after.popover.base.l).abs();
            assert!(rise < 0.02, "{}: {rise}", flat.id);
        }
    }

    #[test]
    fn a_colorful_theme_is_there_without_its_gradient() {
        let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
        for scheme in built_in.filter(|it| it.is_gradient()) {
            assert_eq!(scheme.clone().with_gradient(true), *scheme);
            let flat = scheme.clone().with_gradient(false);
            assert!(!flat.is_gradient());
            let grounds = flat.grounds();
            let apart = (grounds.page[0].l - grounds.sidebar[0].l).abs();
            assert!(apart > 0.01, "{}: {apart}", scheme.id);
        }
    }

    #[test]
    fn a_window_has_exactly_the_colors_chosen_for_it() {
        let mut custom = Custom::new(Mode::Dark);
        for (part, text) in [(Part::First, "#1e475d"), (Part::Second, "#0e262e")] {
            custom.set(part, custom.tint(part).with_hex(text).unwrap());
        }
        let scheme = Scheme::from(custom);
        assert_eq!(hex(scheme.window()[0]), "#1e475d");
        assert_eq!(hex(scheme.window()[1]), "#0e262e");
    }

    /// Whether the average lightness of the window colors fits the mode.
    fn fits(custom: &Custom) -> bool {
        let last = custom.second.unwrap_or(custom.first);
        let average = custom.first.lightness().midpoint(last.lightness());
        match custom.mode {
            Mode::Dark => average < 0.6801,
            Mode::Light => average > 0.5999,
        }
    }

    #[test]
    fn a_dark_custom_theme_stays_dark_and_a_light_one_light() {
        let steps = [0.0, 0.2, 0.5, 0.6, 0.64, 0.68, 0.8, 1.0];
        let pairs = steps.map(|first| steps.map(|second| [first, second]));
        for (mode, pair) in Mode::ALL
            .into_iter()
            .flat_map(|mode| pairs.as_flattened().iter().map(move |pair| (mode, *pair)))
        {
            let [first, second] = pair.map(|lightness| Tint::new(40.0, 0.7, lightness));
            let mut custom = Custom::new(mode);
            for (part, picked) in [(Part::First, first), (Part::Second, second)] {
                custom.set(part, picked);
                let tint = custom.tint(part);
                assert!(fits(&custom), "{custom:?}");
                assert_eq!((tint.hue(), tint.strength()), (40.0, 0.7));
                // Setting it again changes nothing, so the picker doesn't jump
                // while a color is dragged beyond the limit.
                let before = custom;
                custom.set(part, picked);
                assert_eq!(custom, before);
                custom.set(part, tint);
                assert_eq!(custom, before);
            }
            assert_eq!(custom.limited(), custom);
            for part in [Part::First, Part::Second] {
                let mut custom = custom;
                custom.reset(part);
                assert!(fits(&custom) && !custom.is_set(part), "{custom:?}");
                // Add a second color again.
                custom.set(Part::Second, custom.tint(Part::Second));
                assert!(fits(&custom), "{custom:?}");
            }
            let any = Custom {
                first,
                second: Some(second),
                ..Custom::new(mode)
            };
            assert!(fits(&any.limited()), "{any:?}");
            assert!(!fits(&any) || any.limited() == any);
        }
    }

    #[test]
    fn the_accent_goes_with_the_first_color_until_it_is_chosen() {
        let mut custom = Custom::new(Mode::Dark);
        let hue = |custom: &Custom| custom.tint(Part::Accent).hue();
        custom.set(Part::First, custom.first.with_hue(100.0));
        assert_eq!(hue(&custom), 112.0);
        custom.set(Part::Accent, Tint::new(20.0, 0.8, 0.6));
        custom.set(Part::First, custom.first.with_hue(200.0));
        assert_eq!(hue(&custom), 20.0);
        custom.reset(Part::Accent);
        assert_eq!(hue(&custom), 212.0);
    }

    #[test]
    fn text_and_the_other_colors_are_as_usual_until_they_are_chosen() {
        let mut custom = Custom::new(Mode::Dark);
        let design = |custom: Custom| Theme::from(&Scheme::from(custom)).design().clone();
        let before = design(custom);
        let blue = Tint::new(250.0, 0.6, 0.8);
        for part in [Part::Text, Part::Green, Part::Yellow, Part::Red] {
            assert!(!custom.is_set(part));
            custom.set(part, blue);
            assert_eq!((custom.is_set(part), custom.tint(part)), (true, blue));
        }
        let after = design(custom);
        for (color, role) in [
            (after.neutral.foreground, before.neutral.foreground),
            (after.success.base, before.success.base),
            (after.warning.base, before.warning.base),
            (after.destructive.base, before.destructive.base),
        ] {
            assert!((color.h - 250.0).abs() < 1.0 && color != role);
        }
        for part in [Part::Text, Part::Green, Part::Yellow, Part::Red] {
            custom.reset(part);
        }
        let again = design(custom);
        assert!(again.neutral == before.neutral && again.success == before.success);
        assert_eq!(custom, Custom::new(Mode::Dark));
    }

    #[test]
    fn a_theme_can_be_copied_to_go_on_from_it() {
        let built_in = Family::ALL.into_iter().flat_map(Family::schemes);
        let copies = built_in.flat_map(|it| {
            [
                it.clone().with_gradient(false),
                it.clone().with_gradient(true),
            ]
        });
        for scheme in copies {
            let custom = Custom::of(&scheme);
            assert!(custom.is_untouched());
            assert_eq!(custom.limited(), custom);
            let copy = Scheme::from(custom);
            assert_eq!(copy.mode, scheme.mode);
            assert_eq!(copy.is_gradient(), scheme.is_gradient());
            let page = |scheme: &Scheme| scheme.grounds().page[0];
            let (from, to) = (page(&scheme), page(&copy));
            // A light page can get lighter, since its color covers more of the
            // window's.
            let most = if scheme.mode == Mode::Light {
                0.06
            } else {
                0.03
            };
            assert!((from.l - to.l).abs() < most, "{}", scheme.id);
        }
        let mut custom = Custom::of(&scheme::DARK);
        custom.set(Part::Red, Tint::new(10.0, 0.5, 0.5));
        assert!(!custom.is_untouched());
    }

    #[test]
    fn surfaces_step_up_from_the_window_to_floating_panels() {
        for scheme in [scheme::ASH, scheme::DARK, scheme::MIDNIGHT] {
            let theme = Theme::from(&scheme);
            let steps = [
                theme.sidebar.background,
                theme.neutral.base,
                theme.card.base,
                theme.popover.base,
            ];
            assert!(steps.windows(2).all(|pair| pair[0].l < pair[1].l));
        }
    }

    #[test]
    fn the_open_section_stands_out_from_its_panel_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let open = button::section(true)(&theme, Status::Active);
            let Some(iced::Background::Color(fill)) = open.background else {
                panic!("an open section has one color");
            };
            let panel = theme.popover.base;
            let step = (Color::from_srgb(fill).over(panel).l - panel.l).abs();
            // A third of this step is too small to see.
            assert!(step > 0.038, "{} has a step of {step}", scheme.id);
            assert_readable(
                &scheme,
                "the open section",
                theme.neutral.foreground,
                &[Color::from_srgb(fill).over(panel)],
                4.5,
            );
        }
    }

    #[test]
    fn a_filled_button_changes_under_the_pointer_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            for style in [button::primary, button::danger] {
                let look = |status| {
                    let style = style(&theme, status);
                    let Some(iced::Background::Color(fill)) = style.background else {
                        panic!("a filled button has one color");
                    };
                    (fill, Color::from_srgb(style.text_color))
                };
                let (fill, text) = look(Status::Active);
                let (hovered, _) = look(Status::Hovered);
                let steps = [hovered.r - fill.r, hovered.g - fill.g, hovered.b - fill.b];
                let step = steps.map(f32::abs).into_iter().fold(0.0, f32::max);
                assert!(step > 0.03, "{} has a step of {step}", scheme.id);
                // The text stays readable, or at least as readable as before.
                let needed = contrast::ratio(text, Color::from_srgb(fill)).min(4.5) - 0.01;
                let ground = Color::from_srgb(hovered);
                assert_readable(&scheme, "a button", text, &[ground], needed);
            }
        }
    }

    #[test]
    fn the_bar_above_a_page_is_a_little_darker_in_every_theme() {
        for scheme in schemes() {
            let theme = Theme::from(&scheme);
            let page = scheme.grounds().page[0];
            let step = page.l - bar(&theme).over(page).l;
            assert!((0.0..0.03).contains(&step), "{}: {step}", scheme.id);
        }
        // As it was measured.
        let canard = scheme::find("canard").unwrap();
        let page = scheme::Tint::new(0.0, 0.0, 0.0)
            .with_hex("#102531")
            .unwrap();
        let found = hex(bar(&Theme::from(&canard)).over(page.color()));
        assert!(
            ["#0e212c", "#0e212b", "#0f212c"].contains(&found.as_str()),
            "{found}"
        );
    }

    #[test]
    fn a_person_keeps_their_color() {
        let theme = Theme::from(&scheme::DARK);
        assert_eq!(peer(&theme, 7), peer(&theme, 7));
        assert_ne!(peer(&theme, 7), peer(&theme, 8));
    }
}
