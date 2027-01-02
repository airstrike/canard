//! The menu bar of the system.

#[cfg(all(not(test), target_os = "macos"))]
mod app;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc;
use ui::runtime::menu::{self, Bar, Entry, Menu, Role};
use ui::runtime::{Task, keyboard, window};
use ui::theme::scheme::{self, Family, Mode};

use crate::appearance::{Choice, Pick};
use crate::shortcut;

/// The page of the project on GitHub.
pub const PROJECT: &str = env!("CARGO_PKG_REPOSITORY");

/// A message of the menu bar.
#[derive(Debug, Clone)]
pub enum Message {
    /// The app has started, and macOS has created the app menu.
    Started,
    Settings,
    /// Check for a new version.
    CheckForUpdates,
    AddOrganization,
    Theme(Choice),
    /// Hide muted channels in the sidebar, or show them.
    HideMuted(bool),
    CollapseGroups,
    Minimize,
    Zoom,
    Shortcuts,
    Project,
}

/// An instruction for the parent.
#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    /// Add "Check for Updates…" to the app menu.
    Complete,
    Settings,
    CheckForUpdates,
    AddOrganization,
    Theme(Choice),
    HideMuted(bool),
    CollapseGroups,
    /// Show the dialog with the keyboard shortcuts.
    Shortcuts,
}

/// The menus next to the app menu, which macOS creates itself.
pub fn view(situation: Situation<'_>) -> Bar<Message> {
    let organization = situation.organization;
    let command = keyboard::Modifiers::COMMAND;
    let file = Menu::new("File")
        .push(
            menu::item("Add Organization\u{2026}")
                .on_press(Message::AddOrganization)
                .enabled(situation.is_signed_in),
        )
        .push(menu::separator())
        .push(
            menu::settings("Settings\u{2026}")
                .on_press(Message::Settings)
                .enabled(organization.is_some()),
        );
    let hides_muted = organization.is_some_and(|it| it.hides_muted);
    let view = Menu::new("View")
        .push(themes(situation.theme))
        .push(menu::separator())
        .push(
            menu::item("Hide Muted Channels")
                .checked(hides_muted)
                .on_press(Message::HideMuted(!hides_muted))
                .enabled(organization.is_some()),
        )
        .push(
            menu::item("Collapse All Groups")
                .on_press(Message::CollapseGroups)
                .enabled(organization.is_some()),
        );
    let window = Menu::new("Window")
        .role(Role::Window)
        .push(
            menu::item("Minimize")
                .on_press(Message::Minimize)
                .shortcut(command, 'm'),
        )
        .push(menu::item("Zoom").on_press(Message::Zoom));
    let shortcuts = menu::item("Keyboard Shortcuts")
        .on_press(Message::Shortcuts)
        .enabled(situation.is_signed_in);
    let shortcuts = match shortcut::of_list() {
        Some((modifiers, key)) => shortcuts.shortcut(modifiers, key),
        None => shortcuts,
    };
    let help = Menu::new("Help")
        .role(Role::Help)
        .push(shortcuts)
        .push(menu::separator())
        .push(menu::item("Canard on GitHub").on_press(Message::Project));
    menu::bar([file, menu::edit(), view, window, help])
}

/// Handle a message.
pub fn update(message: Message) -> ui::Action<Instruction, Message> {
    use ui::Action;
    match message {
        Message::Settings => Action::instruction(Instruction::Settings),
        Message::Started => Action::instruction(Instruction::Complete),
        Message::CheckForUpdates => Action::instruction(Instruction::CheckForUpdates),
        Message::AddOrganization => Action::instruction(Instruction::AddOrganization),
        Message::Theme(choice) => Action::instruction(Instruction::Theme(choice)),
        Message::HideMuted(hides) => Action::instruction(Instruction::HideMuted(hides)),
        Message::CollapseGroups => Action::instruction(Instruction::CollapseGroups),
        Message::Shortcuts => Action::instruction(Instruction::Shortcuts),
        Message::Minimize => Action::task(window::minimize()),
        Message::Zoom => Action::task(window::zoom()),
        Message::Project => {
            if let Err(err) = open::that_detached(PROJECT) {
                tracing::warn!("Failed to open the project page: {err}");
            }
            Action::task(Task::none())
        }
    }
}

fn themes(current: &Choice) -> Menu<Message> {
    let theme = |title: &str, choice: Choice| -> Entry<Message> {
        menu::item(title)
            .checked(choice == *current)
            .on_press(Message::Theme(choice))
            .into()
    };
    let group = |entries: Vec<scheme::Entry>| {
        let built_in =
            |it: scheme::Entry| theme(it.name, Choice::Fixed(Pick::BuiltIn(it.id.into())));
        entries.into_iter().map(built_in).collect::<Vec<_>>()
    };
    let groups = |family: Family| family.entries().map(|(_, entries)| group(entries));
    let [dark, light] = groups(Family::Classic);
    let classic = Menu::new(Family::Classic.name())
        .extend(dark)
        .push(menu::separator())
        .extend(light);
    let [dark, light] = groups(Family::Canard);
    Menu::new("Theme")
        .push(theme("Same as Device", Choice::Device))
        .push(menu::separator())
        .extend(dark)
        .push(menu::separator())
        .extend(light)
        .push(menu::separator())
        .push(classic)
        .extend(Mode::ALL.map(|mode| {
            let name = scheme::Custom::new(mode).name();
            theme(name, Choice::Fixed(Pick::Custom(mode)))
        }))
}

/// The state of the app that the menus depend on.
#[derive(Debug, Clone, Copy)]
pub struct Situation<'a> {
    pub theme: &'a Choice,
    /// Whether the organizations are shown, instead of the login screen.
    pub is_signed_in: bool,
    /// The organization that is shown. `None` if it isn't connected.
    pub organization: Option<Organization>,
}

/// The settings of the shown organization that the menus display.
#[derive(Debug, Clone, Copy)]
pub struct Organization {
    pub hides_muted: bool,
}

/// The "Check for Updates…" item in the app menu of macOS.
pub struct UpdateItem {
    is_enabled: Arc<AtomicBool>,
    /// Sends when the user selects the item. `None` after the item was added.
    chosen: Option<mpsc::UnboundedSender<()>>,
}

impl UpdateItem {
    /// Create the item, without adding it to the menu. The task reports each
    /// click on it, and runs as long as the app.
    pub fn new() -> (Self, Task<Message>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        let item = Self {
            is_enabled: Arc::default(),
            chosen: Some(sender),
        };
        let clicks = Task::sip(
            sipper::sipper(async move |mut output| {
                let mut receiver = receiver;
                while let Some(()) = receiver.recv().await {
                    output.send(Message::CheckForUpdates).await;
                }
                std::future::pending::<sipper::Never>().await
            }),
            |message| message,
            |never| match never {},
        );
        // This message arrives after the app has started, when the menu exists.
        (item, Task::batch([Task::done(Message::Started), clicks]))
    }

    /// Add the item to the menu.
    pub fn install(&mut self) {
        let Some(chosen) = self.chosen.take() else {
            return;
        };
        #[cfg(all(not(test), target_os = "macos"))]
        app::Connections::new(chosen, self.is_enabled.clone()).install();
        #[cfg(not(all(not(test), target_os = "macos")))]
        drop(chosen);
    }

    /// Enable or disable the item.
    pub fn enable(&self, is_enabled: bool) {
        self.is_enabled.store(is_enabled, Ordering::Relaxed);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use menu::description;

    fn items(menus: &[description::Entry]) -> Vec<&description::Item> {
        menus
            .iter()
            .flat_map(|entry| match entry {
                description::Entry::Item(item) => vec![item],
                description::Entry::Submenu(menu) => items(menu.entries()),
                _ => Vec::new(),
            })
            .collect()
    }

    fn enabled(situation: Situation<'_>) -> Vec<String> {
        let bar = view(situation);
        bar.menus()
            .iter()
            .filter(|menu| ["File", "View"].contains(&menu.title()))
            .flat_map(|menu| items(menu.entries()))
            .filter(|item| item.is_enabled())
            .map(|item| item.title().to_owned())
            .collect()
    }

    #[test]
    fn items_that_need_an_organization_are_disabled_without_one() {
        let theme = Choice::default();
        let mut situation = Situation {
            theme: &theme,
            is_signed_in: false,
            organization: None,
        };
        let titles = [
            "Add Organization\u{2026}",
            "Settings\u{2026}",
            "Hide Muted Channels",
            "Collapse All Groups",
        ];
        let shown = enabled(situation);
        assert!(
            titles
                .iter()
                .all(|title| !shown.contains(&(*title).to_owned()))
        );
        assert!(shown.contains(&"Midnight".to_owned()));
        situation.is_signed_in = true;
        situation.organization = Some(Organization { hides_muted: true });
        let shown = enabled(situation);
        assert!(
            titles
                .iter()
                .all(|title| shown.contains(&(*title).to_owned()))
        );
    }

    #[test]
    fn the_marks_show_the_theme_and_whether_muted_channels_hide() {
        let theme = Choice::Fixed(Pick::BuiltIn("ash".into()));
        let bar = view(Situation {
            theme: &theme,
            is_signed_in: true,
            organization: Some(Organization { hides_muted: true }),
        });
        let checked: Vec<&str> = bar
            .menus()
            .iter()
            .flat_map(|menu| items(menu.entries()))
            .filter(|item| item.is_checked())
            .map(description::Item::title)
            .collect();
        assert_eq!(checked, ["Ash", "Hide Muted Channels"]);
    }
}
