//! The appearance settings, which are shared by all organizations.

pub mod code;
pub mod custom;
mod file;
pub mod font;
mod pair;

use ui::Theme;
use ui::font::typography::{self, Field};
use ui::runtime::{Task, renderer};
use ui::theme::code::Palette;
use ui::theme::scheme::{self, Custom, Mode, Part, Scheme, Tint};

use crate::panes::{channel, name};

pub use file::{Saved, load};
pub use pair::{Pair, Pick};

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
    /// A color of a custom theme is being dragged, and has this value now.
    Tint(Mode, Part, Tint),
    /// The drag ended.
    Released,
    /// The hex code of a color is being typed. It applies as soon as it is
    /// valid.
    Hex(Mode, Part, String),
    /// Give a custom theme a second color.
    Blend(Mode),
    /// Reset a color of a custom theme to its default. For the second color,
    /// that means none.
    Reset(Mode, Part),
    /// Replace the custom theme of the same mode with a copy of this theme.
    Customize(Pick),
    /// Set how the names of senders are colored.
    Names(name::Style),
    /// Set whether the icons of channels have a color.
    Channels(channel::Style),
    /// Show the sender beside each message, without avatars.
    Compact(bool),
    /// Show message times without having to hover.
    Timestamps(bool),
    /// Request a different renderer.
    Software(bool),
    /// The runtime has tried to apply the new renderer.
    Configured(bool, Result<(), renderer::Error>),
    /// Turn the gradient of built-in themes on or off.
    Gradient(bool),
    /// A change to the colors of code.
    Code(code::Message),
    Font(font::Message),
    /// Change one font metric, or restore all metrics to their defaults.
    Typography(Option<(Field, f32)>),
    /// Turn previews of linked websites on or off.
    Previews(bool),
}

/// The appearance settings, and the theme that results from them.
pub struct State {
    pub choice: Choice,
    /// The themes for light mode and dark mode, for when the theme follows the
    /// device.
    pub pair: Pair,
    pub custom: custom::Themes,
    pub names: name::Style,
    pub channels: channel::Style,
    pub is_compact: bool,
    pub hides_timestamps: bool,
    pub uses_software: bool,
    pub renderer_failed: bool,
    /// Whether the built-in themes have a gradient.
    pub has_gradient: bool,
    pub code: code::State,
    pub fonts: font::State,
    pub typography: typography::Settings,
    /// Whether previews of linked websites are turned off, so that no website
    /// is visited for them.
    pub hides_previews: bool,
    /// The hex code that is being typed, with the color it is for.
    typed: Option<(Mode, Part, String)>,
    /// Whether a color of a custom theme is being dragged. It is saved when the
    /// drag ends.
    is_dragged: bool,
    device: Mode,
    theme: Theme,
    /// The code colors that go with the theme.
    palette: Palette,
}

impl From<Saved> for State {
    fn from(saved: Saved) -> Self {
        let mut state = Self {
            choice: saved.choice,
            pair: saved.pair,
            custom: saved.custom,
            names: saved.names,
            channels: saved.channels,
            is_compact: saved.is_compact,
            hides_timestamps: saved.hides_timestamps,
            uses_software: saved.uses_software,
            renderer_failed: false,
            has_gradient: saved.has_gradient,
            code: saved.code.into(),
            fonts: saved.fonts.into(),
            typography: saved.typography,
            hides_previews: saved.hides_previews,
            typed: None,
            is_dragged: false,
            device: Mode::default(),
            theme: Theme::from(&scheme::DARK),
            palette: Palette::from(&scheme::DARK),
        };
        state.apply();
        state
    }
}

impl State {
    /// Restore saved font choices once the renderer is ready.
    pub fn start(&mut self) -> Task<Message> {
        let load = self.fonts.start().map(Message::Font);
        if self.theme.font_sans.medium == ui::font::BODY {
            load
        } else {
            Task::batch([ui::font::defaults(&self.theme), load])
        }
    }

    /// Continue loading the chosen fonts after the window was opened again.
    pub fn resume(&mut self) -> Task<Message> {
        self.fonts.resume().map(Message::Font)
    }

    #[cfg(test)]
    pub fn load() -> Self {
        file::load().into()
    }

    /// Apply a synchronous change in a test.
    #[cfg(test)]
    pub fn update(&mut self, message: Message) {
        let _ = self.change(message);
    }

    /// The theme to draw the app with.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The colors for syntax highlighting that go with the theme.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// A built-in theme with the gradient turned on or off by the setting.
    pub fn shown(&self, scheme: Scheme) -> Scheme {
        scheme.with_gradient(self.has_gradient)
    }

    /// The colors of a chosen theme. A custom theme is not affected by the
    /// gradient setting: it has a gradient if it has a second color. `None` if
    /// this version doesn't know the theme.
    fn resolve(&self, pick: &Pick) -> Option<Scheme> {
        let scheme = pick.scheme(&self.custom)?;
        Some(match pick {
            Pick::BuiltIn(_) => self.shown(scheme),
            Pick::Custom(_) => scheme,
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
            Choice::Fixed(pick) => (pick.mode() == Some(mode)).then_some(pick),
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

    /// The hex code that is being typed for a color of a custom theme, if any.
    pub fn typed(&self, mode: Mode, part: Part) -> Option<&str> {
        self.typed
            .as_ref()
            .filter(|typed| (typed.0, typed.1) == (mode, part))
            .map(|(_, _, text)| text.as_str())
    }

    /// Apply a change and save it. The mode of the device and unfinished input,
    /// such as a drag, are not saved.
    pub fn change(&mut self, message: Message) -> Task<Message> {
        if !matches!(message, Message::Font(_)) {
            self.typed = None;
            self.code.forget_typed();
        }
        match message {
            Message::Typography(change) => {
                let before = self.typography;
                match change {
                    Some((field, value)) => self.typography.set(field, value),
                    None => self.typography = typography::Settings::default(),
                }
                if before != self.typography {
                    self.save();
                }
                if before.interface_weight() != self.typography.interface_weight() {
                    self.apply_fonts();
                    return ui::font::defaults(&self.theme);
                }
                return Task::none();
            }
            Message::Font(message) => {
                let before = self.fonts.saved();
                let base = self.theme.font_sans.medium;
                let task = self.fonts.update(message).map(Message::Font);
                self.apply_fonts();
                if before != self.fonts.saved() {
                    self.save();
                }
                if base != self.theme.font_sans.medium {
                    return Task::batch([task, ui::font::defaults(&self.theme)]);
                }
                return task;
            }
            Message::FollowDevice(true) | Message::Choose(Choice::Device) => {
                // The current theme becomes the one for its own mode.
                if let Choice::Fixed(pick) = std::mem::replace(&mut self.choice, Choice::Device) {
                    self.pair.put(pick);
                }
            }
            Message::FollowDevice(false) => {
                self.choice = Choice::Fixed(self.pair.get(self.device).clone());
            }
            Message::Choose(fixed) => self.choice = fixed,
            Message::Pair(pick) => self.pair.put(pick),
            Message::Device(mode) => {
                self.device = mode.unwrap_or_default();
                self.apply();
                return Task::none();
            }
            Message::Tint(mode, part, tint) => {
                self.is_dragged = true;
                self.edit(mode, |custom| custom.set(part, tint));
                self.apply();
                return Task::none();
            }
            Message::Released => {
                if !self.is_dragged && !self.code.is_dragged() {
                    return Task::none();
                }
                self.code.release();
            }
            Message::Hex(mode, part, text) => {
                let tint = self.custom.get(mode).tint(part).with_hex(&text);
                self.typed = Some((mode, part, text));
                let Some(tint) = tint else {
                    return Task::none();
                };
                self.edit(mode, |custom| custom.set(part, tint));
            }
            Message::Blend(mode) => self.edit(mode, |custom| {
                custom.set(Part::Second, custom.tint(Part::Second));
            }),
            Message::Reset(mode, part) => self.edit(mode, |custom| custom.reset(part)),
            Message::Customize(pick) => {
                if let Some(scheme) = self.resolve(&pick) {
                    let copy = Custom::of(&scheme);
                    self.edit(copy.mode, |custom| *custom = copy);
                }
            }
            Message::Names(names) => self.names = names,
            Message::Channels(channels) => self.channels = channels,
            Message::Compact(is_compact) => self.is_compact = is_compact,
            Message::Timestamps(are_shown) => self.hides_timestamps = !are_shown,
            Message::Software(enabled) => {
                self.renderer_failed = false;
                return renderer::configure(enabled)
                    .map(move |result| Message::Configured(enabled, result));
            }
            Message::Configured(enabled, Ok(())) => self.uses_software = enabled,
            Message::Configured(_, Err(error)) => {
                tracing::warn!("Failed to change the renderer: {error}");
                self.renderer_failed = true;
                return Task::none();
            }
            Message::Code(message) => {
                let is_done = self.code.update(message);
                self.apply();
                if !is_done {
                    return Task::none();
                }
            }
            Message::Gradient(is_on) => self.has_gradient = is_on,
            Message::Previews(are_shown) => self.hides_previews = !are_shown,
        }
        self.is_dragged = false;
        self.apply();
        self.save();
        Task::none()
    }

    fn save(&self) {
        file::save(&file::Saved {
            choice: self.choice.clone(),
            pair: self.pair.clone(),
            custom: self.custom,
            names: self.names,
            channels: self.channels,
            is_compact: self.is_compact,
            hides_timestamps: self.hides_timestamps,
            uses_software: self.uses_software,
            has_gradient: self.has_gradient,
            code: self.code.saved.clone(),
            fonts: self.fonts.saved(),
            typography: self.typography,
            hides_previews: self.hides_previews,
        });
    }

    /// Change the custom theme of this mode and select it: for its mode if the
    /// theme follows the device, and as the fixed theme otherwise.
    fn edit(&mut self, mode: Mode, change: impl FnOnce(&mut Custom)) {
        let mut custom = self.custom.get(mode);
        change(&mut custom);
        self.custom.put(custom);
        let pick = Pick::Custom(mode);
        match self.choice {
            Choice::Fixed(_) => self.choice = Choice::Fixed(pick),
            Choice::Device => self.pair.put(pick),
        }
    }

    fn apply(&mut self) {
        // The saved theme can be one from a later version that this one doesn't
        // know.
        let scheme = self.resolve(self.current()).unwrap_or_else(|| {
            self.shown(match self.choice {
                Choice::Device => scheme::device(self.device),
                Choice::Fixed(_) => scheme::DARK,
            })
        });
        let scheme = scheme.with_code(self.code.colors());
        (self.theme, self.palette) = scheme.build();
        self.apply_fonts();
    }

    fn apply_fonts(&mut self) {
        self.fonts
            .apply(&mut self.theme, self.typography.interface_weight());
    }
}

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
    fn timestamps_are_shown_by_default_and_can_be_hidden_in_either_layout() {
        let mut state = State::load();
        assert!(!state.hides_timestamps);
        state.update(Message::Timestamps(false));
        assert!(State::load().hides_timestamps);
        state.update(Message::Compact(true));
        assert!(State::load().hides_timestamps);
        state.update(Message::Timestamps(true));
        assert!(!State::load().hides_timestamps);
    }

    #[test]
    fn a_renderer_change_is_saved_only_after_the_switch_succeeds() {
        let mut state = State::load();
        assert!(!state.uses_software);
        let _ = state.change(Message::Software(true));
        assert!(!state.uses_software && !State::load().uses_software);
        state.update(Message::Configured(true, Ok(())));
        let mut restarted = State::load();
        assert!(restarted.uses_software);
        let _ = restarted.change(Message::Software(false));
        let failed = renderer::Error::NoAvailablePixelFormat;
        restarted.update(Message::Configured(false, Err(failed)));
        assert!(restarted.renderer_failed && restarted.uses_software);
        assert!(State::load().uses_software);
        let _ = restarted.change(Message::Software(false));
        restarted.update(Message::Configured(false, Ok(())));
        assert!(!restarted.renderer_failed && !State::load().uses_software);
    }

    #[test]
    fn compact_chat_and_the_colors_of_names_and_channels_are_saved_independently() {
        let mut state = State::load();
        assert!(!state.is_compact);
        state.update(Message::Compact(true));
        assert!(state.is_compact);
        assert_eq!(state.names, name::Style::Plain);
        state.update(Message::Names(name::Style::Colorful));
        assert_eq!(state.channels, channel::Style::Plain);
        state.update(Message::Channels(channel::Style::Colorful));
        let mut restarted = State::load();
        assert!(restarted.is_compact);
        restarted.update(Message::Compact(false));
        restarted.update(Message::Names(name::Style::Plain));
        let restored = State::load();
        assert!(!restored.is_compact);
        assert_eq!(restored.names, name::Style::Plain);
        assert_eq!(restored.channels, channel::Style::Colorful);
    }

    #[test]
    fn only_the_interface_weight_changes_the_renderer_default() {
        let mut state = State::load();
        let adjust = |field| Message::Typography(Some((field, 700.0)));
        assert_eq!(state.start().units(), 0);
        assert_eq!(state.change(adjust(Field::MessageWeight)).units(), 0);
        assert_eq!(state.change(adjust(Field::CodeWeight)).units(), 0);
        assert_eq!(state.theme().font_sans.medium, ui::font::BODY);
        assert_eq!(state.change(adjust(Field::InterfaceWeight)).units(), 1);
        assert_eq!(state.theme().font_sans.medium, state.theme().font_sans.bold);
        assert_eq!(state.change(adjust(Field::InterfaceWeight)).units(), 0);

        let mut restarted = State::load();
        assert_eq!(restarted.start().units(), 1);
        assert_eq!(
            restarted.theme().font_sans.medium,
            state.theme().font_sans.bold
        );
        assert_eq!(restarted.change(Message::Typography(None)).units(), 1);
        assert_eq!(restarted.theme().font_sans.medium, ui::font::BODY);
        assert_eq!(State::load().start().units(), 0);
    }

    #[test]
    fn restoring_typography_preserves_the_families_theme_and_layout() {
        let mut saved = Saved {
            choice: fixed("blood"),
            is_compact: true,
            ..Saved::default()
        };
        saved.fonts.interface = Some("Avenir Next".into());
        saved.fonts.code = Some("JetBrains Mono".into());
        let mut state = State::from(saved.clone());
        state.update(Message::Typography(Some((Field::MessageSize, 17.0))));
        state.update(Message::Typography(Some((Field::CodeSpacing, 0.02))));
        let mut restarted = State::load();
        assert_eq!(restarted.typography.get(Field::MessageSize), 17.0);
        assert_eq!(restarted.typography.get(Field::CodeSpacing), 0.02);
        restarted.update(Message::Typography(None));
        assert_eq!(file::load(), saved);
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
        let design = |state: &State| state.theme().design().clone();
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
            let blended = design(&state);
            state.update(Message::Gradient(false));
            assert!(!state.shown(scheme.clone()).is_gradient() && design(&state) != blended);
            assert!(design(&State::load()) == design(&state));
            // The copy keeps the current look, without the gradient. It counts
            // as untouched, so it can be replaced.
            let mode = scheme.mode;
            state.update(Message::Customize(built_in(id)));
            let copy = state.custom.get(mode);
            assert!(copy.second.is_none() && copy.is_untouched());
            state.update(Message::Gradient(true));
            state.update(Message::Customize(built_in(id)));
            let copy = state.custom.get(mode);
            assert!(copy.second.is_some() && copy.is_untouched());
            // The gradient setting doesn't affect a custom theme.
            let own = design(&state);
            state.update(Message::Gradient(false));
            assert!(design(&state) == own);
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
        state.update(Message::Tint(Mode::Dark, Part::First, tint));
        // It is saved when the drag ends.
        assert_ne!(State::load().custom.get(Mode::Dark).first, tint);
        state.update(Message::Released);
        assert_eq!(State::load().custom.get(Mode::Dark).first, tint);
        state.update(Message::Reset(Mode::Dark, Part::Second));
        assert_eq!(state.names, name::Style::Plain);
        state.update(Message::Names(name::Style::Colorful));
        let restarted = State::load();
        assert_eq!(restarted.choice, Choice::Fixed(Pick::Custom(Mode::Dark)));
        assert_eq!(restarted.custom, state.custom);
        assert_eq!(restarted.names, name::Style::Colorful);
        assert_eq!(restarted.custom.get(Mode::Dark).first.hue(), tint.hue());
        assert_eq!(restarted.custom.get(Mode::Dark).second, None);
        assert_eq!(name(&restarted), name(&state));
    }

    #[test]
    fn a_color_that_is_written_counts_once_it_is_one() {
        let mut state = State::load();
        let before = state.custom;
        state.update(Message::Hex(Mode::Dark, Part::First, "#1e47".into()));
        assert_eq!(state.typed(Mode::Dark, Part::First), Some("#1e47"));
        assert_eq!(state.typed(Mode::Dark, Part::Accent), None);
        assert_eq!(state.typed(Mode::Light, Part::First), None);
        assert_eq!((state.custom, &state.choice), (before, &Choice::default()));
        state.update(Message::Hex(Mode::Dark, Part::First, "#1e475d".into()));
        assert_eq!(State::load().custom.get(Mode::Dark).first.hex(), "#1e475d");
        assert_eq!(state.choice, Choice::Fixed(Pick::Custom(Mode::Dark)));
        state.update(Message::Reset(Mode::Dark, Part::Accent));
        assert_eq!(state.typed(Mode::Dark, Part::First), None);
    }

    #[test]
    fn a_theme_is_copied_to_the_custom_theme_of_its_mode_and_used_at_once() {
        let mut state = State::load();
        let text = Tint::new(80.0, 0.3, 0.9);
        state.update(Message::Tint(Mode::Dark, Part::Text, text));
        state.update(Message::Released);
        let dark = state.custom.get(Mode::Dark);
        state.update(Message::Customize(built_in("classic-gruvbox-light")));
        assert_eq!(state.choice, Choice::Fixed(Pick::Custom(Mode::Light)));
        let light = state.custom.get(Mode::Light);
        assert!(light.is_untouched() && light.text.is_some());
        assert_eq!(state.custom.get(Mode::Dark), dark);
        // Saving doesn't round the colors.
        assert_eq!(State::load().custom, state.custom);

        // If the theme follows the device, the copy replaces the original in
        // its mode.
        state.update(Message::FollowDevice(true));
        state.update(Message::Pair(built_in("lilac")));
        state.update(Message::Pair(built_in("embers")));
        state.update(Message::Customize(built_in("embers")));
        assert_eq!(state.pair.get(Mode::Dark), &Pick::Custom(Mode::Dark));
        assert_eq!(state.pair.get(Mode::Light), &built_in("lilac"));
        assert_eq!(state.custom.get(Mode::Light), light);
        assert_ne!(state.custom.get(Mode::Dark), dark);
    }

    #[test]
    fn choosing_a_built_in_theme_keeps_the_colors_of_ones_own() {
        let mut state = State::load();
        let tint = Tint::new(200.0, 1.0, 0.5);
        state.update(Message::Tint(Mode::Dark, Part::Accent, tint));
        state.update(Message::Choose(fixed("light")));
        assert_eq!(State::load().custom.get(Mode::Dark).accent, Some(tint));
        state.update(Message::Reset(Mode::Dark, Part::Accent));
        assert_eq!(state.custom, custom::Themes::default());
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
    fn both_custom_themes_can_be_selected_when_the_theme_follows_the_device() {
        let mut state = State::load();
        state.update(Message::FollowDevice(true));
        let colors = [
            (Mode::Dark, Tint::new(150.0, 0.5, 0.3)),
            (Mode::Light, Tint::new(60.0, 0.5, 0.9)),
        ];
        for (mode, tint) in colors {
            state.update(Message::Tint(mode, Part::First, tint));
            state.update(Message::Released);
        }
        let mut restarted = State::load();
        assert_eq!(restarted.choice, Choice::Device);
        for (mode, tint) in colors {
            assert_eq!(restarted.pair.get(mode), &Pick::Custom(mode));
            assert_eq!(restarted.custom.get(mode).first, tint);
            restarted.update(Message::Device(Some(mode)));
            let own = Scheme::from(state.custom.get(mode));
            assert_eq!(name(&restarted), own.id);
        }
        // The device is in light mode now, so the light one stays.
        restarted.update(Message::FollowDevice(false));
        assert_eq!(restarted.choice, Choice::Fixed(Pick::Custom(Mode::Light)));
    }

    #[test]
    fn a_color_that_does_not_fit_the_mode_changes_no_other_theme() {
        let mut state = State::load();
        state.update(Message::FollowDevice(true));
        state.update(Message::Pair(built_in("meadow")));
        state.update(Message::Reset(Mode::Dark, Part::Second));
        let white = Tint::new(265.0, 0.5, 1.0);
        for lightness in [0.5, 0.9, 1.0] {
            let tint = white.with_lightness(lightness);
            state.update(Message::Tint(Mode::Dark, Part::First, tint));
        }
        state.update(Message::Released);
        let limit = white.with_lightness(0.68);
        assert_eq!(state.custom.get(Mode::Dark).first, limit);
        state.update(Message::Hex(Mode::Dark, Part::First, "#ffffff".into()));
        assert_eq!(state.custom.get(Mode::Dark).first.lightness(), 0.68);
        // The field still shows what was typed.
        assert_eq!(state.typed(Mode::Dark, Part::First), Some("#ffffff"));
        let restarted = State::load();
        assert_eq!(restarted.custom, state.custom);
        assert_eq!(restarted.pair.get(Mode::Dark), &Pick::Custom(Mode::Dark));
        assert_eq!(restarted.pair.get(Mode::Light), &built_in("meadow"));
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
