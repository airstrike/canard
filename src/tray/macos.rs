//! The icon in the menu bar of macOS. A click opens or closes the window, and a
//! right click shows a menu.

mod dock;

use std::error::Error;
use std::sync::{Arc, Once};

use image::ImageFormat;
use tokio::sync::mpsc::UnboundedSender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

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
    /// Add the icon to the menu bar. A click on it sends `toggle`. "Open" in its
    /// menu and a click on the icon in the Dock send `open`, and "Quit" in its
    /// menu sends `quit`. This only works on the main thread, after the app has
    /// started.
    pub fn show<Message: Clone + Send + Sync + 'static>(
        clicks: &UnboundedSender<Message>,
        toggle: Message,
        open: Message,
        quit: Message,
    ) -> Result<Self, Box<dyn Error>> {
        static LISTENING: Once = Once::new();

        let menu = Menu::with_items(&[
            &MenuItem::with_id(OPEN, format!("Open {}", edition::NAME), true, None),
            &MenuItem::with_id(QUIT, format!("Quit {}", edition::NAME), true, None),
        ])?;
        let image = image::load_from_memory_with_format(IMAGE, ImageFormat::Png)?.into_rgba8();
        let (width, height) = image.dimensions();
        let image = tray_icon::Icon::from_rgba_with_scale(image.into_raw(), width, height, SCALE)?;
        let icon = TrayIconBuilder::new()
            .with_icon_templated(image)
            .with_tooltip(edition::NAME)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        // The clicks of all icons go to the same place, so this is needed once.
        LISTENING.call_once(|| {
            // Sending fails when the app is quitting. That doesn't matter.
            let sending = |message: Message| {
                let clicks = clicks.clone();
                move || drop(clicks.send(message.clone()))
            };
            dock::listen(sending(open.clone()));
            let on_click = sending(toggle);
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    on_click();
                }
            }));
            let (on_open, on_quit) = (sending(open), sending(quit));
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                match event.id.as_ref() {
                    OPEN => on_open(),
                    QUIT => on_quit(),
                    _ => {}
                }
            })));
        });
        Ok(Self { _icon: icon })
    }
}
