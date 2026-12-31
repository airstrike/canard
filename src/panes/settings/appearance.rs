//! Chat and rendering preferences, themes and fonts.

use ui::component::settings::typography::{self, Event};
use ui::component::swatch::{swatch, swatches};
use ui::component::{avatar, color, menu, message, settings, tabs};
use ui::content::markdown;
use ui::font::typography::{Field, Settings};
use ui::interaction::sensor;
use ui::theme::code;
use ui::theme::scheme::{Custom, Family, Group, Mode, Part, Scheme};
use ui::{Element, Widget};

use super::{Row, row};
use crate::appearance::font::{self, Role};
use crate::appearance::{self, Choice, Pick};
use crate::panes::{channel, name};
use crate::tray;

/// A color that the user can change with a color picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// A color of the custom theme of this mode.
    Theme(Mode, Part),
    /// A color of the custom code theme.
    Code(code::Part),
}

/// Parse the chat and code examples once when the settings open.
pub(super) struct Sample {
    syntax: markdown::Content,
    reading: markdown::Content,
    reply: markdown::Content,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            reading: markdown::parse("The ducklings are back! 🦆\nI counted six by the bridge."),
            reply: markdown::parse(
                r#"Adding them to `pond.log`!

```rust
let ducks = 6;
log("bridge", ducks);
```"#,
            ),
            syntax: markdown::parse(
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
            ),
        }
    }
}

/// The kind of text being adjusted on the Fonts page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    Interface,
    #[default]
    Messages,
    Code,
}

impl Scope {
    const ALL: [Self; 3] = [Self::Interface, Self::Messages, Self::Code];

    fn name(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Messages => "Messages",
            Self::Code => "Code",
        }
    }

    fn fields(self) -> impl Iterator<Item = (Field, &'static str)> {
        let fields: &[Field] = match self {
            Self::Interface => &[Field::InterfaceSize, Field::InterfaceWeight],
            Self::Messages => &[
                Field::MessageSize,
                Field::MessageWeight,
                Field::MessageSpacing,
                Field::MessageHeight,
            ],
            Self::Code => &[
                Field::CodeSize,
                Field::CodeWeight,
                Field::CodeSpacing,
                Field::CodeHeight,
            ],
        };
        let labels = ["Font size", "Weight", "Letter spacing", "Line height"];
        fields.iter().copied().zip(labels)
    }
}

/// Which tab and color picker are open on the page.
#[derive(Debug, Clone, Default)]
pub(super) struct Opened {
    /// The selected tab of themes. `None` is the tab with the current theme.
    pub(super) family: Option<Family>,
    /// The color whose picker is open.
    pub(super) picking: Option<Picked>,
    /// The modes whose custom theme shows all of its colors.
    more: Vec<Mode>,
    /// Filtering settings leaves the selected Fonts tab intact.
    pub(super) scope: Scope,
    /// Collapsing search results does not change the ordinary Fonts page.
    pub(super) advanced: bool,
    pub(super) hides_matches: bool,
    /// Keep the number as typed, including unfinished decimals.
    pub(super) draft: Option<(Field, String)>,
}

impl Opened {
    /// Apply valid numbers live. Wait until blur or Enter to clamp an
    /// out-of-range value, so a leading digit can still be typed.
    pub(super) fn edit(&mut self, event: Event) -> Option<appearance::Message> {
        let (field, value) = match event {
            Event::Typed(field, text) => {
                let value = number(&text);
                self.draft = Some((field, text));
                (
                    field,
                    value.filter(|value| (field.min()..=field.max()).contains(value))?,
                )
            }
            Event::Done(field) => {
                let (_, text) = self.draft.take_if(|(active, _)| *active == field)?;
                (field, number(&text)?)
            }
            Event::Set(field, value) => {
                self.draft = None;
                (field, value)
            }
            Event::Restore => {
                self.draft = None;
                return Some(appearance::Message::Typography(None));
            }
        };
        Some(appearance::Message::Typography(Some((field, value))))
    }

    /// Show all colors of the custom theme of this mode, or only the main ones.
    pub(super) fn show_more(&mut self, mode: Mode, is_open: bool) {
        self.more.retain(|it| *it != mode);
        if is_open {
            self.more.push(mode);
        }
    }
}

fn number(text: &str) -> Option<f32> {
    let value = text.trim().replace(',', ".").parse::<f32>().ok()?;
    value.is_finite().then_some((value * 100.0).round() / 100.0)
}

/// The rows of the App page.
pub(super) fn app<'a, Message: 'static>(
    state: &'a appearance::State,
    tray: &'a tray::State,
    on_change: impl Fn(appearance::Message) -> Message + Copy + 'a,
    on_tray: impl Fn(tray::Message) -> Message + 'a,
) -> impl Iterator<Item = Row<'a, Message>> {
    let people = settings::setting("Colorful Names").control(settings::switch(
        state.names == name::Style::Colorful,
        |is_on| {
            let names = if is_on {
                name::Style::Colorful
            } else {
                name::Style::Plain
            };
            appearance::Message::Names(names)
        },
    ));
    let people = row(
        "chat colorful names people color role",
        settings::group("Chat", people.into()),
    );
    let channels = row(
        "chat colorful channels icons color",
        settings::setting("Colorful Channels").control(settings::switch(
            state.channels == channel::Style::Colorful,
            |is_on| {
                let channels = if is_on {
                    channel::Style::Colorful
                } else {
                    channel::Style::Plain
                };
                appearance::Message::Channels(channels)
            },
        )),
    );
    let compact = row(
        "compact chat layout messages hide avatars sender irc",
        settings::setting("Compact Chat")
            .description("Hide avatars and put the sender beside each message.")
            .control(settings::switch(
                state.is_compact,
                appearance::Message::Compact,
            )),
    );
    let timestamps = row(
        "show timestamps time clock messages hide hover chat",
        settings::setting("Show Timestamps")
            .description("When off, hover over a message to see the time.")
            .control(settings::switch(
                !state.hides_timestamps,
                appearance::Message::Timestamps,
            )),
    );
    let window = tray::HAS_ICON.then(|| {
        let keep = settings::setting("Keep Running in Menu Bar")
            .description("Canard stays open when you close its window.")
            .control(settings::switch(tray.is_shown(), tray::Message::Show));
        row(
            "window keep running in menu bar tray icon background close quit",
            settings::group("Window", keep.into()),
        )
    });
    let renderer = settings::setting("Use Software Rendering")
        .description(if state.renderer_failed {
            "Couldn't switch renderers. Canard kept the previous setting."
        } else {
            "Use the CPU to draw the app if you have trouble with GPU graphics."
        })
        .control(settings::switch(
            state.uses_software,
            appearance::Message::Software,
        ));
    let software = row(
        "use software rendering renderer cpu gpu graphics hardware acceleration",
        settings::group("Rendering", renderer.into()),
    );
    [people, channels, compact, timestamps]
        .map(|row| row.map(on_change))
        .into_iter()
        .chain(window.map(|row| row.map(on_tray)))
        .chain([software.map(on_change)])
}

/// Search both families of themes, even if the selected tab has no matches.
pub(super) fn theme<'a>(
    state: &'a appearance::State,
    opened: &'a Opened,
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
    let gradient = row(
        "apply gradient themes blend smooth",
        settings::setting("Apply Gradient").control(settings::switch(
            state.has_gradient,
            appearance::Message::Gradient,
        )),
    );
    let mut rows = Vec::from([device, gradient].map(|row| row.map(super::Message::Appearance)));
    let family = opened.family.unwrap_or_else(|| state.current().family());
    let themes = |family| themes(state, family).map(|row| row.map(super::Message::Appearance));
    if query.is_empty() {
        let tab = |it: Family| (it.name(), it == family, super::Message::Themes(it));
        rows.push(row("themes", tabs::tabs(Family::ALL.map(tab))));
        rows.extend(themes(family));
    } else {
        rows.extend(Family::ALL.into_iter().flat_map(themes));
    }
    if family == Family::Canard || !query.is_empty() {
        rows.extend(Mode::ALL.map(|mode| {
            let custom = state.custom.get(mode);
            let words = "second accent text status green yellow red reset hex";
            row(
                format!("your own theme custom colors {} {words}", custom.name()),
                own(state, opened, custom),
            )
        }));
    }
    rows.push(row(
        "code theme syntax highlighting colors",
        code_theme(state, opened.picking, sample),
    ));
    rows
}

pub(super) fn fonts<'a>(
    state: &'a appearance::State,
    opened: &'a Opened,
    sample: &'a Sample,
    query: &str,
) -> Vec<Row<'a, super::Message>> {
    let mut rows = Vec::new();
    for role in [Role::Interface, Role::Code] {
        let mut picker = font_row(&state.fonts, role);
        if !picker.words.contains(query) {
            continue;
        }
        if rows.is_empty() {
            picker.content = settings::group("Font families", picker.content);
        }
        rows.push(
            picker
                .map(appearance::Message::Font)
                .map(super::Message::Appearance),
        );
    }
    let parts = controls(state, opened, query);
    if !rows.is_empty() || !parts.is_empty() {
        let section = typography::section(!rows.is_empty(), parts, example(state, sample));
        rows.push(row(query, section));
    }
    rows
}

/// Search across all three scopes, keeping related results together.
fn matching_groups(
    query: &str,
) -> impl Iterator<Item = impl Iterator<Item = (Field, &'static str)>> {
    const GROUPS: [&[Field]; 4] = [
        &[Field::InterfaceSize, Field::MessageSize, Field::CodeSize],
        &[
            Field::InterfaceWeight,
            Field::MessageWeight,
            Field::CodeWeight,
        ],
        &[Field::MessageSpacing, Field::CodeSpacing],
        &[Field::MessageHeight, Field::CodeHeight],
    ];
    let all = "advanced typography".contains(query);
    let matching = move |field| {
        let (label, aliases) = match field {
            Field::InterfaceSize => ("Interface Font Size", "ui font size interface size"),
            Field::InterfaceWeight => ("Interface Font Weight", "ui font weight interface weight"),
            Field::MessageSize => (
                "Message Font Size",
                "content font size message size chat size",
            ),
            Field::MessageWeight => (
                "Message Font Weight",
                "content font weight message weight chat weight",
            ),
            Field::MessageSpacing => (
                "Message Letter Spacing",
                "message spacing font spacing tracking",
            ),
            Field::MessageHeight => ("Message Line Height", "message height line spacing leading"),
            Field::CodeSize => ("Code Font Size", "code size monospace"),
            Field::CodeWeight => ("Code Font Weight", "code weight monospace"),
            Field::CodeSpacing => ("Code Letter Spacing", "code spacing font spacing tracking"),
            Field::CodeHeight => ("Code Line Height", "code height line spacing leading"),
        };
        (all || aliases.contains(query) || label.to_lowercase().contains(query))
            .then_some((field, label))
    };
    GROUPS.into_iter().filter_map(move |fields| {
        let mut matches = fields.iter().copied().filter_map(matching).peekable();
        matches.peek()?;
        Some(matches)
    })
}

/// Show one tab at a time, or matching controls across tabs during a search.
fn controls<'a>(
    state: &'a appearance::State,
    opened: &Opened,
    query: &str,
) -> Vec<Element<'a, super::Message>> {
    // The Messages tab is plural, while its individual labels are singular.
    let singular = query
        .strip_prefix("messages")
        .map(|rest| format!("message{rest}"));
    let mut groups = matching_groups(singular.as_deref().unwrap_or(query)).peekable();
    let is_open = if query.is_empty() {
        opened.advanced
    } else if groups.peek().is_some() {
        !opened.hides_matches
    } else {
        return Vec::new();
    };
    let heading = typography::advanced(is_open, super::Message::Advanced(!is_open));
    if !is_open {
        return vec![typography::controls(heading, [])];
    }
    let reset = (state.typography != Settings::default())
        .then_some(super::Message::Typography(Event::Restore));
    let control = |(field, label)| {
        let draft = opened
            .draft
            .as_ref()
            .filter(|(active, _)| *active == field)
            .map(|(_, text)| text.as_str());
        typography::field(label, field, state.typography, draft)
            .map(super::Message::Typography)
            .boxed()
    };
    if query.is_empty() {
        let scopes = Scope::ALL.map(|scope| {
            (
                scope.name(),
                scope == opened.scope,
                super::Message::Scope(scope),
            )
        });
        let tabs = typography::tabs(scopes, reset);
        let fields = typography::group(opened.scope.fields().map(control));
        vec![typography::controls(heading, [tabs, fields])]
    } else {
        let mut parts = vec![typography::controls(heading, [])];
        parts.extend(reset.map(typography::reset));
        for fields in groups {
            parts.push(typography::group(fields.map(control)));
        }
        parts
    }
}

fn example<'a>(state: &appearance::State, sample: &'a Sample) -> Element<'a, super::Message> {
    let post = |id, name: &'static str, clock: &'static str, time: &'static str, body| {
        let (author, time) = if state.is_compact {
            (message::compact(name), clock)
        } else {
            (message::author(name, avatar(id, name).into()), time)
        };
        message::post(rendered(state, body))
            .author(author.tone(state.names.tone(id, None)))
            .time(time, state.hides_timestamps)
            .into()
    };
    typography::preview(
        post(5, "Mina", "09:41", "9:41 AM", &sample.reading),
        post(11, "Jules", "09:42", "9:42 AM", &sample.reply),
        state.is_compact,
    )
}

fn rendered<'a>(
    state: &appearance::State,
    sample: &'a markdown::Content,
) -> Element<'a, super::Message> {
    markdown::view(
        sample,
        state.theme(),
        state.palette(),
        Vec::new(),
        false,
        |link| {
            // The examples have no links.
            super::Message::Search(link.to_string())
        },
    )
}

/// Discover fonts only once either control comes into view.
fn font_row(state: &font::State, role: Role) -> Row<'_, font::Message> {
    let (label, default, words) = match role {
        Role::Interface => (
            "Interface Font",
            ui::font::UI_FAMILY,
            "interface chat messages",
        ),
        Role::Code => ("Code Font", ui::font::MONO_FAMILY, "code monospace"),
    };
    let choice = state.choice(role);
    let words = format!("{label} {words} family font families local google fonts {default}");
    let pick = move |family| font::Message::Choose(role, family);
    let mut setting = typography::picker(label);
    let Some(catalog) = state.catalog() else {
        let name = choice.selected().unwrap_or(default);
        let loading = setting.control(settings::action(name).disabled(true));
        let loading = sensor(Element::from(loading)).on_show(|_| font::Message::Shown);
        return row(words, loading.boxed());
    };
    setting = setting.control(settings::family(
        catalog,
        default,
        choice.selected(),
        pick,
        font::Message::Dismiss,
    ));
    if choice.is_loading() {
        setting = setting.description("Loading font…");
    } else if let Some((name, reason)) = choice.failure() {
        let retry = settings::action("Try Again").on_press(pick(Some(name.to_owned())));
        setting = setting.description(reason).below(retry);
    }
    row(words, setting)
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
        let heading = match elsewhere.and_then(|pick| pick.scheme(&state.custom)) {
            Some(scheme) => format!("{} \u{b7} {}", group.name(), scheme.name),
            None => group.name().to_owned(),
        };
        let here = current.filter(|pick| {
            let is_custom = matches!(pick, Pick::Custom(_));
            pick.family() == family && !is_custom
        });
        let tiles = swatches(tiles.collect());
        row(
            format!("{} {}", group.name(), words(family, &group.schemes)),
            match here {
                Some(pick) => {
                    let customize = customize(state.custom.get(group.mode), pick);
                    settings::group_with(heading, customize, tiles)
                }
                None => settings::group(heading, tiles),
            },
        )
    })
}

/// The button that copies a theme to the `custom` theme of its mode. It asks
/// first if the custom theme has colors that the user chose, because they are
/// replaced.
fn customize<'a>(custom: Custom, pick: &Pick) -> Element<'a, appearance::Message> {
    const LABEL: &str = "Customize";

    let customize = appearance::Message::Customize(pick.clone());
    if custom.is_untouched() {
        return settings::action(LABEL).on_press(customize).into();
    }
    let name = custom.name();
    menu::menu(
        |_| settings::action(LABEL),
        vec![
            vec![menu::note(format!(
                "The colors of your {name} theme will be lost."
            ))],
            vec![menu::plain(format!("Replace {name}"), customize).danger()],
        ],
    )
}

/// The text that a search matches for these themes.
fn words(family: Family, schemes: &[Scheme]) -> String {
    let names = schemes.iter().map(|scheme| scheme.name);
    let words: Vec<&str> = std::iter::once(family.name()).chain(names).collect();
    words.join(" ")
}

/// A custom theme, with its colors beside it.
fn own<'a>(
    state: &'a appearance::State,
    opened: &Opened,
    custom: Custom,
) -> Element<'a, super::Message> {
    let mode = custom.mode;
    let pick = Pick::Custom(mode);
    let is_active = state.picked(mode) == Some(&pick);
    let tile = swatch(&Scheme::from(custom), is_active, state.choosing(pick));
    let tile = tile.map(super::Message::Appearance).boxed();

    let color = |name, part: Part, action| {
        color::chip(color::Color {
            name,
            tint: custom.tint(part),
            typed: state.typed(mode, part),
            is_open: opened.picking == Some(Picked::Theme(mode, part)),
            action,
        })
        .map(move |event| {
            super::Message::Appearance(match event {
                color::Event::Open(is_open) => {
                    let part = Picked::Theme(mode, part);
                    return super::Message::Pick { part, is_open };
                }
                color::Event::To(tint) => appearance::Message::Tint(mode, part, tint),
                color::Event::Done => appearance::Message::Released,
                color::Event::Typed(text) => appearance::Message::Hex(mode, part, text),
                color::Event::Pressed => appearance::Message::Reset(mode, part),
            })
        })
        .boxed()
    };
    let reset = |part| custom.is_set(part).then_some("Reset");
    let second = match custom.second {
        Some(_) => color("Second Color", Part::Second, Some("Remove")),
        None => color::add(
            "Add a Second Color",
            super::Message::Appearance(appearance::Message::Blend(mode)),
        ),
    };
    let mut chips = vec![
        color("Color", Part::First, reset(Part::First)),
        second,
        color("Accent", Part::Accent, reset(Part::Accent)),
    ];
    let has_more = opened.more.contains(&mode);
    if has_more {
        let more = [
            ("Text", Part::Text),
            ("Green", Part::Green),
            ("Yellow", Part::Yellow),
            ("Red", Part::Red),
        ];
        chips.extend(more.map(|(name, part)| color(name, part, reset(part))));
    }
    chips.push(color::more(has_more, super::Message::More(mode, !has_more)));
    settings::group(custom.name(), color::beside(tile, chips))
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
    let mut below = vec![rendered(state, &sample.syntax)];
    if *current == Choice::Custom {
        let chips = code::Part::ALL.map(|part| {
            let own = state.code.saved.custom.get(part);
            let tint = own.unwrap_or_else(|| code::tint(state.theme(), state.palette(), part));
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
                        return super::Message::Appearance(appearance::Message::Released);
                    }
                    color::Event::To(tint) => appearance::code::Message::Tint(part, tint),
                    color::Event::Typed(text) => appearance::code::Message::Hex(part, tint, text),
                    color::Event::Pressed => appearance::code::Message::Reset(part),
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
        let rows = theme(state, &opened, &sample, "").into_iter();
        rows.filter(|row| row.words.contains(words)).count()
    }

    #[test]
    fn every_app_switch_uses_the_same_right_edge_under_both_headings() {
        use crate::panes::settings::Message::{Appearance, Tray};

        let state = appearance::State::load();
        let tray = tray::State::start().0;
        let rows = app(&state, &tray, Appearance, Tray);
        let rows = rows.map(|row| row.content).collect();
        let width = 560.0;
        let mut page = ui::testing::view(settings::stacked(rows), (width, 520.0));
        for title in ["Chat", "Rendering"] {
            assert!(page.find(title).unwrap().visible_bounds().is_some());
        }
        for (label, description) in [
            ("Colorful Names", None),
            ("Colorful Channels", None),
            (
                "Compact Chat",
                Some("Hide avatars and put the sender beside each message."),
            ),
            (
                "Show Timestamps",
                Some("When off, hover over a message to see the time."),
            ),
            (
                "Use Software Rendering",
                Some("Use the CPU to draw the app if you have trouble with GPU graphics."),
            ),
        ] {
            let title = page.find(label).unwrap().visible_bounds().unwrap();
            let last = description.map_or(title, |text| {
                page.find(text).unwrap().visible_bounds().unwrap()
            });
            let y = (title.y + last.y + last.height) / 2.0;
            ui::testing::click(&mut page, width - 20.0, y);
        }
        let changes = page.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                changes.as_slice(),
                [
                    Appearance(appearance::Message::Names(name::Style::Colorful)),
                    Appearance(appearance::Message::Channels(channel::Style::Colorful)),
                    Appearance(appearance::Message::Compact(true)),
                    Appearance(appearance::Message::Timestamps(false)),
                    Appearance(appearance::Message::Software(true)),
                ]
            ),
            "{changes:?}"
        );
    }

    #[test]
    fn every_typography_control_appears_once_by_scope_and_once_in_search() {
        let scoped = Scope::ALL
            .into_iter()
            .flat_map(Scope::fields)
            .map(|(field, _)| field)
            .collect::<Vec<_>>();
        assert_eq!(scoped, Field::ALL);
        let results = matching_groups("typography").flatten().collect::<Vec<_>>();
        assert_eq!(results.len(), scoped.len());
        let mut labels = std::collections::HashSet::new();
        for (_, label) in &results {
            assert!(labels.insert(label), "duplicate setting label: {label}");
        }
        for field in scoped {
            assert!(results.iter().any(|(found, _)| *found == field));
        }
    }

    #[test]
    fn the_typography_preview_respects_message_and_code_line_heights() {
        let mut state = appearance::State::load();
        state.typography.set(Field::MessageSize, 17.0);
        state.typography.set(Field::MessageHeight, 1.6);
        state.typography.set(Field::CodeSize, 16.0);
        state.typography.set(Field::CodeHeight, 1.8);
        let sample = Sample::default();
        let opened = Opened::default();
        let rows = state
            .typography
            .with(|| fonts(&state, &opened, &sample, ""));
        let content = settings::stacked(rows.into_iter().map(|row| row.content).collect());
        let mut ui = ui::testing::view(content, (600.0, 1200.0));
        assert!(ui.find("pond-watch").is_ok());
        let words = ui::testing::words(&mut ui);
        let paragraph = words
            .iter()
            .find(|it| it.contains("The ducklings are back!"))
            .unwrap();
        let message = ui.find(paragraph.as_str()).unwrap().bounds();
        let two_lines = 2.0 * state.typography.message().line();
        assert!((message.height - two_lines).abs() < 1.0, "{message:?}");
        assert!(words.iter().any(|it| it.contains("pond.log")));
        let first = ui.find("let ducks = 6;").unwrap().bounds();
        let next = ui.find(r#"log("bridge", ducks);"#).unwrap().bounds();
        assert!((next.y - first.y - state.typography.code().line()).abs() < 1.0);
    }

    #[test]
    fn the_chat_preview_follows_the_layout_and_timestamp_settings() {
        let mut state = appearance::State::load();
        let sample = Sample::default();
        for compact in [false, true] {
            state.is_compact = compact;
            let times = if compact {
                ["09:41", "09:42"]
            } else {
                ["9:41 AM", "9:42 AM"]
            };
            for hide in [false, true] {
                state.hides_timestamps = hide;
                let mut ui = ui::testing::view(example(&state, &sample), (370.0, 600.0));
                for initial in ["M", "J"] {
                    assert_eq!(ui.find(initial).is_ok(), !compact);
                }
                for time in times {
                    assert_eq!(ui.find(time).is_ok(), !hide);
                }
                let [mina, jules] = ["Mina", "Jules"].map(|it| ui.find(it).unwrap().bounds());
                assert!(mina.y < jules.y);
                if compact {
                    assert!((mina.x + mina.width - jules.x - jules.width).abs() < 1.0);
                } else {
                    assert_eq!(mina.x, jules.x);
                }
                if hide {
                    ui::testing::hover(&mut ui, 200.0, mina.center_y());
                    ui::testing::wait(&mut ui);
                    assert!(ui.find(times[0]).is_ok());
                    assert!(ui.find(times[1]).is_err());
                }
            }
        }
    }

    #[test]
    fn typography_edits_apply_live_and_clamp_only_when_finished() {
        let mut state = appearance::State::load();
        let mut opened = Opened::default();
        let size = Field::MessageSize;
        let spacing = Field::MessageSpacing;
        let mut edit = |event| {
            if let Some(change) = opened.edit(event) {
                state.update(change);
            }
            state.typography
        };
        let typing = |field, text: &str| Event::Typed(field, text.to_owned());
        for text in ["", "1", "-", "NaN", "1e100"] {
            assert_eq!(edit(typing(size, text)), Settings::default());
        }
        assert_eq!(edit(typing(size, "17")).get(size), 17.0);
        assert_eq!(edit(typing(size, "170")).get(size), 17.0);
        assert_eq!(edit(Event::Done(size)).get(size), size.max());
        assert_eq!(edit(typing(spacing, "-0.02")).get(spacing), -0.02);
        assert_eq!(edit(typing(spacing, "0,03")).get(spacing), 0.03);
        // A late blur must not clear an edit in a different field or undo
        // a reset from the same click.
        edit(typing(size, "12"));
        edit(Event::Done(spacing));
        edit(Event::Set(spacing, 0.0));
        assert_eq!(edit(Event::Done(spacing)).get(spacing), 0.0);
        edit(typing(size, "99"));
        assert_eq!(edit(Event::Restore), Settings::default());
        assert_eq!(edit(Event::Done(size)), Settings::default());
        assert_eq!(appearance::State::load().typography, Settings::default());
    }

    #[test]
    fn the_rows_are_the_same_whether_the_theme_follows_the_device() {
        let mut state = appearance::State::load();
        let words = |state: &appearance::State| {
            let sample = Sample::default();
            let opened = Opened::default();
            let rows = theme(state, &opened, &sample, "").into_iter();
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
        use crate::panes::settings::Message;

        let state = appearance::State::load();
        for (words, expected) in [
            ("dracula", 1),
            ("embers", 1),
            ("interface font", 2),
            ("code font", 2),
            ("your own theme", 2),
            ("custom dark", 1),
            ("custom light", 1),
            // Only the switch, not every theme that has a gradient.
            ("gradient", 1),
            ("timestamps", 1),
            ("gpu", 1),
        ] {
            let (sample, opened) = (Sample::default(), Opened::default());
            let tray = tray::State::start().0;
            let rows = theme(&state, &opened, &sample, words)
                .into_iter()
                .chain(fonts(&state, &opened, &sample, words))
                .chain(app(&state, &tray, Message::Appearance, Message::Tray));
            let found = rows.filter(|row| row.words.contains(words)).count();
            assert_eq!(found, expected, "{words}");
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
