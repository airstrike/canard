//! "Check for Updates…" in the menu that macOS shows under the name of the
//! app. The windowing library makes that menu, and leaves no way to add to it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use tokio::sync::mpsc;

const TITLE: &str = "Check for Updates\u{2026}";

/// What the item needs to know and to tell.
pub struct Wires {
    chosen: mpsc::UnboundedSender<()>,
    is_enabled: Arc<AtomicBool>,
}

define_class!(
    // SAFETY: `NSObject` can be subclassed freely, and there is no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "CanardUpdateItem"]
    #[ivars = Wires]
    struct Target;

    impl Target {
        #[unsafe(method(checkForUpdates:))]
        fn check(&self, _sender: Option<&AnyObject>) {
            // Nobody listens any longer when the app closes.
            let _ = self.ivars().chosen.send(());
        }

        /// macOS asks this each time before it shows the menu.
        #[unsafe(method(validateMenuItem:))]
        fn validate(&self, _item: &NSMenuItem) -> bool {
            self.ivars().is_enabled.load(Ordering::Relaxed)
        }
    }
);

impl Wires {
    pub fn new(chosen: mpsc::UnboundedSender<()>, is_enabled: Arc<AtomicBool>) -> Self {
        Self { chosen, is_enabled }
    }

    /// Put the item below the one about the app. The menu is there once the
    /// app has started.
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
        // SAFETY: this is how every `NSObject` starts.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let item = NSMenuItem::new(main);
        item.setTitle(&NSString::from_str(TITLE));
        // SAFETY: the target has a method with this name, which takes the
        // sender. An item does not keep its target alive, but it does so with
        // the object that it represents.
        unsafe {
            item.setAction(Some(sel!(checkForUpdates:)));
            item.setTarget(Some(&target));
            item.setRepresentedObject(Some(&target));
        }
        menu.insertItem_atIndex(&item, 1);
    }
}
