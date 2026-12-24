//! Which theme the app is drawn in, for all organizations.

pub mod code;
mod file;
mod pair;

use ui::Theme;
use ui::theme::code::Inks;
use ui::theme::scheme::{self, Custom, Mode, Part, Scheme, Tint};

use crate::app::name;

pub use pair::{Pair, Pick};

/// What the theme follows.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// The device: one theme while it is light, and another while it is dark.
    Device,
    /// Nothing. It is always this one.
    Fixed(Pick),
}

impl Default for Choice {
    fn default() -> Self {
        Self::Fixed(Pick::from(&scheme::DARK))
    }
}

/// What is chosen about the looks.
#[derive(Debug, Clone)]
pub enum Message {
    Choose(Choice),
    /// Use a theme while the device is set to the mode of that theme.
    Pair(Pick),
    /// Follow the device, or stay with how it looks now.
    FollowDevice(bool),
    /// The device is set to this, if it says so.
    Device(Option<Mode>),
    /// A color is dragged through this one.
    Tint(Part, Tint),
    /// It was let go.
    Settled,
    /// A color is being written, and counts once it is one.
    Hex(Part, String),
    /// Give a theme of one's own a second color.
    Blend,
    /// Go back to how a color starts, which for the second is not to be there.
    Reset(Part),
    /// Go on from the colors of this theme in one's own.
    Customize(Pick),
    /// Give people without a rank a color of their own, or not.
    Names(name::Style),
    /// Give the built-in themes a gradient, or not.
    Gradient(bool),
    /// About the colors of code.
    Code(code::Message),
    /// Visit the sites that messages link to for a preview, or not.
    Previews(bool),
}

/// How it was before a color was dragged. Nothing that is passed on the way
/// changes more than where it ends, and only that is saved.
#[derive(Clone)]
struct Start {
    mode: Mode,
    pair: Pair,
}

/// How the app looks, and what was chosen for that.
pub struct State {
    pub choice: Choice,
    /// The themes for a light and for a dark device.
    pub pair: Pair,
    pub custom: Custom,
    pub names: name::Style,
    /// Whether the built-in themes have a gradient.
    pub has_gradient: bool,
    pub code: code::State,
    /// Whether no linked site is visited to show a preview of it.
    pub hides_previews: bool,
    /// The color that is being written.
    typed: Option<(Part, String)>,
    /// Set while a color is dragged.
    start: Option<Start>,
    device: Mode,
    theme: Theme,
    /// The colors of code that go with it.
    inks: Inks,
}

impl State {
    /// What was chosen before, or else the dark theme.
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

    /// The colors of the words of code beside that theme.
    pub fn inks(&self) -> &Inks {
        &self.inks
    }

    /// How a built-in theme looks with what else was chosen.
    pub fn shown(&self, scheme: Scheme) -> Scheme {
        scheme.with_gradient(self.has_gradient)
    }

    /// How the theme that was picked looks. One's own has a gradient if it has
    /// a second color.
    fn worn(&self, pick: &Pick) -> Option<Scheme> {
        let scheme = pick.scheme(self.custom)?;
        Some(match pick {
            Pick::BuiltIn(_) => self.shown(scheme),
            Pick::Custom => scheme,
        })
    }

    /// The theme that was picked for how the device is set now.
    pub fn current(&self) -> &Pick {
        match &self.choice {
            Choice::Device => self.pair.get(self.device),
            Choice::Fixed(pick) => pick,
        }
    }

    /// The theme in use for this mode. While the theme follows the device there
    /// is one for each, and otherwise only one.
    pub fn picked(&self, mode: Mode) -> Option<&Pick> {
        match &self.choice {
            Choice::Device => Some(self.pair.get(mode)),
            Choice::Fixed(pick) => pick
                .scheme(self.custom)
                .is_some_and(|scheme| scheme.mode == mode)
                .then_some(pick),
        }
    }

    /// The message that takes a theme into use, for its mode or for good.
    pub fn choosing(&self, pick: Pick) -> Message {
        match self.choice {
            Choice::Device => Message::Pair(pick),
            Choice::Fixed(_) => Message::Choose(Choice::Fixed(pick)),
        }
    }

    /// What someone is writing as the color of a part.
    pub fn typed(&self, part: Part) -> Option<&str> {
        self.typed
            .as_ref()
            .filter(|(typed, _)| *typed == part)
            .map(|(_, text)| text.as_str())
    }

    /// Take in a change. It shows at once, and is still there after a restart.
    pub fn update(&mut self, message: Message) {
        self.typed = None;
        self.code.forget_typed();
        match message {
            Message::FollowDevice(true) | Message::Choose(Choice::Device) => {
                // What is in use stays so for its own mode.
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
                    // It was picked for its mode, whatever that was before.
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

    /// Change the theme of one's own, which also chooses it. While the theme
    /// follows the device, one that turns light or dark only leaves its place,
    /// so that it doesn't take the place of what was picked for the other mode.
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
        // An id that a later version saved may not be known here.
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
            // A copy looks as it does now, and can be replaced.
            state.update(Message::Customize(built_in(id)));
            assert!(state.custom.second.is_none() && state.custom.is_untouched());
            state.update(Message::Gradient(true));
            state.update(Message::Customize(built_in(id)));
            assert!(state.custom.second.is_some() && state.custom.is_untouched());
            // The switch is not about colors of one's own.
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
        // It is on disk once it is let go.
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
        // Nothing is rounded on the way to the disk and back.
        assert!(State::load().custom.is_untouched());

        // Beside the device it takes the place of the theme it is a copy of.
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
        // The one that is not showing is kept for later.
        state.update(Message::Pair(built_in("meadow")));
        assert_eq!(name(&state), "embers");
        state.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&state), "meadow");

        let mut restarted = State::load();
        assert_eq!(restarted.pair, state.pair);
        assert_eq!(name(&restarted), "embers");
        restarted.update(Message::Device(Some(Mode::Light)));
        assert_eq!(name(&restarted), "meadow");

        // It stays with what is showing, which then has its place again.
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

        // A color that is dragged past the middle takes no place on its way.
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

        // The next change picks it for the mode it has now, and it stays when
        // the theme no longer follows the device.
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
