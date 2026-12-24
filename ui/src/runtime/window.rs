//! The window of the app.

mod placement;

use std::hash::Hash;
use std::time::Duration;

use iced::advanced::subscription::{self, EventStream, Hasher, Recipe};
use iced::futures::stream::{self, BoxStream, StreamExt};
use iced::window::{self, Icon, Position, Settings};
use iced::{Event, Size, Subscription, Task, event};

pub use iced::window::{Id, close};
pub use placement::{Mode, Placement};

/// The logo, shown as the window icon on Windows and Linux.
const ICON: &[u8] = include_bytes!("../../assets/logo/window.png");

/// The size of the window when no earlier size was saved.
const SIZE: Size = Size::new(1280.0, 860.0);
/// The minimum size of the window.
const LEAST: Size = Size::new(720.0, 480.0);

/// How long a window must stop moving and resizing before [`settled`] reports
/// it.
const STILL: Duration = Duration::from_millis(150);

/// The settings of the app's window. It opens at the `last` placement, adjusted
/// to the connected screens. Call [`arrange`] once it is open, and [`close`]
/// when [`closing`] reports that the user wants to close it. On macOS the
/// content extends under the title bar, below the window's own buttons.
pub fn settings(last: Option<Placement>) -> Settings {
    let last = last.map(|it| it.fitted(LEAST));
    let position = last.and_then(|it| it.point(it.scale));
    let is_maximized = last.is_some_and(|it| it.mode == Mode::Maximized);
    let settings = Settings {
        size: last.map_or(SIZE, |it| it.size.into()),
        position: position.map_or(Position::Default, Position::Specific),
        // On macOS, winit would maximize the window before it moves it. So the
        // window starts hidden, and `arrange` shows it.
        visible: !(cfg!(target_os = "macos") && is_maximized),
        exit_on_close_request: false,
        min_size: Some(LEAST),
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
    let Some(last) = last.map(|it| it.fitted(LEAST)) else {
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
pub fn settled() -> Subscription<()> {
    subscription::from_recipe(Settled)
}

struct Settled;

impl Recipe for Settled {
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
        let settled = stream::unfold(Box::pin(changes), async |mut changes| {
            changes.next().await?;
            while let Ok(Some(())) = tokio::time::timeout(STILL, changes.next()).await {}
            Some(((), changes))
        });
        settled.boxed()
    }
}

/// Minimize the window to the Dock or the task bar.
pub fn minimize<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| window::minimize::<()>(id, true))
        .discard()
}

/// Restore the window if it is minimized, and give it the focus.
pub fn present<Message: Send + 'static>() -> Task<Message> {
    window::latest()
        .and_then(|id| {
            let shown = window::minimize::<()>(id, false);
            shown.chain(window::gain_focus(id))
        })
        .discard()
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

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    #[tokio::test(start_paused = true)]
    async fn a_window_that_moves_on_and_on_is_told_of_once() {
        let moves = stream::iter(0..20).then(async |step| {
            tokio::time::sleep(STILL / 2).await;
            subscription::Event::Interaction {
                window: Id::unique(),
                event: Event::Window(window::Event::Moved(Point::new(step as f32, 0.0))),
                status: event::Status::Ignored,
            }
        });
        let moves = moves.chain(stream::pending()).boxed();
        let mut settled = Box::new(Settled).stream(moves);
        assert_eq!(settled.next().await, Some(()));
        let more = tokio::time::timeout(STILL * 10, settled.next()).await;
        assert!(more.is_err());
    }

    #[test]
    fn a_window_opens_as_ever_where_nothing_is_known() {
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
