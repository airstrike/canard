//! Which theme the app is drawn in.

use ui::component::swatch::{swatch, swatches};
use ui::component::{color, menu, settings, tabs};
use ui::content::markdown;
use ui::theme::code;
use ui::theme::scheme::{Family, Group, Mode, Part, Scheme};
use ui::{Element, Widget};

use super::{Row, row};
use crate::app::name;
use crate::appearance::{self, Choice, Pick};

/// A color of one's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// In the theme of the app.
    Theme(Part),
    /// In code.
    Code(code::Part),
}

/// A little code to see the colors on.
pub(super) struct Sample(markdown::Content);

impl Default for Sample {
    fn default() -> Self {
        Self(markdown::parse(
            "```rust\n\
            // Counts the ducks that are awake.\n\
            pub fn awake(pond: &Pond) -> usize {\n    \
                let name = \"mallard\";\n    \
                pond.ducks(name).filter(|duck| duck.hour < 22).count()\n\
            }\n\
            ```",
        ))
    }
}

/// What is open on the page.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Opened {
    /// The tab of themes, if not the one with the theme in use.
    pub(super) family: Option<Family>,
    /// The color that is being picked.
    pub(super) picking: Option<Picked>,
    /// Whether all colors of one's own theme are there to be picked.
    pub(super) has_more: bool,
}

/// The rows of the page. A search goes through all tabs.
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
    if family == Family::Classic || !query.is_empty() {
        let gradient = row(
            "gradient classic themes blend smooth",
            settings::setting("Gradient").control(settings::switch(
                state.blends_classic,
                appearance::Message::Blending,
            )),
        );
        rows.push(gradient.map(super::Message::Appearance));
    }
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

/// The themes of a family in two rows. It is the same whether the theme follows
/// the device, except that then one of each row is in use.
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
        // The one in use may be in the other tab.
        let elsewhere = current.filter(|pick| pick.family() != family);
        let heading = match elsewhere.and_then(|pick| pick.scheme(state.custom)) {
            Some(scheme) => format!("{} \u{b7} {}", group.name(), scheme.name),
            None => group.name().to_owned(),
        };
        let here = current.filter(|pick| pick.family() == family && **pick != Pick::Custom);
        let tiles = swatches(tiles.collect());
        row(
            format!("{} {}", group.name(), words(family, &group.schemes)),
            match here {
                Some(pick) => settings::group_with(heading, customize(state, pick), tiles),
                None => settings::group(heading, tiles),
            },
        )
    })
}

/// What makes a copy of a theme to change. It asks first where that would take
/// the place of colors that someone chose.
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

/// What a search finds these themes by.
fn words<'a>(family: Family, schemes: impl IntoIterator<Item = &'a Scheme>) -> String {
    let names = schemes.into_iter().flat_map(|scheme| {
        let kind = scheme.is_gradient().then_some("gradient");
        [Some(scheme.name), kind].into_iter().flatten()
    });
    let words: Vec<&str> = std::iter::once(family.name()).chain(names).collect();
    words.join(" ")
}

/// The theme of one's own, with the colors it is made of beside it.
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

/// The colors of code, with a sample of them and, for one's own, their chips.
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
    let sample = markdown::view(&sample.0, state.theme(), Vec::new(), false, |link| {
        // The sample has none.
        super::Message::Search(link.to_string())
    });
    let mut below = vec![sample];
    if *current == Choice::Custom {
        let chips = code::Part::ALL.map(|part| {
            let own = state.code.saved.custom.get(part);
            let tint = own.unwrap_or_else(|| code::tint(state.theme(), part));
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
