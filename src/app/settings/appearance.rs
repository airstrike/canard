//! The settings page for the themes and colors of the app.

use ui::component::swatch::{swatch, swatches};
use ui::component::{color, menu, settings, tabs};
use ui::content::markdown;
use ui::theme::code;
use ui::theme::scheme::{Family, Group, Mode, Part, Scheme};
use ui::{Element, Widget};

use super::{Row, row};
use crate::app::name;
use crate::appearance::{self, Choice, Pick};

/// A color that the user can change with a color picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// A color of the custom theme.
    Theme(Part),
    /// A color of the custom code theme.
    Code(code::Part),
}

/// A code sample that shows the colors of the code theme.
pub(super) struct Sample(markdown::Content);

impl Default for Sample {
    fn default() -> Self {
        Self(markdown::parse(
            r#"```rust
impl Pond {
    // Counts the ducks that are awake.
    pub fn awake(&self, hour: u8) -> usize {
        let name: String = "mallard".into();
        println!("{name} is up at {hour}");
        self.ducks(name).filter(|duck| duck.hour < 22).count()
    }
}
```"#,
        ))
    }
}

/// Which tab and color picker are open on the page.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Opened {
    /// The selected tab of themes. `None` is the tab with the current theme.
    pub(super) family: Option<Family>,
    /// The color whose picker is open.
    pub(super) picking: Option<Picked>,
    /// Whether all colors of the custom theme are shown.
    pub(super) has_more: bool,
}

/// The rows of the page. While the user searches with a `query`, the themes of
/// all tabs are included.
pub(super) fn rows<'a>(
    state: &'a appearance::State,
    opened: Opened,
    sample: &'a Sample,
    query: &str,
) -> Vec<Row<'a, super::Message>> {
    let device = row(
        "same as device system light dark mode theme",
        settings::setting("Same as Device").control(settings::switch(
            state.choice == Choice::Device,
            appearance::Message::FollowDevice,
        )),
    );
    let own = row(
        "your own theme custom colors accent gradient text status green yellow red reset hex",
        own(state, opened),
    );
    let people = row(
        "colorful names people color role",
        settings::setting("Colorful Names").control(settings::switch(
            state.names == name::Style::Colorful,
            |is_on| {
                let names = if is_on {
                    name::Style::Colorful
                } else {
                    name::Style::Plain
                };
                appearance::Message::Names(names)
            },
        )),
    );
    let family = opened.family.unwrap_or_else(|| state.current().family());
    let themes = |family| themes(state, family).map(|row| row.map(super::Message::Appearance));

    let mut rows = vec![device.map(super::Message::Appearance)];
    if query.is_empty() {
        let tab = |it: Family| (it.name(), it == family, super::Message::Themes(it));
        rows.push(row("themes", tabs::tabs(Family::ALL.map(tab))));
        rows.extend(themes(family));
    } else {
        rows.extend(Family::ALL.into_iter().flat_map(themes));
    }
    let gradient = row(
        "gradient themes blend smooth",
        settings::setting("Gradient").control(settings::switch(
            state.has_gradient,
            appearance::Message::Gradient,
        )),
    );
    rows.push(gradient.map(super::Message::Appearance));
    if family == Family::Canard || !query.is_empty() {
        rows.push(own);
    }
    rows.push(row(
        "code theme syntax highlighting colors",
        code_theme(state, opened.picking, sample),
    ));
    rows.push(people.map(super::Message::Appearance));
    rows
}

/// The themes of a family in two rows, one for each mode. If the theme follows
/// the device, one theme in each row is selected. The rows are otherwise the
/// same.
fn themes<'a>(state: &appearance::State, family: Family) -> [Row<'a, appearance::Message>; 2] {
    family.groups().each_ref().map(|group: &Group| {
        let current = state.picked(group.mode);
        let tiles = group.schemes.iter().map(|scheme| {
            let pick = Pick::from(scheme);
            let is_active = current == Some(&pick);
            swatch(
                &state.shown(scheme.clone()),
                is_active,
                state.choosing(pick),
            )
        });
        // The selected theme may be in another tab. Its name is then in the
        // heading.
        let elsewhere = current.filter(|pick| pick.family() != family);
        let heading = match elsewhere.and_then(|pick| pick.scheme(state.custom)) {
            Some(scheme) => format!("{} \u{b7} {}", group.name(), scheme.name),
            None => group.name().to_owned(),
        };
        let here = current.filter(|pick| pick.family() == family && **pick != Pick::Custom);
        let tiles = swatches(tiles.collect());
        row(
            format!("{} {}", group.name(), words(state, family, &group.schemes)),
            match here {
                Some(pick) => settings::group_with(heading, customize(state, pick), tiles),
                None => settings::group(heading, tiles),
            },
        )
    })
}

/// The button that copies a theme to the custom theme. It asks first if the
/// custom theme has colors that the user chose, because they are replaced.
fn customize<'a>(state: &appearance::State, pick: &Pick) -> Element<'a, appearance::Message> {
    const LABEL: &str = "Customize";

    let customize = appearance::Message::Customize(pick.clone());
    if state.custom.is_untouched() {
        return settings::action(LABEL).on_press(customize).into();
    }
    menu::menu(
        |_| settings::action(LABEL),
        vec![
            vec![menu::note("The colors of your Custom theme will be lost.")],
            vec![menu::plain("Replace Custom", customize).danger()],
        ],
    )
}

/// The text that a search matches for these themes.
fn words(state: &appearance::State, family: Family, schemes: &[Scheme]) -> String {
    let kind = state.has_gradient.then_some("gradient");
    let names = schemes.iter().map(|scheme| scheme.name);
    let words: Vec<&str> = std::iter::once(family.name())
        .chain(kind)
        .chain(names)
        .collect();
    words.join(" ")
}

/// The custom theme, with its colors beside it.
fn own(state: &appearance::State, opened: Opened) -> Element<'_, super::Message> {
    let custom = state.custom;
    let is_active = state.picked(custom.mode) == Some(&Pick::Custom);
    let theme = Scheme::from(custom);
    let tile = swatch(&theme, is_active, state.choosing(Pick::Custom));
    let tile = tile.map(super::Message::Appearance).boxed();

    let color = |name, part: Part, action| {
        color::chip(color::Color {
            name,
            tint: custom.tint(part),
            typed: state.typed(part),
            is_open: opened.picking == Some(Picked::Theme(part)),
            action,
        })
        .map(move |event| {
            super::Message::Appearance(match event {
                color::Event::Open(is_open) => {
                    let part = Picked::Theme(part);
                    return super::Message::Pick { part, is_open };
                }
                color::Event::To(tint) => appearance::Message::Tint(part, tint),
                color::Event::Done => appearance::Message::Settled,
                color::Event::Typed(text) => appearance::Message::Hex(part, text),
                color::Event::Acted => appearance::Message::Reset(part),
            })
        })
        .boxed()
    };
    let reset = |part| custom.is_set(part).then_some("Reset");
    let second = match custom.second {
        Some(_) => color("Second Color", Part::Second, Some("Remove")),
        None => color::add(
            "Add a Second Color",
            super::Message::Appearance(appearance::Message::Blend),
        ),
    };
    let mut chips = vec![
        color("Color", Part::First, reset(Part::First)),
        second,
        color("Accent", Part::Accent, reset(Part::Accent)),
    ];
    if opened.has_more {
        let more = [
            ("Text", Part::Text),
            ("Green", Part::Green),
            ("Yellow", Part::Yellow),
            ("Red", Part::Red),
        ];
        chips.extend(more.map(|(name, part)| color(name, part, reset(part))));
    }
    let more = super::Message::More(!opened.has_more);
    chips.push(color::more(opened.has_more, more));
    settings::group(theme.name, color::beside(tile, chips))
}

/// The choice of the code theme, with a code sample and, for the custom one,
/// its colors.
fn code_theme<'a>(
    state: &'a appearance::State,
    picking: Option<Picked>,
    sample: &'a Sample,
) -> Element<'a, super::Message> {
    use appearance::code::Choice;

    const MATCH: &str = "Match Theme";
    const CUSTOM: &str = "Custom";

    let wrap = |message| super::Message::Appearance(appearance::Message::Code(message));
    let current = &state.code.saved.choice;
    let item = |name, choice: Choice| {
        let is_chosen = *current == choice;
        menu::plain(name, wrap(appearance::code::Message::Choose(choice))).chosen(is_chosen)
    };
    let published = |mode| {
        let themes = code::PUBLISHED.iter().filter(|it| it.mode == mode);
        themes
            .map(|it| item(it.name, Choice::Published(it.id.into())))
            .collect()
    };
    let [dark, light] = Mode::ALL.map(published);
    let name = match current {
        Choice::Match => MATCH,
        Choice::Custom => CUSTOM,
        Choice::Published(id) => code::find(id).map_or(MATCH, |it| it.name),
    };
    let choice = settings::choice(
        name,
        vec![
            vec![item(MATCH, Choice::Match)],
            dark,
            light,
            vec![item(CUSTOM, Choice::Custom)],
        ],
    );
    let sample = markdown::view(
        &sample.0,
        state.theme(),
        state.inks(),
        Vec::new(),
        false,
        |link| {
            // The sample has no links, so this is never published.
            super::Message::Search(link.to_string())
        },
    );
    let mut below = vec![sample];
    if *current == Choice::Custom {
        let chips = code::Part::ALL.map(|part| {
            let own = state.code.saved.custom.get(part);
            let tint = own.unwrap_or_else(|| code::tint(state.theme(), state.inks(), part));
            color::chip(color::Color {
                name: part.name(),
                tint,
                typed: state.code.typed(part),
                is_open: picking == Some(Picked::Code(part)),
                action: own.map(|_| "Reset"),
            })
            .map(move |event| {
                wrap(match event {
                    color::Event::Open(is_open) => {
                        let part = Picked::Code(part);
                        return super::Message::Pick { part, is_open };
                    }
                    color::Event::Done => {
                        return super::Message::Appearance(appearance::Message::Settled);
                    }
                    color::Event::To(tint) => appearance::code::Message::Tint(part, tint),
                    color::Event::Typed(text) => appearance::code::Message::Hex(part, tint, text),
                    color::Event::Acted => appearance::code::Message::Reset(part),
                })
            })
            .boxed()
        });
        below.insert(0, color::line(chips.into()));
    }
    settings::setting("Code Theme")
        .control(choice)
        .below(settings::stacked(below))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(state: &appearance::State, opened: Option<Family>, words: &str) -> usize {
        let sample = Sample::default();
        let opened = Opened {
            family: opened,
            ..Opened::default()
        };
        let rows = rows(state, opened, &sample, "").into_iter();
        rows.filter(|row| row.words.contains(words)).count()
    }

    #[test]
    fn the_rows_are_the_same_whether_the_theme_follows_the_device() {
        let mut state = appearance::State::load();
        let words = |state: &appearance::State| {
            let sample = Sample::default();
            let rows = rows(state, Opened::default(), &sample, "").into_iter();
            rows.map(|row| row.words).collect::<Vec<_>>()
        };
        let before = words(&state);
        let position = |name| before.iter().position(|it| it.contains(name)).unwrap();
        assert!(position("dark themes ") < position("light themes "));
        state.update(appearance::Message::FollowDevice(true));
        assert_eq!(words(&state), before);
    }

    #[test]
    fn the_tab_with_the_theme_in_use_is_open_at_first() {
        let mut state = appearance::State::load();
        assert_eq!(found(&state, None, "dracula"), 0);
        assert_eq!(found(&state, Some(Family::Classic), "dracula"), 1);
        assert_eq!(found(&state, Some(Family::Classic), "your own theme"), 0);

        let ferra = Pick::BuiltIn("classic-ferra".into());
        state.update(appearance::Message::Choose(Choice::Fixed(ferra)));
        assert_eq!(found(&state, None, "dracula"), 1);
        assert_eq!(found(&state, None, "embers"), 0);
        assert_eq!(found(&state, Some(Family::Canard), "embers"), 1);
    }

    #[test]
    fn a_search_goes_through_both_tabs() {
        let state = appearance::State::load();
        for words in ["dracula", "embers", "your own theme"] {
            let sample = Sample::default();
            let rows = rows(&state, Opened::default(), &sample, words).into_iter();
            let found = rows.filter(|row| row.words.contains(words)).count();
            assert_eq!(found, 1, "{words}");
        }
    }

    #[test]
    fn a_device_can_have_a_theme_of_each_tab() {
        let mut state = appearance::State::load();
        state.update(appearance::Message::FollowDevice(true));
        let pick = |id: &str| appearance::Message::Pair(Pick::BuiltIn(id.into()));
        state.update(pick("paper-light"));
        state.update(pick("classic-nord"));
        let mut names = [Mode::Light, Mode::Dark].map(|mode| {
            state.update(appearance::Message::Device(Some(mode)));
            state.theme().design().name.clone()
        });
        names.sort();
        assert_eq!(names, ["classic-nord", "paper-light"]);
    }
}
