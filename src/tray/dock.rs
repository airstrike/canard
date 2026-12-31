//! Clicks on the icon of Canard in the Dock while Canard runs. The windowing
//! library doesn't report them, so without this they do nothing when no window
//! is open.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_foundation::NSAppleEventManager;

/// The class and the id of the event that macOS sends to a running app when the
/// user opens it again, from the Dock, Finder or Spotlight. Apple calls them
/// `kCoreEventClass` and `kAEReopenApplication`.
const CLASS: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");

define_class!(
    // SAFETY: `NSObject` can be subclassed freely, and there is no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "CanardDock"]
    #[ivars = Box<dyn Fn()>]
    struct Target;

    impl Target {
        #[unsafe(method(reopen:withReply:))]
        fn reopen(&self, _event: Option<&AnyObject>, _reply: Option<&AnyObject>) {
            self.ivars()();
        }
    }
);

/// Call `on_click` for each click from now on. This replaces AppKit's own
/// handler for the event, which only restores a minimized window. It can't be
/// put back.
pub fn listen(on_click: impl Fn() + 'static) {
    let target = Target::alloc().set_ivars(Box::new(on_click));
    // SAFETY: `init` is the initializer of `NSObject`.
    let target: Retained<Target> = unsafe { msg_send![super(target), init] };
    let manager = NSAppleEventManager::sharedAppleEventManager();
    // SAFETY: the target has a method with this name, which takes two objects.
    // The manager doesn't keep the target alive, so it is never released.
    unsafe {
        let () = msg_send![
            &manager,
            setEventHandler: &*target,
            andSelector: sel!(reopen:withReply:),
            forEventClass: CLASS,
            andEventID: REOPEN,
        ];
    }
    std::mem::forget(target);
}
