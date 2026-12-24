//! The colors of code, which can be chosen separately from the theme.

use ui::theme::code::{self, Colors, Custom, Part};
use ui::theme::scheme::Tint;

/// Where the colors of code come from.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Choice {
    /// The current theme.
    #[default]
    Match,
    /// The built-in code theme with this id.
    Published(String),
    /// The custom colors.
    Custom,
}

/// A change to the colors of code.
#[derive(Debug, Clone)]
pub enum Message {
    Choose(Choice),
    /// A color is being dragged, and has this value now.
    Tint(Part, Tint),
    /// The hex code of a color is being typed. It applies as soon as it is
    /// valid. The [`Tint`] is the color before the change.
    Hex(Part, Tint, String),
    /// Reset a color to the one of the theme.
    Reset(Part),
}

/// The code colors that are saved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Saved {
    pub choice: Choice,
    pub custom: Custom,
}

/// The code colors, and the change in progress.
#[derive(Default)]
pub struct State {
    pub saved: Saved,
    /// The hex code that is being typed, with the color it is for.
    typed: Option<(Part, String)>,
    is_dragged: bool,
}

impl From<Saved> for State {
    fn from(saved: Saved) -> Self {
        Self {
            saved,
            ..Self::default()
        }
    }
}

impl State {
    /// The hex code that is being typed for a color, if any.
    pub fn typed(&self, part: Part) -> Option<&str> {
        self.typed
            .as_ref()
            .filter(|(typed, _)| *typed == part)
            .map(|(_, text)| text.as_str())
    }

    pub(super) fn forget_typed(&mut self) {
        self.typed = None;
    }

    /// Whether a color is being dragged.
    pub(super) fn is_dragged(&self) -> bool {
        self.is_dragged
    }

    pub(super) fn release(&mut self) {
        self.is_dragged = false;
    }

    /// Apply a change. Returns whether it is complete and should be saved.
    pub(super) fn update(&mut self, message: Message) -> bool {
        let Saved { choice, custom } = &mut self.saved;
        match message {
            Message::Choose(chosen) => {
                // Custom colors that were never changed start as a copy of the
                // current code theme.
                if let (Choice::Custom, Choice::Published(id)) = (&chosen, &*choice)
                    && *custom == Custom::default()
                    && let Some(theme) = code::find(id)
                {
                    *custom = theme.into();
                }
                *choice = chosen;
            }
            Message::Tint(part, tint) => {
                custom.set(part, Some(tint));
                self.is_dragged = true;
                return false;
            }
            Message::Hex(part, start, text) => {
                let tint = start.with_hex(&text);
                self.typed = Some((part, text));
                if tint.is_none() {
                    return false;
                }
                custom.set(part, tint);
            }
            Message::Reset(part) => custom.set(part, None),
        }
        self.is_dragged = false;
        true
    }

    /// The colors that replace those of the theme. There are none for a code
    /// theme that this version doesn't know.
    pub(super) fn colors(&self) -> Colors {
        match &self.saved.choice {
            Choice::Match => Colors::NONE,
            Choice::Published(id) => code::find(id).map_or(Colors::NONE, Colors::from),
            Choice::Custom => self.saved.custom.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance;

    #[test]
    fn code_has_the_colors_of_the_theme_until_others_are_chosen() {
        let mut state = appearance::State::load();
        let design =
            |state: &appearance::State| (state.theme().design().clone(), state.palette().clone());
        let before = design(&state);
        let dracula = Choice::Published("dracula".into());
        state.update(appearance::Message::Code(Message::Choose(dracula.clone())));
        assert!(design(&state) != before);
        let restarted = appearance::State::load();
        assert_eq!(restarted.code.saved.choice, dracula);
        assert!(design(&restarted) == design(&state));

        // The custom colors start as a copy of the code theme.
        state.update(appearance::Message::Code(Message::Choose(Choice::Custom)));
        let theme = code::find("dracula").unwrap();
        assert_eq!(state.code.saved.custom, Custom::from(theme));
        state.update(appearance::Message::Code(Message::Choose(Choice::Match)));
        assert!(design(&state) == before);
        assert_eq!(appearance::State::load().code.saved, state.code.saved);

        let unknown = Choice::Published("from the future".into());
        state.update(appearance::Message::Code(Message::Choose(unknown)));
        assert!(design(&state) == before);
    }

    #[test]
    fn a_color_of_code_is_kept_once_it_is_let_go_or_written() {
        let mut state = appearance::State::load();
        state.update(appearance::Message::Code(Message::Choose(Choice::Custom)));
        let tint = Tint::new(30.0, 0.7, 0.8);
        state.update(appearance::Message::Code(Message::Tint(
            Part::Strings,
            tint,
        )));
        let kept = |part| appearance::State::load().code.saved.custom.get(part);
        assert_eq!(kept(Part::Strings), None);
        state.update(appearance::Message::Released);
        assert_eq!(kept(Part::Strings), Some(tint));

        let write =
            |text: &str| appearance::Message::Code(Message::Hex(Part::Values, tint, text.into()));
        state.update(write("#12"));
        assert_eq!(state.code.typed(Part::Values), Some("#12"));
        state.update(write("#123456"));
        assert_eq!(kept(Part::Values).unwrap().hex(), "#123456");
        state.update(appearance::Message::Code(Message::Reset(Part::Values)));
        assert_eq!(
            (kept(Part::Values), state.code.typed(Part::Values)),
            (None, None)
        );
    }
}
