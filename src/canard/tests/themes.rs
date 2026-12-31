//! Tests of the App, Theme and Fonts settings pages.

use std::path::PathBuf;

use ui::interaction::Id;
use ui::theme::scheme::{Family, Mode, Part};

use super::*;
use crate::panes::settings::Section;

/// The app with a built-in theme.
fn wearing(id: &str) -> Canard {
    let mut canard = canard(vec![fixture::org()]);
    let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(id.into()));
    canard
        .appearance
        .update(appearance::Message::Choose(choice));
    canard
}

fn open(canard: &mut Canard, section: Section) {
    for message in [settings::Message::Open, settings::Message::Select(section)] {
        let _ = canard.update(settings(message));
    }
}

/// Whether the theme with this name is listed.
fn offers(canard: &Canard, name: &'static str) -> bool {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.find(Id::new(name)).is_ok()
}

#[test]
fn app_theme_and_font_settings_have_separate_pages() {
    let mut canard = wearing("blood");
    open(&mut canard, Section::App);
    let chat = [
        "Colorful Names",
        "Colorful Channels",
        "Compact Chat",
        "Show Timestamps",
        "Use Software Rendering",
    ];
    let theme = ["Same as Device", "Apply Gradient", "Classic", "Code Theme"];
    let fonts = ["Interface Font", "Code Font", "Advanced", "pond-watch"];
    let check = |canard: &Canard, page: Section| {
        let mut ui = testing::view(canard.view(), WINDOW);
        for (section, labels) in [
            (Section::App, chat.as_slice()),
            (Section::Theme, &theme),
            (Section::Fonts, &fonts),
        ] {
            for label in labels {
                assert_eq!(
                    ui.find(*label).is_ok(),
                    section == page,
                    "{page:?}: {label}"
                );
            }
        }
        assert_eq!(ui.find("Font families").is_ok(), page == Section::Fonts);
        assert!(ui.find("Font size").is_err());
    };
    check(&canard, Section::App);
    press(&mut canard, "Theme");
    check(&canard, Section::Theme);
    press(&mut canard, "Fonts");
    check(&canard, Section::Fonts);
    press(&mut canard, "App");
    check(&canard, Section::App);
}

#[test]
fn opening_and_closing_advanced_keeps_the_chat_preview_above_it_in_place() {
    let mut canard = wearing("blood");
    open(&mut canard, Section::Fonts);
    for (compact, window) in [(false, (1160.0, 920.0)), (true, (720.0, 890.0))] {
        canard
            .appearance
            .update(appearance::Message::Compact(compact));
        let positions = |canard: &Canard| {
            let mut ui = testing::view(canard.view(), window);
            [
                "Font families",
                "Interface Font",
                "Code Font",
                "pond-watch",
                "Mina",
                "Jules",
                r#"log("bridge", ducks);"#,
                "Advanced",
            ]
            .map(|label| ui.find(label).unwrap().visible_bounds().unwrap())
        };
        let closed = positions(&canard);
        for pair in closed.windows(2) {
            assert!(
                pair[0].y + pair[0].height < pair[1].y,
                "{window:?} {pair:?}"
            );
        }
        let [.., last_line, heading] = closed;
        // Includes the padding below the code and the gap after the preview.
        let gap = heading.y - (last_line.y + last_line.height);
        assert!(gap >= 60.0, "{window:?} {gap}");
        press(&mut canard, "Advanced");
        assert_eq!(positions(&canard), closed);
        press(&mut canard, "Advanced");
        assert_eq!(positions(&canard), closed);
    }
}

#[test]
fn font_tabs_and_preview_stay_in_order_at_the_smallest_window_width() {
    use ui::font::typography::Field;

    let mut canard = wearing("light");
    let size = Field::InterfaceSize;
    canard
        .appearance
        .update(appearance::Message::Typography(Some((size, size.max()))));
    open(&mut canard, Section::Fonts);
    press(&mut canard, "Advanced");
    for window in [(1160.0, 920.0), (720.0, 890.0)] {
        let mut ui = testing::view(canard.view(), window);
        let mut at = |label: &'static str| ui.find(label).unwrap().bounds();
        let [interface, messages, code] = ["Interface", "Messages", "Code"].map(&mut at);
        for (left, right) in [(interface, messages), (messages, code)] {
            assert!(left.x + left.width < right.x);
            assert!((left.center_y() - right.center_y()).abs() < 1.0);
        }
        let rows = [
            at("Font families"),
            at("Interface Font"),
            at("Code Font"),
            at("pond-watch"),
            at("Advanced"),
            messages,
            at("Font size"),
            at("Weight"),
            at("Letter spacing"),
            at("Line height"),
        ];
        for pair in rows.windows(2) {
            assert!(
                pair[0].y + pair[0].height < pair[1].y,
                "{window:?} {pair:?}"
            );
        }
        testing::hover(&mut ui, window.0 / 2.0, window.1 / 2.0);
        testing::scroll(&mut ui, -6.0);
        testing::wait(&mut ui);
        assert!(ui.find("Line height").unwrap().visible_bounds().is_some());
    }
}

#[test]
fn a_theme_of_the_other_tab_is_two_clicks_away() {
    let mut canard = wearing("embers");
    open(&mut canard, Section::Theme);
    assert!(offers(&canard, "Embers") && !offers(&canard, "Ferra"));
    press(&mut canard, "Classic");
    // The selected theme is not in this tab, so the heading shows its name.
    assert!(shows(&canard, "Dark Themes \u{b7} Embers"));
    assert!(offers(&canard, "Ferra") && !offers(&canard, "Embers"));
    press(&mut canard, "Canard");
    assert!(offers(&canard, "Embers"));

    // When the settings are opened again, they show the tab with the selected
    // theme.
    press(&mut canard, "Classic");
    let _ = canard.update(settings(settings::Message::Close));
    open(&mut canard, Section::Theme);
    assert!(offers(&canard, "Embers"));
}

#[test]
fn nothing_moves_when_the_theme_follows_the_device() {
    let mut canard = wearing("embers");
    open(&mut canard, Section::Theme);
    let places = |canard: &Canard| {
        let mut ui = testing::view(canard.view(), WINDOW);
        let names = ["Canard", "Embers", "Light", "Lilac"];
        names.map(|name| ui.find(Id::new(name)).map(|it| it.bounds()).ok())
    };
    let before = places(&canard);
    assert!(before.iter().all(Option::is_some));
    canard
        .appearance
        .update(appearance::Message::FollowDevice(true));
    assert_eq!(places(&canard), before);
}

#[test]
fn one_switch_on_both_tabs_takes_the_gradient_from_all_themes() {
    let mut canard = wearing("classic-nord");
    open(&mut canard, Section::Theme);
    let blended = canard.theme();
    assert!(shows(&canard, "Apply Gradient") && canard.appearance.has_gradient);
    press(&mut canard, "Canard");
    assert!(shows(&canard, "Apply Gradient"));
    let gradient = appearance::Message::Gradient(false);
    let _ = canard.update(settings(settings::Message::Appearance(gradient)));
    assert!(canard.theme().design() != blended.design());
}

/// Click the theme or color with this name.
fn click(canard: &mut Canard, name: &'static str) {
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click(Id::new(name)).unwrap();
    let messages = ui.into_messages().collect();
    take(canard, messages);
}

/// Scroll the Theme page far enough to see the custom themes and code.
fn lower_settings(canard: &Canard) -> testing::View<'_, Message> {
    let mut ui = testing::view(canard.view(), WINDOW);
    testing::hover(&mut ui, WINDOW.0 / 2.0, WINDOW.1 / 2.0);
    testing::scroll(&mut ui, -9.0);
    testing::wait(&mut ui);
    ui.drain().for_each(drop);
    ui
}

fn take(canard: &mut Canard, messages: Vec<Message>) {
    for message in messages {
        let _ = canard.update(message);
    }
}

fn escape(canard: &mut Canard) {
    let mut ui = testing::view(canard.view(), WINDOW);
    let _ = ui.tap_key(keyboard::key::Named::Escape);
    let messages = ui.into_messages().collect();
    take(canard, messages);
}

/// The parts of the dark custom theme whose color panel is open. Only an open panel
/// has a field with the hex code.
fn picking(canard: &Canard) -> Vec<Part> {
    let mut ui = testing::view(canard.view(), WINDOW);
    let custom = canard.appearance.custom.get(Mode::Dark);
    let mut parts = vec![Part::First, Part::Second, Part::Accent];
    parts.retain(|part| ui.find(custom.tint(*part).hex().as_str()).is_ok());
    parts
}

#[test]
fn searching_for_blood_finds_it_on_either_tab() {
    let mut canard = wearing("classic-nord");
    open(&mut canard, Section::Theme);
    assert!(!offers(&canard, "Blood"));
    let _ = canard.update(settings(settings::Message::Search("blood".into())));
    assert!(offers(&canard, "Blood"));
    click(&mut canard, "Blood");
    assert_eq!(canard.theme().design().name, "blood");
}

#[test]
fn searching_for_advanced_groups_related_typography_controls_without_empty_groups() {
    let mut canard = wearing("blood");
    open(&mut canard, Section::Theme);
    let _ = canard.update(settings(settings::Message::Search("advanced".into())));
    let mut ui = testing::view(canard.view(), WINDOW);
    assert!(ui.find("Interface").is_err());
    assert!(ui.find("Messages").is_err());
    let labels = [
        "Interface Font Size",
        "Message Font Size",
        "Code Font Size",
        "Interface Font Weight",
        "Message Font Weight",
        "Code Font Weight",
        "Message Letter Spacing",
        "Code Letter Spacing",
        "Message Line Height",
        "Code Line Height",
    ];
    let rows = labels.map(|label| ui.find(label).unwrap().bounds());
    let top = rows[0].y;
    let within = rows[1].y - rows[0].y;
    for (index, pair) in rows.windows(2).enumerate() {
        let gap = pair[1].y - pair[0].y;
        assert!(gap > 0.0 && pair[0].x == pair[1].x);
        assert_eq!(gap > within + 5.0, matches!(index, 2 | 5 | 7));
    }
    drop(ui);

    let _ = canard.update(settings(settings::Message::Search("line height".into())));
    let mut ui = testing::view(canard.view(), WINDOW);
    let first = ui.find("Message Line Height").unwrap().bounds();
    assert!((first.y - top).abs() < 1.0);
    let last = ui
        .find("Code Line Height")
        .unwrap()
        .visible_bounds()
        .unwrap();
    let preview = ui.find("pond-watch").unwrap().visible_bounds().unwrap();
    assert!(last.y + last.height < preview.y);
    assert!(ui.find("Font families").is_err());
    assert!(ui.find("Code Letter Spacing").is_err());
}

#[test]
fn switching_typography_scopes_keeps_edits_and_restore_resets_all_three() {
    use ui::font::typography::{Field, Settings};

    let mut canard = wearing("blood");
    open(&mut canard, Section::Fonts);
    press(&mut canard, "Advanced");
    for label in [
        "Interface",
        "Messages",
        "Code",
        "Font size",
        "Weight",
        "Letter spacing",
        "Line height",
    ] {
        assert!(shows(&canard, label), "{label}");
    }
    assert!(!shows(&canard, "Message Font Size"));
    press(&mut canard, "+");
    assert_eq!(canard.appearance.typography.get(Field::MessageSize), 16.0);
    press(&mut canard, "Code");
    assert!(shows(&canard, "Regular"));
    press(&mut canard, "+");
    assert_eq!(canard.appearance.typography.get(Field::CodeSize), 14.0);
    press(&mut canard, "Interface");
    assert!(shows(&canard, "Font size") && shows(&canard, "Weight"));
    assert!(!shows(&canard, "Letter spacing") && !shows(&canard, "Line height"));
    press(&mut canard, "+");
    let saved = appearance::load().typography;
    assert_eq!(saved.get(Field::InterfaceSize), 15.0);
    assert_eq!(saved.get(Field::MessageSize), 16.0);
    assert_eq!(saved.get(Field::CodeSize), 14.0);
    press(&mut canard, "Advanced");
    assert!(shows(&canard, "pond-watch"));
    for hidden in ["Messages", "Interface", "Font size", "Restore all defaults"] {
        assert!(!shows(&canard, hidden), "{hidden}");
    }
    press(&mut canard, "Advanced");
    assert!(shows(&canard, "Weight") && !shows(&canard, "Line height"));
    assert_eq!(saved, canard.appearance.typography);
    press(&mut canard, "Restore all defaults");
    assert_eq!(appearance::load().typography, Settings::default());
    assert!(!shows(&canard, "Restore all defaults"));
    assert!(!shows(&canard, "Letter spacing"));
}

#[test]
fn searching_and_resetting_typography_preserves_the_selected_tab() {
    use ui::font::typography::{Field, Settings};

    let mut canard = wearing("blood");
    open(&mut canard, Section::Fonts);
    let search = |canard: &mut Canard, query: &str| {
        let _ = canard.update(settings(settings::Message::Search(query.to_owned())));
    };
    assert!(!shows(&canard, "Font size"));
    search(&mut canard, "font size");
    for role in ["Interface Font Size", "Message Font Size", "Code Font Size"] {
        assert!(shows(&canard, role));
    }
    assert!(!shows(&canard, "Code Letter Spacing"));
    press(&mut canard, "Advanced");
    assert!(!shows(&canard, "Message Font Size"));
    assert!(shows(&canard, "pond-watch"));
    search(&mut canard, "message size");
    assert!(shows(&canard, "Message Font Size"));
    search(&mut canard, "");
    assert!(!shows(&canard, "Font size"));
    press(&mut canard, "Advanced");
    press(&mut canard, "Interface");
    assert!(shows(&canard, "Font size") && !shows(&canard, "Line height"));
    search(&mut canard, "messages");
    // The App page also has settings for messages.
    press(&mut canard, "Fonts");
    for label in [
        "Message Font Size",
        "Message Font Weight",
        "Message Letter Spacing",
        "Message Line Height",
    ] {
        assert!(shows(&canard, label), "{label}");
    }
    assert!(!shows(&canard, "Code Font Size"));
    search(&mut canard, "code spacing");
    assert!(shows(&canard, "Code Letter Spacing"));
    assert!(!shows(&canard, "Message Letter Spacing"));
    assert!(!shows(&canard, "Restore all defaults"));
    press(&mut canard, "+");
    assert_eq!(canard.appearance.typography.get(Field::CodeSpacing), 0.01);
    assert_eq!(appearance::load().typography, canard.appearance.typography);
    press(&mut canard, "Restore all defaults");
    assert_eq!(appearance::load().typography, Settings::default());
    search(&mut canard, "");
    assert!(shows(&canard, "Font size") && !shows(&canard, "Line height"));
    press(&mut canard, "Theme");
    assert!(!shows(&canard, "Font size"));
    press(&mut canard, "Fonts");
    assert!(shows(&canard, "Font size") && !shows(&canard, "Line height"));
}

#[test]
fn font_family_search_keeps_one_heading_and_a_live_preview() {
    let mut canard = wearing("blood");
    open(&mut canard, Section::Fonts);
    for (query, interface, code) in [
        ("font families", true, true),
        ("google fonts", true, true),
        ("hanken grotesk", true, false),
        ("ibm plex mono", false, true),
    ] {
        let _ = canard.update(settings(settings::Message::Search(query.into())));
        let mut ui = testing::view(canard.view(), WINDOW);
        let words = testing::words(&mut ui);
        assert_eq!(
            words.iter().filter(|word| *word == "Font families").count(),
            1,
            "{query}"
        );
        assert_eq!(ui.find("Interface Font").is_ok(), interface, "{query}");
        assert_eq!(ui.find("Code Font").is_ok(), code, "{query}");
        assert!(ui.find("pond-watch").is_ok(), "{query}");
        assert!(ui.find("Advanced").is_err(), "{query}");
    }
}

#[test]
fn searching_for_weights_can_change_and_restore_just_the_code_font_weight() {
    use ui::font::typography::{Settings, Weight};

    let mut canard = wearing("blood");
    open(&mut canard, Section::Theme);
    let _ = canard.update(settings(settings::Message::Search("weight".into())));
    for name in [
        "Interface Font Weight",
        "Message Font Weight",
        "Code Font Weight",
    ] {
        assert!(shows(&canard, name));
    }
    assert!(!shows(&canard, "Message Font Size"));
    let _ = canard.update(settings(settings::Message::Search("code weight".into())));
    assert!(!shows(&canard, "Message Font Weight"));
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click("Regular").unwrap();
    testing::wait(&mut ui);
    ui.click("Bold").unwrap();
    let messages = ui.into_messages().collect();
    take(&mut canard, messages);
    let saved = appearance::load().typography;
    assert_eq!(saved.interface_weight(), Weight::Medium);
    assert_eq!(saved.message().weight, Weight::Medium);
    assert_eq!(saved.code().weight, Weight::Bold);
    assert_eq!(saved, canard.appearance.typography);
    press(&mut canard, "Restore all defaults");
    assert_eq!(appearance::load().typography, Settings::default());
    assert!(shows(&canard, "Regular"));
}

#[test]
fn a_theme_chosen_in_the_settings_applies_to_the_whole_app() {
    let mut canard = canard(vec![fixture::org()]);
    open(&mut canard, Section::Theme);
    click(&mut canard, "Lilac");
    assert_eq!(canard.theme().design().name, "lilac");
}

#[test]
fn a_color_of_ones_own_theme_is_dragged_in_a_panel_below_its_chip() {
    let mut canard = canard(vec![fixture::org()]);
    open(&mut canard, Section::Theme);
    assert_eq!(picking(&canard), []);
    click(&mut canard, "Color");
    let before = canard.appearance.custom;
    assert_eq!(picking(&canard), [Part::First]);

    let mut ui = lower_settings(&canard);
    let chip = ui.find(Id::new("Color")).unwrap().visible_bounds().unwrap();
    let (x, y) = (chip.x + 60.0, chip.y + chip.height + 100.0);
    testing::drag(&mut ui, [(x, y), (x + 100.0, y - 30.0)]);
    let messages = ui.into_messages().collect();
    take(&mut canard, messages);
    let after = canard.appearance.custom;
    assert_ne!(after.get(Mode::Dark), before.get(Mode::Dark));
    assert_eq!(after.get(Mode::Light), before.get(Mode::Light));
    let restarted = appearance::State::load();
    assert_eq!(restarted.custom, canard.appearance.custom);
    let own = appearance::Choice::Fixed(appearance::Pick::Custom(Mode::Dark));
    assert_eq!(restarted.choice, own);
}

#[test]
fn only_one_color_is_picked_at_a_time_and_escape_leaves_the_settings_open() {
    let mut canard = canard(vec![fixture::org()]);
    open(&mut canard, Section::Theme);
    click(&mut canard, "Color");
    click(&mut canard, "Accent");
    assert_eq!(picking(&canard), [Part::Accent]);
    escape(&mut canard);
    assert_eq!(picking(&canard), []);
    assert!(shows(&canard, "Dark Themes"));
    escape(&mut canard);
    assert!(!shows(&canard, "Dark Themes"));
}

#[test]
fn all_colors_of_ones_own_theme_are_there_after_one_more_click() {
    let mut canard = canard(vec![fixture::org()]);
    open(&mut canard, Section::Theme);
    assert!(offers(&canard, "Accent") && !offers(&canard, "Text"));
    click(&mut canard, "More");
    for name in ["Text", "Green", "Yellow", "Red"] {
        assert!(offers(&canard, name), "{name}");
    }
    click(&mut canard, "Less");
    assert!(!offers(&canard, "Text"));
}

#[test]
fn a_theme_is_customized_and_asks_first_only_where_work_would_be_lost() {
    let mut canard = wearing("classic-nord");
    open(&mut canard, Section::Theme);
    press(&mut canard, "Customize");
    let own = appearance::Choice::Fixed(appearance::Pick::Custom(Mode::Dark));
    assert_eq!(canard.appearance.choice, own);
    assert!(offers(&canard, "Text") && !shows(&canard, "Customize"));

    let red = appearance::Message::Hex(Mode::Dark, Part::Red, "#ff0044".into());
    canard.appearance.update(red);
    let mine = canard.appearance.custom;
    click(&mut canard, "Embers");
    let mut ui = testing::view(canard.view(), WINDOW);
    ui.click("Customize").unwrap();
    ui.click("Replace Custom Dark").unwrap();
    let messages: Vec<Message> = ui.into_messages().collect();
    assert_eq!(canard.appearance.custom, mine);
    take(&mut canard, messages);
    assert_ne!(canard.appearance.custom, mine);
    assert_eq!(canard.appearance.choice, own);
}

#[test]
fn each_custom_theme_has_its_own_colors_and_warning() {
    const TALL: (f32, f32) = (1200.0, 2000.0);

    let mut canard = canard(vec![fixture::org()]);
    let device = appearance::Message::FollowDevice(true);
    canard.appearance.update(device);
    open(&mut canard, Section::Theme);
    // Both themes have a chip with this name. This clicks that of the light one.
    let click_light = |canard: &mut Canard, name: &'static str| {
        let mut ui = lower_settings(canard);
        let chip = ui.find(Id::new(name)).unwrap().bounds();
        let tile = ui
            .find(Id::new("Custom Light"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        testing::click(&mut ui, chip.center_x(), tile.center_y());
        let messages = ui.into_messages().collect();
        take(canard, messages);
    };
    click_light(&mut canard, "Color");
    let light = canard.appearance.custom.get(Mode::Light);
    let mut ui = testing::view(canard.view(), TALL);
    assert!(ui.find(light.first.hex().as_str()).is_ok());
    drop(ui);
    escape(&mut canard);
    click_light(&mut canard, "More");
    let is_light_open = |canard: &Canard| {
        let mut ui = testing::view(canard.view(), TALL);
        let less = ui.find(Id::new("Less")).unwrap().bounds();
        let tile = ui.find(Id::new("Custom Light")).unwrap().bounds();
        (less.center_y() - tile.center_y()).abs() < 1.0
    };
    assert!(is_light_open(&canard) && offers(&canard, "More"));

    // Only the custom theme with changes of the user asks before it is replaced.
    let red = appearance::Message::Hex(Mode::Light, Part::Red, "#ff0044".into());
    canard.appearance.update(red);
    let own = appearance::Pick::Custom(Mode::Light);
    assert_eq!(canard.appearance.pair.get(Mode::Light), &own);
    let mine = canard.appearance.custom.get(Mode::Light);
    press(&mut canard, "Customize");
    let own = appearance::Pick::Custom(Mode::Dark);
    assert_eq!(canard.appearance.pair.get(Mode::Dark), &own);
    click(&mut canard, "Lilac");
    let mut ui = testing::view(canard.view(), TALL);
    ui.click("Customize").unwrap();
    assert!(
        ui.find("The colors of your Custom Light theme will be lost.")
            .is_ok()
    );
    assert!(ui.find("Replace Custom Light").is_ok());
    drop(ui);
    assert_eq!(canard.appearance.custom.get(Mode::Light), mine);
}

#[test]
fn a_menu_sets_a_separate_theme_for_code() {
    use appearance::code::Choice;

    let mut canard = wearing("light");
    open(&mut canard, Section::Theme);
    let choose = |canard: &mut Canard, from: &str, to: &str| {
        let mut ui = lower_settings(canard);
        ui.click(from).unwrap();
        ui.click(to).unwrap();
        let messages = ui.into_messages().collect();
        take(canard, messages);
    };
    let before = canard.theme().design().clone();
    choose(&mut canard, "Match Theme", "Dracula");
    let chosen = &canard.appearance.code.saved.choice;
    assert_eq!(*chosen, Choice::Published("dracula".into()));
    let theme = canard.theme();
    assert!(theme.design().code != before.code && theme.design().card == before.card);
    assert!(!offers(&canard, "Keywords"));
    choose(&mut canard, "Dracula", "Blood");
    assert_eq!(
        canard.appearance.code.saved.choice,
        Choice::Published("blood".into())
    );
    assert_eq!(canard.theme().design().card, before.card);
}

#[test]
fn a_second_color_is_removed_and_added_again() {
    let mut canard = canard(vec![fixture::org()]);
    open(&mut canard, Section::Theme);
    click(&mut canard, "Second Color");
    press(&mut canard, "Remove");
    assert_eq!(canard.appearance.custom.get(Mode::Dark).second, None);
    assert_eq!(picking(&canard), []);
    click(&mut canard, "Add a Second Color");
    assert!(canard.appearance.custom.get(Mode::Dark).second.is_some());
    assert_eq!(picking(&canard), [Part::Second]);
}

/// Saves pictures of the app in every theme, and of the page to choose them:
/// `PREVIEW=/some/folder cargo test themes::previews -- --ignored`.
///
/// `ONLY=paper` limits them to themes whose id starts with that. `WIDTH=720`
/// and `HEIGHT=1800` set the size of the window. `HOVER=Ferra` hovers that
/// theme. `CHATS=1` leaves out the settings, and `BLEND=0` turns the gradients
/// off. `COLOR=ff8800` sets the first color of Custom Dark, with its panel
/// open.
#[test]
#[ignore = "draws pictures"]
fn previews() {
    let folder = PathBuf::from(std::env::var_os("PREVIEW").unwrap());
    let only = std::env::var("ONLY").unwrap_or_default();
    let save = |name: &str, canard: &Canard, scale: u8| {
        let (view, active) = (canard.view(), canard.theme());
        let width = std::env::var("WIDTH").map_or(1200.0, |it| it.parse().unwrap());
        let height = std::env::var("HEIGHT").map_or(860.0, |it| it.parse().unwrap());
        let size = (width, height);
        let pointer = std::env::var("HOVER").ok().map(|name| {
            let found = testing::view(canard.view(), size).find(Id::from(name));
            let center = found.map(|it| it.bounds().center());
            center.map_or((0.0, 0.0), |it| (it.x, it.y))
        });
        let picture = testing::picture(view, size, pointer, &active, f32::from(scale));
        let path = folder.join(format!("{name}.png"));
        let (width, height) = (picture.width, picture.height);
        let format = image::ColorType::Rgba8;
        image::save_buffer(path, &picture.pixels, width, height, format).unwrap();
    };
    let schemes = Family::ALL.into_iter().flat_map(Family::schemes);
    for scheme in schemes.filter(|it| it.id.starts_with(&only)) {
        let mut canard = wearing(&scheme.id);
        if let Ok(blend) = std::env::var("BLEND") {
            let gradient = appearance::Message::Gradient(blend == "1");
            canard.appearance.update(gradient);
        }
        if let Ok(color) = std::env::var("COLOR") {
            open(&mut canard, Section::Theme);
            canard
                .appearance
                .update(appearance::Message::Hex(Mode::Dark, Part::First, color));
            canard.appearance.update(appearance::Message::Released);
            click(&mut canard, "Color");
            save("picker", &canard, 2);
            break;
        }
        save(&format!("chat-{}", scheme.id), &canard, 2);
        if std::env::var_os("CHATS").is_some() {
            continue;
        }
        open(&mut canard, Section::Theme);
        save(&format!("appearance-{}", scheme.id), &canard, 2);
        for family in Family::ALL {
            let _ = canard.update(settings(settings::Message::Themes(family)));
            let name = family.name().to_lowercase();
            save(&format!("tab-{name}-{}", scheme.id), &canard, 2);
        }
        canard
            .appearance
            .update(appearance::Message::FollowDevice(true));
        for family in Family::ALL {
            let _ = canard.update(settings(settings::Message::Themes(family)));
            let name = family.name().to_lowercase();
            save(&format!("device-{name}-{}", scheme.id), &canard, 2);
        }
    }
    let mut canard = wearing("dark");
    let page = settings::Message::Select(settings::Section::Previews);
    for message in [settings::Message::Open, page] {
        let _ = canard.update(settings(message));
    }
    save("previews", &canard, 2);
}
