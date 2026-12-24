//! The appearance settings, which are shared by all organizations.

pub mod code;
mod file;
mod pair;

use ui::Theme;
use ui::theme::code::Inks;
use ui::theme::scheme::{self, Custom, Mode, Part, Scheme, Tint};

use crate::app::name;

pub use pair::{Pair, Pick};

/// How the theme is chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// Follow the device: one theme in light mode and another in dark mode.
    Device,
    /// Always use this theme.
    Fixed(Pick),
}

impl Default for Choice {
    fn default() -> Self {
        Self::Fixed(Pick::from(&scheme::DARK))
    }
}

/// A change to the appearance settings.
#[derive(Debug, Clone)]
pub enum Message {
    Choose(Choice),
    /// Use this theme when the device is in the theme's mode, light or dark.
    Pair(Pick),
    /// Turn on following the device, or turn it off and keep the current theme.
    FollowDevice(bool),
    /// The device changed to this mode. `None` if the system doesn't say.
    Device(Option<Mode>),
    /// A color of the custom theme is being dragged, and has this value now.
    Tint(Part, Tint),
    /// The drag ended.
    Settled,
    /// The hex code of a color is being typed. It applies as soon as it is
    /// valid.
    Hex(Part, String),
    /// Give the custom theme a second color.
    Blend,
    /// Reset a color of the custom theme to its default. For the second color,
    /// that means none.
    Reset(Part),
    /// Replace the custom theme with a copy of this theme.
    Customize(Pick),
    /// Set how the names of senders are colored.
    Names(name::Style),
    /// Turn the gradient of built-in themes on or off.
    Gradient(bool),
    /// A change to the colors of code.
    Code(code::Message),
    /// Turn previews of linked websites on or off.
    Previews(bool),
}

/// The state before a color was dragged. Every value during a drag is applied
/// to this state, so only the final value has an effect, and only that is
/// saved.
#[derive(Clone)]
struct Start {
    mode: Mode,
    pair: Pair,
}

/// The appearance settings, and the theme that results from them.
pub struct State {
    pub choice: Choice,
    /// The themes for light mode and dark mode, for when the theme follows the
    /// device.
    pub pair: Pair,
    pub custom: Custom,
    pub names: name::Style,
    /// Whether the built-in themes have a gradient.
    pub has_gradient: bool,
    pub code: code::State,
    /// Whether previews of linked websites are turned off, so that no website
    /// is visited for them.
    pub hides_previews: bool,
    /// The hex code that is being typed, with the color it is for.
    typed: Option<(Part, String)>,
    /// The state before the drag, while a color is being dragged.
    start: Option<Start>,
    device: Mode,
    theme: Theme,
    /// The code colors that go with the theme.
    inks: Inks,
}

impl State {
    /// Load the saved settings. The default is the dark theme.
    pub fn load() -> Self {
        let saved = file::load();
        let mut state = Self {
            choice: saved.choice,
            pair: saved.pair,
            custom: saved.custom,
            names: saved.names,
            has_gradient: saved.has_gradient,
            code: saved.code.into(),
            hides_previews: saved.hides_previews,
            typed: None,
            start: None,
            device: Mode::default(),
            theme: Theme::from(&scheme::DARK),
            inks: Inks::from(&scheme::DARK),
        };
        state.apply();
        state
    }

    /// The theme to draw the app with.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The colors for syntax highlighting that go with the theme.
    pub fn inks(&self) -> &Inks {
        &self.inks
    }

    /// A built-in theme with the gradient turned on or off by the setting.
    pub fn shown(&self, scheme: Scheme) -> Scheme {
        scheme.with_gradient(self.has_gradient)
    }

    /// The colors of a chosen theme. A custom theme is not affected by the
    /// gradient setting: it has a gradient if it has a second color. `None` if
    /// this version doesn't know the theme.
    fn worn(&self, pick: &Pick) -> Option<Scheme> {
        let scheme = pick.scheme(self.custom)?;
        Some(match pick {
            Pick::BuiltIn(_) => self.shown(scheme),
            Pick::Custom => scheme,
        })
    }

    /// The theme in use, given the current mode of the device.
    pub fn current(&self) -> &Pick {
        match &self.choice {
            Choice::Device => self.pair.get(self.device),
            Choice::Fixed(pick) => pick,
        }
    }

    /// The theme that is selected for this mode. If the theme follows the
    /// device, each mode has one. Otherwise only the mode of the fixed theme
    /// has.
    pub fn picked(&self, mode: Mode) -> Option<&Pick> {
        match &self.choice {
            Choice::Device => Some(self.pair.get(mode)),
            Choice::Fixed(pick) => pick
                .scheme(self.custom)
                .is_some_and(|scheme| scheme.mode == mode)
                .then_some(pick),
        }
    }

    /// The message to select a theme: for its mode if the theme follows the
    /// device, and as the fixed theme otherwise.
    pub fn choosing(&self, pick: Pick) -> Message {
        match self.choice {
            Choice::Device => Message::Pair(pick),
            Choice::Fixed(_) => Message::Choose(Choice::Fixed(pick)),
        }
    }

    /// The hex code that is being typed for a color, if any.
    pub fn typed(&self, part: Part) -> Option<&str> {
        self.typed
            .as_ref()
            .filter(|(typed, _)| *typed == part)
            .map(|(_, text)| text.as_str())
    }

    /// Apply a change and save it. The mode of the device and unfinished input,
    /// such as a drag, are not saved.
    pub fn update(&mut self, message: Message) {
        self.typed = None;
        self.code.forget_typed();
        match message {
            Message::FollowDevice(true) | Message::Choose(Choice::Device) => {
                // The current theme becomes the one for its own mode.
                if let Choice::Fixed(pick) = std::mem::replace(&mut self.choice, Choice::Device) {
                    self.pair.put(pick, self.custom);
                }
            }
            Message::FollowDevice(false) => {
                self.choice = Choice::Fixed(self.pair.get(self.device).clone());
            }
            Message::Choose(fixed) => self.choice = fixed,
            Message::Pair(pick) => self.pair.put(pick, self.custom),
            Message::Device(mode) => {
                self.device = mode.unwrap_or_default();
                self.apply();
                return;
            }
            Message::Tint(part, tint) => {
                self.start = Some(self.start());
                self.change(|custom| custom.set(part, tint));
                self.apply();
                return;
            }
            Message::Settled => {
                if self.start.is_none() && !self.code.is_dragged() {
                    return;
                }
                self.code.settle();
            }
            Message::Hex(part, text) => {
                let tint = self.custom.tint(part).with_hex(&text);
                self.typed = Some((part, text));
                let Some(tint) = tint else {
                    return;
                };
                self.change(|custom| custom.set(part, tint));
            }
            Message::Blend => self.change(|custom| {
                custom.second = Some(custom.tint(Part::Second));
            }),
            Message::Reset(part) => self.change(|custom| custom.reset(part)),
            Message::Customize(pick) => {
                if let Some(scheme) = self.worn(&pick) {
                    let copy = Custom::of(&scheme);
                    self.change(|custom| *custom = copy);
                    // Use the custom theme for its mode, which can differ from
                    // the one it had before.
                    if self.choice == Choice::Device {
                        self.pair.put(Pick::Custom, self.custom);
                    }
                }
            }
            Message::Names(names) => self.names = names,
            Message::Code(message) => {
                let is_done = self.code.update(message);
                self.apply();
                if !is_done {
                    return;
                }
            }
            Message::Gradient(is_on) => self.has_gradient = is_on,
            Message::Previews(are_shown) => self.hides_previews = !are_shown,
        }
        self.start = None;
        self.apply();
        file::save(&file::Saved {
            choice: self.choice.clone(),
            pair: self.pair.clone(),
            custom: self.custom,
            names: self.names,
            has_gradient: self.has_gradient,
            code: self.code.saved.clone(),
            hides_previews: self.hides_previews,
        });
    }

    fn start(&self) -> Start {
        self.start.clone().unwrap_or_else(|| Start {
            mode: self.custom.mode,
            pair: self.pair.clone(),
        })
    }

    /// Change the custom theme and select it. If the theme follows the device
    /// and the custom theme changes between light and dark, it is only removed
    /// from its old mode. It doesn't replace the theme that is selected for the
    /// new mode.
    fn change(&mut self, change: impl FnOnce(&mut Custom)) {
        let start = self.start();
        change(&mut self.custom);
        self.pair = start.pair;
        self.pair.follow(self.custom);
        match self.choice {
            Choice::Fixed(_) => self.choice = Choice::Fixed(Pick::Custom),
            Choice::Device if self.custom.mode == start.mode => {
                self.pair.put(Pick::Custom, self.custom);
            }
            Choice::Device => {}
        }
    }

    fn apply(&mut self) {
        // The saved theme can be one from a later version that this one doesn't
        // know.
        let scheme = self.worn(self.current()).unwrap_or_else(|| {
            self.shown(match self.choice {
                Choice::Device => scheme::device(self.device),
                Choice::Fixed(_) => scheme::DARK,
            })
        });
        let scheme = scheme.with_code(self.code.colors());
        (self.theme, self.inks) = scheme.wear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(state: &State) -> &str {
        &state.theme().design().name
    }

    fn built_in(id: &str) -> Pick {
        Pick::BuiltIn(id.into())
    }

    fn fixed(id: &str) -> Choice {
        Choice::Fixed(built_in(id))
    }

    #[test]
    fn previews_are_shown_until_someone_turns_them_off() {
        let mut state = State::load();
        assert!(!state.hides_previews);
        state.update(Message::Previews(false));
        assert!(state.hides_previews && State::load().hides_previews);
        state.update(Message::Previews(true));
        assert!(!State::load().hides_previews);
    }

    #[test]
    fn built_in_themes_have_a_gradient_until_someone_wants_none() {
        let mut state = State::load();
        let look = |state: &State| state.theme().design().clone();
        for id in [
            "ash",
            "paper-light",
            "canard",
            "first-light",
            "classic-nord",
        ] {
            let scheme = scheme::find(id).unwrap();
            state.update(Message::Choose(fixed(id)));
            assert!(state.shown(scheme.clone()).is_gradient());
            let blended = look(&state);
            state.update(Message::Gradient(false));
            assert!(!state.shown(scheme).is_gradient() && look(&state) != blended);
            assert!(look(&State::load()) == look(&state));
            // The copy keeps the current look, without the gradient. It counts
            // as untouched, so it can be replaced.
            state.update(Message::Customize(built_in(id)));
            assert!(state.custom.second.is_none() && state.custom.is_untouched());
            state.update(Message::Gradient(true));
            state.update(Message::Customize(built_in(id)));
            assert!(state.custom.second.is_some() && state.custom.is_untouched());
            // The gradient setting doesn't affect a custom theme.
            let own = look(&state);
            state.update(Message::Gradient(false));
            assert!(look(&state) == own);
            state.update(Message::Gradient(true));
        }
    }

    #[test]
    fn a_choice_applies_at_once_and_is_there_after_a_restart() {
        let mut state = State::load();
        state.update(Message::Choose(fixed("embers")));
        assert_eq!(name(&state), "embers");
        assert_eq!(name(&State::load()), "embers");

        let tint = Tint::new(120.0, 0.25, 0.3);
        state.update(Message::Tint(Part::First, tint));
        // It is saved when the drag ends.
        assert_ne!(State::load().custom.first, tint);
        state.update(Message::Settled);
        assert_eq!(State::load().custom.first, tint);
        state.update(Message::Reset(Part::Second));
        assert_eq!(state.names, name::Style::Plain);
        state.update(Message::Names(name::Style::Colorful));
        let restarted = State::load();
        assert_eq!(restarted.choice, Choice::Fixed(Pick::Custom));
        assert_eq!(restarted.custom, state.custom);
        assert_eq!(restarted.names, name::Style::Colorful);
        assert_eq!(restarted.custom.first.hue(), tint.hue());
        assert_eq!(restarted.custom.second, None);
        assert_eq!(name(&restarted), name(&state));
    }

    #[test]
    fn a_color_that_is_written_counts_once_it_is_one() {
        let mut state = State::load();
        let before = state.custom;
        state.update(Message::Hex(Part::First, "#1e47".into()));
        assert_eq!(state.typed(Part::First), Some("#1e47"));
        assert_eq!(state.typed(Part::Accent), None);
        assert_eq!((state.custom, &state.choice), (before, &Choice::default()));
        state.update(Message::Hex(Part::First, "#1e475d".into()));
        assert_eq!(State::load().custom.first.hex(), "#1e475d");
        assert_eq!(state.choice, Choice::Fixed(Pick::Custom));
        state.update(Message::Reset(Part::Accent));
        assert_eq!(state.typed(Part::First), None);
    }

    #[test]
    fn a_theme_is_copied_with_its_mode_and_used_at_once() {
        let mut state = State::load();
        state.update(Message::Customize(built_in("classic-gruvbox-light")));
        assert_eq!(state.choice, Choice::Fixed(Pick::Custom));
        assert_eq!(state.custom.mode, Mode::Light);
        assert!(state.custom.is_untouched() && state.custom.text.is_some());
        // Saving doesn't round the colors.
        assert!(State::load().custom.is_untouched());

        // If the theme follows the device, the copy replaces the original in
        // its mode.
        state.update(Message::FollowDevice(true));
        state.update(Message::Pair(built_in("lilac")));
        state.update(Message::Pair(built_in("embers")));
        state.update(Message::Customize(built_in("embers")));
        assert_eq!(state.pair.get(Mode::Dark), &Pick::Custom);
        assert_eq!(state.pair.get(Mode::Light), &built_in("lilac"));
    }

    #[test]
    fn choosing_a_built_in_theme_keeps_the_colors_of_ones_own() {
        let mut state = State::load();
        let tint = Tint::new(200.0, 1.0, 0.5);
        state.update(Message::Tint(Part::Accent, tint));
        state.update(Message::Choose(fixed("light")));
        assert_eq!(State::load().custom.accent, Some(tint));
        state.update(Message::Reset(Part::Accent));
        assert_eq!(state.custom, Custom::default());
    }

    #[test]
    fn the_theme_follows_the_device_only_while_it_is_asked_to() {
        let mut state = State::load();
        state.update(Message::Choose(Choice::Device));
        state.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&state), "light");
        state.update(Message::Device(Some(Mode::Dark)));
        assert_eq!(name(&state), "dark");
        state.update(Message::Choose(fixed("ash")));
        state.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&state), "ash");
        state.update(Message::FollowDevice(true));
        assert_eq!(name(&state), "light");
    }

    #[test]
    fn a_light_and_a_dark_theme_take_turns_with_the_device() {
        let mut state = State::load();
        state.update(Message::Choose(fixed("embers")));
        state.update(Message::FollowDevice(true));
        assert_eq!(name(&state), "embers");
        assert_eq!(state.pair.get(Mode::Light), &built_in("light"));
        // The theme for the other mode is saved for later.
        state.update(Message::Pair(built_in("meadow")));
        assert_eq!(name(&state), "embers");
        state.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&state), "meadow");

        let mut restarted = State::load();
        assert_eq!(restarted.pair, state.pair);
        assert_eq!(name(&restarted), "embers");
        restarted.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&restarted), "meadow");

        // The current theme becomes the fixed one, and keeps its place in the
        // pair.
        restarted.update(Message::FollowDevice(false));
        assert_eq!(restarted.choice, fixed("meadow"));
        restarted.update(Message::Choose(fixed("lilac")));
        restarted.update(Message::Choose(Choice::Device));
        assert_eq!(restarted.pair.get(Mode::Light), &built_in("lilac"));
        assert_eq!(restarted.pair.get(Mode::Dark), &built_in("embers"));
    }

    #[test]
    fn a_theme_of_ones_own_is_only_picked_for_its_mode() {
        let mut state = State::load();
        state.update(Message::Choose(Choice::Fixed(Pick::Custom)));
        state.update(Message::FollowDevice(true));
        state.update(Message::Pair(built_in("meadow")));
        assert_eq!(state.pair.get(Mode::Dark), &Pick::Custom);

        // If a color is dragged so far that the custom theme turns light, the
        // theme for light mode is not replaced.
        let window = |lightness| {
            let mut custom = Custom::default();
            custom.reset(Part::Second);
            Message::Tint(Part::First, custom.first.with_lightness(lightness))
        };
        state.update(Message::Reset(Part::Second));
        for lightness in [0.5, 0.9, 0.95] {
            state.update(window(lightness));
        }
        assert_eq!(state.pair.get(Mode::Dark), &built_in("dark"));
        assert_eq!(state.pair.get(Mode::Light), &built_in("meadow"));
        assert_eq!(name(&state), "dark");
        state.update(window(0.3));
        assert_eq!(state.pair.get(Mode::Dark), &Pick::Custom);
        assert_eq!(state.pair.get(Mode::Light), &built_in("meadow"));
        state.update(window(0.9));
        state.update(Message::Settled);
        assert_eq!(State::load().pair.get(Mode::Dark), &built_in("dark"));

        // The next change selects it for the mode it has now. It stays selected
        // when the theme no longer follows the device.
        state.update(window(0.92));
        state.update(Message::Settled);
        assert_eq!(state.pair.get(Mode::Light), &Pick::Custom);
        state.update(Message::Device(Some(Mode::Light)));
        state.update(Message::FollowDevice(false));
        assert_eq!(state.choice, Choice::Fixed(Pick::Custom));
    }

    #[test]
    fn one_theme_is_in_use_or_one_for_each_mode() {
        let mut state = State::load();
        state.update(state.choosing(built_in("embers")));
        assert_eq!(state.picked(Mode::Dark), Some(&built_in("embers")));
        assert_eq!(state.picked(Mode::Light), None);
        state.update(Message::FollowDevice(true));
        state.update(state.choosing(built_in("lilac")));
        assert_eq!(state.picked(Mode::Dark), Some(&built_in("embers")));
        assert_eq!(state.picked(Mode::Light), Some(&built_in("lilac")));
    }

    #[test]
    fn a_theme_that_is_not_known_is_the_dark_one() {
        let mut state = State::load();
        state.update(Message::Choose(fixed("from the future")));
        assert_eq!(name(&state), "dark");
    }
}
