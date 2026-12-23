//! The menu bar of the operating system.

use iced::keyboard::{self, Modifiers, key};
use iced::{Event, Subscription, event, window};

pub use iced::menu::description;
pub use iced::menu::{Bar, Entry, Item, Menu, Role, edit, item, separator};

/// A menu bar of these menus. Only macOS has one, and it is empty elsewhere.
pub fn bar<Message>(menus: impl IntoIterator<Item = Menu<Message>>) -> Bar<Message> {
    if cfg!(target_os = "macos") {
        Bar::new(menus)
    } else {
        Bar::new([])
    }
}

/// An item that opens the settings, with the shortcut they have everywhere.
pub fn settings<Message>(title: &str) -> Item<Message> {
    item(title).shortcut(Modifiers::COMMAND, ',')
}

/// Hear the shortcut of [`settings`] where there is no menu bar to hear it,
/// so that it always counts once.
pub fn settings_shortcut() -> Subscription<()> {
    if cfg!(target_os = "macos") {
        Subscription::none()
    } else {
        event::listen_with(opens_settings)
    }
}

/// Whatever has the focus, since no field has a use for this key.
fn opens_settings(event: Event, _status: event::Status, _window: window::Id) -> Option<()> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key: key::Key::Character(character),
        modifiers,
        repeat: false,
        ..
    }) = event
    else {
        return None;
    };
    (character == "," && modifiers == Modifiers::COMMAND).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(modifiers: Modifiers, repeat: bool, status: event::Status) -> Option<()> {
        let key = key::Key::Character(",".into());
        let event = Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(key::Code::Comma),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat,
        });
        opens_settings(event, status, window::Id::unique())
    }

    #[test]
    fn the_shortcut_opens_the_settings_even_from_a_text_field() {
        for status in [event::Status::Ignored, event::Status::Captured] {
            assert_eq!(press(Modifiers::COMMAND, false, status), Some(()));
        }
    }

    #[test]
    fn a_comma_that_is_typed_or_held_does_not_open_them() {
        let status = event::Status::Ignored;
        assert_eq!(press(Modifiers::empty(), false, status), None);
        assert_eq!(press(Modifiers::COMMAND, true, status), None);
        let more = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(press(more, false, status), None);
    }

    #[test]
    fn only_macos_gets_a_menu_bar() {
        let menus = bar::<()>([edit()]);
        assert_eq!(menus.is_empty(), !cfg!(target_os = "macos"));
    }
}
