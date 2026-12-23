//! The screens there are. iced only knows them once a window is on them.

use iced::Rectangle;

/// Where each screen is, in what the system counts positions in. It is empty
/// where that is not known.
#[cfg(target_os = "macos")]
pub fn all() -> Vec<Rectangle> {
    use core_graphics::display::CGDisplay;

    let screens = CGDisplay::active_displays().unwrap_or_default();
    let bounds = screens.into_iter().map(|id| CGDisplay::new(id).bounds());
    bounds
        .map(|it| Rectangle {
            x: it.origin.x as f32,
            y: it.origin.y as f32,
            width: it.size.width as f32,
            height: it.size.height as f32,
        })
        .collect()
}

/// Where each screen is, in what the system counts positions in. It is empty
/// where that is not known.
#[cfg(windows)]
pub fn all() -> Vec<Rectangle> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn add(_: HMONITOR, _: HDC, bounds: *mut RECT, screens: LPARAM) -> BOOL {
        // SAFETY: Windows passes a rectangle, and `all` a list that nothing
        // else uses meanwhile.
        let (bounds, screens) = unsafe { (&*bounds, &mut *(screens.0 as *mut Vec<Rectangle>)) };
        screens.push(Rectangle {
            x: bounds.left as f32,
            y: bounds.top as f32,
            width: (bounds.right - bounds.left) as f32,
            height: (bounds.bottom - bounds.top) as f32,
        });
        true.into()
    }

    let mut screens: Vec<Rectangle> = Vec::new();
    // SAFETY: `add` is only called before this returns, with this list.
    unsafe {
        // Before the first window, Windows would count in pixels it made up.
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let list = LPARAM(&raw mut screens as isize);
        let _ = EnumDisplayMonitors(None, None, Some(add), list);
        if !before.is_invalid() {
            SetThreadDpiAwarenessContext(before);
        }
    }
    screens
}

/// Where each screen is, in what the system counts positions in. It is empty
/// where that is not known.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn all() -> Vec<Rectangle> {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt;

    // Only X11 tells where a window is, so only X11 is asked.
    let Ok((connection, screen)) = x11rb::connect(None) else {
        return Vec::new();
    };
    let root = connection.setup().roots[screen].root;
    let asked = connection.randr_get_monitors(root, true).ok();
    let Some(answer) = asked.and_then(|it| it.reply().ok()) else {
        return Vec::new();
    };
    let monitors = answer.monitors.into_iter().map(|it| Rectangle {
        x: f32::from(it.x),
        y: f32::from(it.y),
        width: f32::from(it.width),
        height: f32::from(it.height),
    });
    monitors.collect()
}
