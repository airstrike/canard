//! Adds "Check for Updates…" to the app menu of macOS. The windowing library
//! creates that menu, and has no way to add items to it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use tokio::sync::mpsc;

const TITLE: &str = "Check for Updates\u{2026}";

/// What the item is connected to: `chosen` receives the clicks, and
/// `is_enabled` says whether it can be clicked.
pub struct Connections {
    chosen: mpsc::UnboundedSender<()>,
    is_enabled: Arc<AtomicBool>,
}

define_class!(
    // SAFETY: `NSObject` can be subclassed freely, and there is no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "CanardUpdateItem"]
    #[ivars = Connections]
    struct Target;

    impl Target {
        #[unsafe(method(checkForUpdates:))]
        fn check(&self, _sender: Option<&AnyObject>) {
            // Sending fails when the app is quitting. That doesn't matter.
            let _ = self.ivars().chosen.send(());
        }

        /// macOS calls this every time before it shows the menu.
        #[unsafe(method(validateMenuItem:))]
        fn validate(&self, _item: &NSMenuItem) -> bool {
            self.ivars().is_enabled.load(Ordering::Relaxed)
        }
    }
);

impl Connections {
    pub fn new(chosen: mpsc::UnboundedSender<()>, is_enabled: Arc<AtomicBool>) -> Self {
        Self { chosen, is_enabled }
    }

    /// Add the item below "About". The menu only exists after the app has
    /// started.
    pub fn install(self) {
        let menu = MainThreadMarker::new().and_then(|main| {
            let bar = NSApplication::sharedApplication(main).mainMenu()?;
            Some((main, bar.itemAtIndex(0)?.submenu()?))
        });
        match menu {
            Some((main, menu)) => self.add_to(&menu, main),
            None => tracing::warn!("The menu of the app was not found"),
        }
    }

    fn add_to(self, menu: &NSMenu, main: MainThreadMarker) {
        let target = Target::alloc().set_ivars(self);
        // SAFETY: `init` is the initializer of `NSObject`.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let item = NSMenuItem::new(main);
        item.setTitle(&NSString::from_str(TITLE));
        // SAFETY: the target has a method with this name, which takes the
        // sender. A menu item doesn't keep its target alive, but it does keep
        // its represented object alive, so the target is set as that too.
        unsafe {
            item.setAction(Some(sel!(checkForUpdates:)));
            item.setTarget(Some(&target));
            item.setRepresentedObject(Some(&target));
        }
        menu.insertItem_atIndex(&item, 1);
    }
}
