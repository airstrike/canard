//! The icon in the menu bar of macOS. A click opens the window, and a right
//! click shows a menu.

mod dock;

use std::error::Error;
use std::sync::{Arc, Once};

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Message, Sender};
use crate::edition;

/// The logo in black. macOS draws it in the color of the menu bar.
const IMAGE: &[u8] = include_bytes!("../../assets/macos/tray.png");
/// The number of pixels per point in the image, so that it is sharp on Retina
/// displays.
const SCALE: f64 = 2.0;

/// The ids of the items in the menu.
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// The icon. It disappears when this is dropped.
pub struct Icon {
    _icon: TrayIcon,
}

impl Icon {
    /// Add the icon to the menu bar. This only works on the main thread, after
    /// the app has started.
    pub fn show(sender: Sender) -> Option<Self> {
        static LISTENING: Once = Once::new();

        let icon = build()
            .inspect_err(|error| tracing::error!("The menu bar icon was not added: {error}"))
            .ok()?;
        // The clicks of all icons go to the same place, so this is needed once.
        LISTENING.call_once(|| listen(sender));
        Some(Self { _icon: icon })
    }
}

fn build() -> Result<TrayIcon, Box<dyn Error>> {
    let menu = Menu::with_items(&[
        &MenuItem::with_id(OPEN, format!("Open {}", edition::NAME), true, None),
        &MenuItem::with_id(QUIT, format!("Quit {}", edition::NAME), true, None),
    ])?;
    let image = image::load_from_memory_with_format(IMAGE, image::ImageFormat::Png)?.into_rgba8();
    let (width, height) = image.dimensions();
    let image = tray_icon::Icon::from_rgba_with_scale(image.into_raw(), width, height, SCALE)?;
    let icon = TrayIconBuilder::new()
        .with_icon_templated(image)
        .with_tooltip(edition::NAME)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;
    Ok(icon)
}

/// Send the clicks on the icon, on its menu and on the icon in the Dock to the
/// app.
fn listen(sender: Sender) {
    dock::listen(sender.clone());
    let clicks = sender.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            clicks.send(Message::Open);
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if event.id == OPEN {
            sender.send(Message::Open);
        } else if event.id == QUIT {
            sender.send(Message::Quit);
        }
    })));
}
