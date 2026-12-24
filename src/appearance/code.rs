//! Which colors code has, whatever the theme around it.

use ui::theme::code::{self, Colors, Custom, Part};
use ui::theme::scheme::Tint;

/// Where the colors of code come from.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Choice {
    /// The theme of the app.
    #[default]
    Match,
    /// The published theme with this id.
    Published(String),
    /// One's own colors.
    Custom,
}

/// What is chosen about code.
#[derive(Debug, Clone)]
pub enum Message {
    Choose(Choice),
    /// A color is dragged through this one.
    Tint(Part, Tint),
    /// A color is being written, and counts once it is one. It starts from the
    /// one that was there.
    Hex(Part, Tint, String),
    /// Have a color go with the theme again.
    Reset(Part),
}

/// What is kept.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Saved {
    pub choice: Choice,
    pub custom: Custom,
}

/// What was chosen for code, and what is being changed about it.
#[derive(Default)]
pub struct State {
    pub saved: Saved,
    /// The color that is being written.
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
    /// What someone is writing as the color of a part.
    pub fn typed(&self, part: Part) -> Option<&str> {
        self.typed
            .as_ref()
            .filter(|(typed, _)| *typed == part)
            .map(|(_, text)| text.as_str())
    }

    pub(super) fn forget_typed(&mut self) {
        self.typed = None;
    }

    /// Whether a color was dragged and not let go yet.
    pub(super) fn is_dragged(&self) -> bool {
        self.is_dragged
    }

    pub(super) fn settle(&mut self) {
        self.is_dragged = false;
    }

    /// Take in a change, and tell whether it is one to keep.
    pub(super) fn update(&mut self, message: Message) -> bool {
        let Saved { choice, custom } = &mut self.saved;
        match message {
            Message::Choose(chosen) => {
                // The first colors of one's own are those that were there.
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

    /// The colors that code has apart from the theme. One that is not known
    /// here goes with the theme.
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
        let look =
            |state: &appearance::State| (state.theme().design().clone(), state.inks().clone());
        let before = look(&state);
        let dracula = Choice::Published("dracula".into());
        state.update(appearance::Message::Code(Message::Choose(dracula.clone())));
        assert!(look(&state) != before);
        let restarted = appearance::State::load();
        assert_eq!(restarted.code.saved.choice, dracula);
        assert!(look(&restarted) == look(&state));

        // One's own start from there.
        state.update(appearance::Message::Code(Message::Choose(Choice::Custom)));
        let theme = code::find("dracula").unwrap();
        assert_eq!(state.code.saved.custom, Custom::from(theme));
        state.update(appearance::Message::Code(Message::Choose(Choice::Match)));
        assert!(look(&state) == before);
        assert_eq!(appearance::State::load().code.saved, state.code.saved);

        let unknown = Choice::Published("from the future".into());
        state.update(appearance::Message::Code(Message::Choose(unknown)));
        assert!(look(&state) == before);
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
        state.update(appearance::Message::Settled);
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
