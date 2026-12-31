//! The interface and code families. A choice only replaces the current
//! family once the renderer has loaded it.

use ui::font;
use ui::runtime::Task;

#[derive(Debug, Clone)]
pub enum Message {
    /// A font picker came into view.
    Shown,
    Listed(font::Catalog),
    Choose(Role, Option<String>),
    /// The picker closed without choosing a family.
    Dismiss,
    Loaded(u64, Result<(), String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Interface,
    Code,
}

#[derive(Default)]
pub struct State {
    catalog: Option<font::Catalog>,
    is_listing: bool,
    interface: Choice,
    code: Choice,
    next: u64,
}

impl From<Saved> for State {
    fn from(saved: Saved) -> Self {
        let mut state = Self::default();
        state.interface.saved = saved.interface;
        state.code.saved = saved.code;
        state
    }
}

impl State {
    /// With the bundled defaults, defer discovery until a picker is visible.
    pub(super) fn start(&mut self) -> Task<Message> {
        if self.interface.saved.is_some() || self.code.saved.is_some() {
            self.update(Message::Shown)
        } else {
            Task::none()
        }
    }

    /// Load the families again that were still loading when the window was
    /// closed. Without a window, that never finishes.
    pub(super) fn resume(&mut self) -> Task<Message> {
        let roles = [Role::Interface, Role::Code];
        let pending = roles.map(|role| {
            let status = &mut self.choice_mut(role).status;
            match std::mem::take(status) {
                Status::Loading { name, .. } => Some(name),
                other => {
                    *status = other;
                    None
                }
            }
        });
        let loads = roles.into_iter().zip(pending);
        Task::batch(loads.map(|(role, name)| self.choose(role, name)))
    }

    pub fn catalog(&self) -> Option<&font::Catalog> {
        self.catalog.as_ref()
    }

    pub fn choice(&self, role: Role) -> &Choice {
        match role {
            Role::Interface => &self.interface,
            Role::Code => &self.code,
        }
    }

    pub(super) fn saved(&self) -> Saved {
        Saved {
            interface: self.interface.saved.clone(),
            code: self.code.saved.clone(),
        }
    }

    pub(super) fn apply(&self, theme: &mut ui::Theme, weight: font::typography::Weight) {
        font::apply(theme, self.interface.active(), self.code.active(), weight);
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Dismiss => return Task::none(),
            Message::Shown => {
                if self.is_listing || self.catalog.is_some() {
                    return Task::none();
                }
                self.is_listing = true;
                return font::catalog().map(Message::Listed);
            }
            Message::Listed(catalog) => {
                self.is_listing = false;
                self.catalog = Some(catalog);
                return Task::batch([Role::Interface, Role::Code].map(|role| {
                    let name = self.choice(role).saved.clone();
                    self.choose(role, name)
                }));
            }
            Message::Choose(role, name) => {
                if name.is_some() {
                    return self.choose(role, name);
                }
                *self.choice_mut(role) = Choice::default();
            }
            Message::Loaded(request, result) => {
                for choice in [&mut self.interface, &mut self.code] {
                    choice.finish(request, &result);
                }
            }
        }
        Task::none()
    }

    fn choice_mut(&mut self, role: Role) -> &mut Choice {
        match role {
            Role::Interface => &mut self.interface,
            Role::Code => &mut self.code,
        }
    }

    fn choose(&mut self, role: Role, name: Option<String>) -> Task<Message> {
        let Some(family) = name else {
            return Task::none();
        };
        if self.choice(role).active() == Some(&family) {
            self.choice_mut(role).status = Status::Idle;
            return Task::none();
        }
        // A family chosen for both roles needs just one download.
        let existing = [&self.interface, &self.code]
            .into_iter()
            .find_map(|choice| match &choice.status {
                Status::Loading { request, name } if *name == family => Some(*request),
                _ => None,
            });
        if let Some(request) = existing {
            self.choice_mut(role).status = Status::Loading {
                request,
                name: family,
            };
            return Task::none();
        }
        let Some(catalog) = &self.catalog else {
            return Task::none();
        };
        let request = self.next;
        self.next += 1;
        let load = catalog.load(&family);
        self.choice_mut(role).status = Status::Loading {
            request,
            name: family,
        };
        load.map(move |result| Message::Loaded(request, result))
    }
}

/// The last successful choice survives a failed download, including when
/// restoring it on launch without a connection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Saved {
    pub interface: Option<String>,
    pub code: Option<String>,
}

#[derive(Default)]
pub struct Choice {
    saved: Option<String>,
    is_ready: bool,
    status: Status,
}

impl Choice {
    /// A saved family might no longer be installed.
    fn active(&self) -> Option<&str> {
        self.saved.as_deref().filter(|_| self.is_ready)
    }

    pub fn selected(&self) -> Option<&str> {
        match &self.status {
            Status::Loading { name, .. } => Some(name),
            _ => self.saved.as_deref(),
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.status, Status::Loading { .. })
    }

    pub fn failure(&self) -> Option<(&str, &str)> {
        match &self.status {
            Status::Failed { name, reason } => Some((name, reason)),
            _ => None,
        }
    }

    fn finish(&mut self, id: u64, result: &Result<(), String>) {
        let Status::Loading { request, name } = &self.status else {
            return;
        };
        if *request != id {
            return;
        }
        self.status = match result {
            Ok(()) => {
                self.saved = Some(name.clone());
                self.is_ready = true;
                Status::Idle
            }
            Err(reason) => Status::Failed {
                name: name.clone(),
                reason: reason.clone(),
            },
        };
    }
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Loading {
        request: u64,
        name: String,
    },
    Failed {
        name: String,
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance;
    use ui::testing;

    fn pick(role: Role, family: &str) -> Message {
        Message::Choose(role, Some(family.to_owned()))
    }

    fn choose(state: &mut State, role: Role, name: &str) -> u64 {
        let _ = state.update(pick(role, name));
        let Status::Loading { request, .. } = state.choice(role).status else {
            panic!("expected a pending font");
        };
        request
    }

    #[test]
    fn a_shared_request_can_be_reset_in_either_role() {
        let mut state = State::default();
        let _ = state.update(Message::Listed(font::Catalog::default()));
        let first = choose(&mut state, Role::Interface, "Lato");
        assert_eq!(first, choose(&mut state, Role::Code, "Lato"));
        let _ = state.update(Message::Choose(Role::Interface, None));
        let _ = state.update(Message::Loaded(first, Ok(())));
        assert_eq!(state.interface.active(), None);
        assert_eq!(state.code.active(), Some("Lato"));
        let previous = choose(&mut state, Role::Code, "Public Sans");
        let current = choose(&mut state, Role::Code, "Noto Sans");
        let _ = state.update(Message::Loaded(current, Ok(())));
        let _ = state.update(Message::Loaded(previous, Ok(())));
        assert_eq!(state.code.active(), Some("Noto Sans"));
    }

    #[test]
    fn a_failed_download_keeps_the_last_choice_and_can_be_retried() {
        let mut state = State::default();
        let _ = state.update(Message::Listed(font::Catalog::default()));
        let previous = choose(&mut state, Role::Interface, "Lato");
        let _ = state.update(Message::Loaded(previous, Ok(())));
        let next = choose(&mut state, Role::Interface, "Public Sans");
        assert_eq!(state.interface.selected(), Some("Public Sans"));
        assert_eq!(state.interface.active(), Some("Lato"));
        let _ = state.update(Message::Loaded(next, Err("Offline".into())));
        assert_eq!(state.interface.failure(), Some(("Public Sans", "Offline")));
        assert_eq!(state.interface.selected(), Some("Lato"));
        assert_eq!(state.saved().interface.as_deref(), Some("Lato"));
        let retry = choose(&mut state, Role::Interface, "Public Sans");
        assert_ne!(retry, next);
        let _ = state.update(Message::Loaded(next, Ok(())));
        assert!(state.interface.is_loading());
        let _ = state.update(Message::Loaded(retry, Ok(())));
        assert_eq!(state.interface.active(), Some("Public Sans"));
        assert!(state.interface.failure().is_none());
    }

    #[test]
    fn what_was_loading_when_the_window_closed_is_loaded_again() {
        let mut state = State::default();
        let _ = state.update(Message::Listed(font::Catalog::default()));
        let lost = choose(&mut state, Role::Interface, "Lato");
        assert_eq!(lost, choose(&mut state, Role::Code, "Lato"));
        let _ = state.resume();
        let Status::Loading { request, .. } = state.interface.status else {
            panic!("expected a pending font");
        };
        assert_ne!(request, lost);
        let _ = state.update(Message::Loaded(request, Ok(())));
        assert_eq!(state.interface.active(), Some("Lato"));
        assert_eq!(state.code.active(), Some("Lato"));
        let _ = state.resume();
        assert!(!state.interface.is_loading());
    }

    #[tokio::test]
    async fn a_missing_saved_family_uses_the_default_until_a_retry_or_reset() {
        let mut state = State::from(Saved {
            interface: Some("Missing family from another computer".into()),
            code: Some(font::UI_FAMILY.into()),
        });
        let listed = testing::first(state.start()).await.unwrap();
        let loaded = testing::finish(state.update(listed)).await;
        for result in loaded {
            let _ = state.update(result);
        }
        assert!(state.interface.failure().is_some());
        assert_eq!(state.interface.active(), None);
        assert_eq!(state.code.active(), Some(font::UI_FAMILY));
        assert!(state.saved().interface.is_some());
        let _ = state.update(Message::Choose(Role::Interface, None));
        assert_eq!(state.saved().interface, None);
        assert!(state.interface.failure().is_none());
    }

    #[tokio::test]
    async fn fonts_survive_theme_changes_and_relaunch_and_reset_independently() {
        let mut state = appearance::State::load();
        assert!(testing::finish(state.start()).await.is_empty());
        assert!(state.fonts.catalog().is_none());
        let listed = testing::first(state.change(appearance::Message::Font(Message::Shown))).await;
        state.update(listed.unwrap());
        state.update(appearance::Message::Typography(Some((
            font::typography::Field::InterfaceWeight,
            600.0,
        ))));
        let set = |role, name| appearance::Message::Font(pick(role, name));
        for (role, name) in [
            (Role::Interface, font::MONO_FAMILY),
            (Role::Code, font::UI_FAMILY),
        ] {
            let task = state.change(set(role, name));
            let saved = appearance::load().fonts;
            assert_eq!(saved, state.fonts.saved());
            state.update(testing::first(task).await.unwrap());
            assert_ne!(saved, appearance::load().fonts);
        }
        state.update(appearance::Message::Gradient(false));
        assert_eq!(state.theme().font_sans.regular, font::MONO);
        assert_eq!(
            state.theme().font_sans.medium,
            state.theme().font_sans.semibold
        );
        assert_eq!(state.theme().font_mono, font::UI);
        let mut restored = appearance::State::load();
        assert_eq!(restored.theme().font_sans.regular, font::UI);
        let listed = testing::first(restored.start()).await.unwrap();
        for message in testing::finish(restored.change(listed)).await {
            restored.update(message);
        }
        assert_eq!(restored.theme().font_sans.regular, font::MONO);
        assert_eq!(
            restored.theme().font_sans.medium,
            state.theme().font_sans.semibold
        );
        assert_eq!(restored.theme().font_mono, font::UI);
        let reset = |role| appearance::Message::Font(Message::Choose(role, None));
        restored.update(reset(Role::Code));
        assert_eq!(restored.theme().font_mono, font::MONO);
        assert_eq!(restored.theme().font_sans.regular, font::MONO);
        restored.update(reset(Role::Interface));
        assert_eq!(restored.theme().font_sans.regular, font::UI);
        assert_eq!(
            restored.theme().font_sans.medium,
            restored.theme().font_sans.semibold
        );
        assert_eq!(appearance::load().fonts, Saved::default());
    }
}
