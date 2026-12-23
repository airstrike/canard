//! The window of the app.

pub use iced::window::Id;
use iced::window::{self, Icon, Settings};
use iced::{Event, Size, Subscription, Task, event};

/// The logo, for the systems that show it on a window.
const ICON: &[u8] = include_bytes!("../../assets/logo/window.png");

/// The window the app opens in. On macOS its content reaches the top edge,
/// below the window's own buttons.
pub fn settings() -> Settings {
    let settings = Settings {
        size: Size::new(1280.0, 860.0),
        min_size: Some(Size::new(720.0, 480.0)),
        icon: icon(),
        ..Settings::default()
    };
    #[cfg(target_os = "macos")]
    let settings = Settings {
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
            ..window::settings::PlatformSpecific::default()
        },
        ..settings
    };
    // Desktops find the name and the icon of the app in `canard.desktop`.
    #[cfg(target_os = "linux")]
    let settings = Settings {
        platform_specific: window::settings::PlatformSpecific {
            application_id: "canard".into(),
            ..window::settings::PlatformSpecific::default()
        },
        ..settings
    };
    settings
}

/// On macOS the icon belongs to the app, and not to its windows.
fn icon() -> Option<Icon> {
    if cfg!(target_os = "macos") {
        return None;
    }
    window::icon::from_file_data(ICON, None).ok()
}

/// Put the window away in the Dock or the task bar.
pub fn minimize<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| window::minimize::<()>(id, true))
        .discard()
}

/// Bring the window to the front, wherever it was put away.
pub fn present<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| {
            let shown = window::minimize::<()>(id, false);
            shown.chain(window::gain_focus(id))
        })
        .discard()
}

/// Let the window fill the screen, or give it its size back.
pub fn zoom<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(window::toggle_maximize::<()>)
        .discard()
}

/// Hear whether the window has the keyboard, each time that changes. It is
/// told right after the window opened, too.
pub fn focus() -> Subscription<bool> {
    event::listen_with(|event, _status, _window| match event {
        Event::Window(window::Event::Focused) => Some(true),
        Event::Window(window::Event::Unfocused) => Some(false),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_of_the_window_can_be_read() {
        let icon = window::icon::from_file_data(ICON, None).unwrap();
        let (_, size) = icon.into_raw();
        assert_eq!(size, Size::new(64, 64));
    }
}
