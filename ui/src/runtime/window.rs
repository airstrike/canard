//! The window of the app.

mod placement;

use std::hash::Hash;
use std::time::Duration;

use iced::advanced::subscription::{self, EventStream, Hasher, Recipe};
use iced::futures::stream::{self, BoxStream, StreamExt};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::window::{self, Icon, Position, Settings};
use iced::{Event, Size, Subscription, Task, event, mouse};

pub use iced::window::{Id, close};
pub use placement::{Mode, Placement};

/// The logo, shown as the window icon on Windows and Linux.
const ICON: &[u8] = include_bytes!("../../assets/logo/window.png");

/// The size of the window when no earlier size was saved.
const SIZE: Size = Size::new(1280.0, 860.0);
/// The minimum size of the window.
const MIN: Size = Size::new(720.0, 480.0);

/// How long a window must stop moving and resizing before [`moved`] reports
/// it.
const STILL: Duration = Duration::from_millis(150);

/// The settings of the app's window. It opens at the `last` placement, adjusted
/// to the connected screens. Call [`arrange`] once it is open, and [`close`]
/// when [`closing`] reports that the user wants to close it. On macOS the
/// content extends under the title bar, below the window's own buttons.
pub fn settings(last: Option<Placement>) -> Settings {
    let last = last.map(|it| it.fitted(MIN));
    let position = last.and_then(|it| it.point(it.scale));
    let is_maximized = last.is_some_and(|it| it.mode == Mode::Maximized);
    let settings = Settings {
        size: last.map_or(SIZE, |it| it.size.into()),
        position: position.map_or(Position::Default, Position::Specific),
        // On macOS, winit would maximize the window before it moves it. So the
        // window starts hidden, and `arrange` shows it.
        visible: !(cfg!(target_os = "macos") && is_maximized),
        exit_on_close_request: false,
        min_size: Some(MIN),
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

/// The window icon. `None` on macOS, where only the app has an icon.
fn icon() -> Option<Icon> {
    if cfg!(target_os = "macos") {
        return None;
    }
    window::icon::from_file_data(ICON, None).ok()
}

/// Apply the parts of the placement that [`settings`] can't, once the window is
/// open. `scale` is the number of pixels per point in that window.
pub fn arrange<Message: Send + 'static>(
    Opened { id, scale }: Opened,
    last: Option<Placement>,
) -> Task<Message> {
    let Some(last) = last.map(|it| it.fitted(MIN)) else {
        return Task::none();
    };
    // The window opened with the scale of another screen, so its position is
    // wrong.
    let is_off = placement::unit(scale) != placement::unit(last.scale);
    let moved = match last.point(scale).filter(|_| is_off) {
        Some(position) => window::move_to(id, position),
        None => Task::none(),
    };
    let filled = match last.mode {
        Mode::Normal => Task::none(),
        Mode::Maximized if cfg!(target_os = "macos") => {
            window::maximize(id, true).chain(window::set_mode(id, window::Mode::Windowed))
        }
        Mode::Maximized => window::maximize(id, true),
        Mode::FullScreen => window::set_mode(id, window::Mode::Fullscreen),
    };
    moved.chain(filled)
}

/// Get the current placement of the window. `None` while it is minimized or
/// hidden.
pub fn placement() -> Task<Option<Placement>> {
    window::latest().then(|id| match id {
        Some(id) => window::is_minimized(id).then(move |is_minimized| {
            if is_minimized == Some(true) {
                return Task::done(None);
            }
            shown(id)
        }),
        None => Task::done(None),
    })
}

fn shown(id: Id) -> Task<Option<Placement>> {
    let mode = window::mode(id).then(move |mode| {
        window::is_maximized(id).map(move |is_maximized| match mode {
            window::Mode::Hidden => None,
            window::Mode::Fullscreen => Some(Mode::FullScreen),
            window::Mode::Windowed if is_maximized => Some(Mode::Maximized),
            window::Mode::Windowed => Some(Mode::Normal),
        })
    });
    mode.then(move |mode| {
        let Some(mode) = mode else {
            return Task::done(None);
        };
        window::scale_factor(id).then(move |scale| {
            window::size(id).then(move |size| {
                window::position(id).map(move |position| {
                    let unit = placement::unit(scale);
                    let placement = Placement {
                        position: position.map(|it| (it.x * unit, it.y * unit)),
                        size: (size.width, size.height),
                        scale,
                        mode,
                    };
                    Some(placement).filter(Placement::is_sound)
                })
            })
        })
    })
}

/// A window that has just opened.
#[derive(Debug, Clone, Copy)]
pub struct Opened {
    id: Id,
    /// The number of pixels per point in this window.
    scale: f32,
}

/// Sends each window that opens.
pub fn opened() -> Subscription<Opened> {
    event::listen_with(|event, _status, id| match event {
        Event::Window(window::Event::Opened { scale_factor, .. }) => Some(Opened {
            id,
            scale: scale_factor,
        }),
        _ => None,
    })
}

/// Sends the id of a window when the user asks to close it.
pub fn closing() -> Subscription<Id> {
    window::close_requests()
}

/// Sends once a window was moved or resized and then stayed still for `STILL`.
pub fn moved() -> Subscription<()> {
    subscription::from_recipe(Moved)
}

struct Moved;

impl Recipe for Moved {
    type Output = ();

    fn hash(&self, state: &mut Hasher) {
        std::any::TypeId::of::<Self>().hash(state);
    }

    fn stream(self: Box<Self>, events: EventStream) -> BoxStream<'static, ()> {
        let changes = events.filter_map(async |event| match event {
            subscription::Event::Interaction {
                event: Event::Window(window::Event::Moved(_) | window::Event::Resized(_)),
                ..
            } => Some(()),
            _ => None,
        });
        let moved = stream::unfold(Box::pin(changes), async |mut changes| {
            changes.next().await?;
            while let Ok(Some(())) = tokio::time::timeout(STILL, changes.next()).await {}
            Some(((), changes))
        });
        moved.boxed()
    }
}

/// Minimize the window to the Dock or the task bar.
pub fn minimize<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| window::minimize::<()>(id, true))
        .discard()
}

/// Restore the window if it is minimized, and give it the focus. On Wayland, an
/// app can do neither, so the desktop is asked to point the user to the window.
pub fn present<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| {
            if is_wayland() {
                let attention = window::UserAttention::Informational;
                return window::request_user_attention::<()>(id, Some(attention));
            }
            let shown = window::minimize::<()>(id, false);
            shown.chain(window::gain_focus(id))
        })
        .discard()
}

/// Whether the window is on a Wayland desktop. winit decides it the same way.
fn is_wayland() -> bool {
    let is_set = |name: &str| std::env::var(name).is_ok_and(|it| !it.is_empty());
    cfg!(target_os = "linux")
        && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .into_iter()
            .any(is_set)
}

/// Maximize the window, or restore its previous size.
pub fn zoom<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(window::toggle_maximize::<()>)
        .discard()
}

/// Whether the window has the keyboard focus. Sent at every change, and right
/// after the window opened.
pub fn focus() -> Subscription<bool> {
    event::listen_with(|event, _status, _window| match event {
        Event::Window(window::Event::Focused) => Some(true),
        Event::Window(window::Event::Unfocused) => Some(false),
        _ => None,
    })
}

/// A request to retrace a visit in this window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Back,
    Forward,
}

/// A mouse driver can send a browser key or a Mac shortcut in place of a side
/// button. Listen even if the widget under the pointer captured the press.
pub fn navigation() -> Subscription<Navigation> {
    event::listen_with(|event, _status, _window| match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Navigation::Back),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
            Some(Navigation::Forward)
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        }) => {
            let command = cfg!(target_os = "macos") && modifiers == Modifiers::COMMAND;
            match key.as_ref() {
                Key::Named(Named::BrowserBack) if modifiers.is_empty() => Some(Navigation::Back),
                Key::Named(Named::BrowserForward) if modifiers.is_empty() => {
                    Some(Navigation::Forward)
                }
                Key::Character("[") if command => Some(Navigation::Back),
                Key::Character("]") if command => Some(Navigation::Forward),
                _ => None,
            }
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{press, press_named};
    use iced::Point;
    use iced::mouse::Button;

    async fn check_navigation(events: &[Event], expected: &[Navigation]) {
        for status in [event::Status::Ignored, event::Status::Captured] {
            let window = Id::unique();
            let events =
                stream::iter(events.to_vec()).map(move |event| subscription::Event::Interaction {
                    window,
                    event,
                    status,
                });
            let mut recipes = subscription::into_recipes(navigation());
            let recipe = recipes.pop().unwrap();
            let actual = recipe.stream(events.boxed()).collect::<Vec<_>>().await;
            assert_eq!(actual, expected, "{status:?}");
        }
    }

    #[tokio::test]
    async fn side_buttons_navigate_once_on_press_even_above_a_widget_that_captures_them() {
        let buttons = [
            Button::Back,
            Button::Forward,
            Button::Middle,
            Button::Right,
            Button::Other(3),
        ];
        let events = buttons.map(|button| {
            [
                Event::Mouse(mouse::Event::ButtonPressed(button)),
                Event::Mouse(mouse::Event::ButtonReleased(button)),
            ]
        });
        check_navigation(
            events.as_flattened(),
            &[Navigation::Back, Navigation::Forward],
        )
        .await;
    }

    #[tokio::test]
    async fn driver_keys_navigate_without_repeats_or_editing_shortcuts() {
        let none = Modifiers::empty();
        let command = Modifiers::COMMAND;
        let mut held = press_named(none, Named::BrowserBack);
        if let Event::Keyboard(keyboard::Event::KeyPressed { repeat, .. }) = &mut held {
            *repeat = true;
        }
        let events = [
            press_named(none, Named::BrowserBack),
            held,
            press_named(none, Named::BrowserForward),
            press_named(Modifiers::SHIFT, Named::BrowserBack),
            press_named(command, Named::ArrowLeft),
            press_named(command, Named::ArrowRight),
            press(none, '['),
            press(none, ']'),
            press(command | Modifiers::SHIFT, '['),
            press(command | Modifiers::ALT, ']'),
        ];
        let both = [Navigation::Back, Navigation::Forward];
        check_navigation(&events, &both).await;
        let brackets = [press(command, '['), press(command, ']')];
        let expected = if cfg!(target_os = "macos") {
            &both[..]
        } else {
            &[]
        };
        check_navigation(&brackets, expected).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_that_keeps_moving_is_reported_once() {
        let moves = stream::iter(0..20).then(async |step| {
            tokio::time::sleep(STILL / 2).await;
            subscription::Event::Interaction {
                window: Id::unique(),
                event: Event::Window(window::Event::Moved(Point::new(step as f32, 0.0))),
                status: event::Status::Ignored,
            }
        });
        let moves = moves.chain(stream::pending()).boxed();
        let mut moved = Box::new(Moved).stream(moves);
        assert_eq!(moved.next().await, Some(()));
        let more = tokio::time::timeout(STILL * 10, moved.next()).await;
        assert!(more.is_err());
    }

    #[test]
    fn a_window_opens_with_the_defaults_without_a_saved_position() {
        let settings = settings(None);
        assert_eq!((settings.size, settings.visible), (SIZE, true));
        assert!(matches!(settings.position, Position::Default));
    }

    #[test]
    fn the_icon_of_the_window_can_be_read() {
        let icon = window::icon::from_file_data(ICON, None).unwrap();
        let (_, size) = icon.into_raw();
        assert_eq!(size, Size::new(64, 64));
    }
}
