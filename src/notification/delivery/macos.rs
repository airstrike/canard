//! Notifications on macOS, through `UNUserNotificationCenter`. It only works
//! for an app that runs from its bundle. Without one, requesting the center
//! crashes the app.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{Event, Notice, Teller, Trouble};

pub struct System {
    teller: Teller,
    /// Receives the clicks. It is stored here because the center doesn't keep
    /// it alive. `None` if the app doesn't run from a bundle.
    delegate: Option<Retained<Delegate>>,
}

impl System {
    pub fn start(teller: Teller) -> Self {
        let is_packaged = NSBundle::mainBundle().bundleIdentifier().is_some();
        let delegate = is_packaged.then(|| {
            let delegate = Delegate::new(teller.clone());
            let center = UNUserNotificationCenter::currentNotificationCenter();
            center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            // Notifications from before the restart are removed, because the
            // app no longer knows whether their messages were read.
            center.removeAllDeliveredNotifications();
            delegate
        });
        Self { teller, delegate }
    }

    pub fn trouble(&self) -> Option<Trouble> {
        self.delegate.is_none().then_some(Trouble::Unpackaged)
    }

    pub fn ask(&mut self) {
        self.once_allowed(|| {});
    }

    pub fn show(&mut self, notice: Notice) {
        let teller = self.teller.clone();
        self.once_allowed(move || {
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(&notice.title));
            if let Some(subtitle) = &notice.subtitle {
                content.setSubtitle(&NSString::from_str(subtitle));
            }
            content.setBody(&NSString::from_str(&notice.body));
            content.setThreadIdentifier(&NSString::from_str(&notice.group));
            if notice.has_sound {
                content.setSound(Some(&UNNotificationSound::defaultSound()));
            }
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &NSString::from_str(&notice.key),
                &content,
                None,
            );
            let teller = teller.clone();
            let added = RcBlock::new(move |error: *mut NSError| {
                if !error.is_null() {
                    tracing::warn!("macOS did not take a notification");
                    teller.tell(Event::Checked(Err(Trouble::Broken)));
                }
            });
            let center = UNUserNotificationCenter::currentNotificationCenter();
            center.addNotificationRequest_withCompletionHandler(&request, Some(&added));
        });
    }

    pub fn withdraw(&mut self, keys: &[String]) {
        if self.delegate.is_none() {
            return;
        }
        let keys: Vec<_> = keys.iter().map(|key| NSString::from_str(key)).collect();
        let keys = NSArray::from_retained_slice(&keys);
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removePendingNotificationRequestsWithIdentifiers(&keys);
        center.removeDeliveredNotificationsWithIdentifiers(&keys);
    }

    /// The Dock shows a count for any app, even without a bundle.
    pub fn count(&mut self, count: usize) {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
        let tile = NSApplication::sharedApplication(main).dockTile();
        tile.setBadgeLabel(label.as_deref());
    }

    /// Run `then` if the user allows notifications. macOS asks them the first
    /// time, and returns the saved answer after that.
    fn once_allowed(&self, then: impl Fn() + 'static) {
        if self.delegate.is_none() {
            return;
        }
        let teller = self.teller.clone();
        let answered = RcBlock::new(move |is_allowed: Bool, _error: *mut NSError| {
            if is_allowed.as_bool() {
                teller.tell(Event::Checked(Ok(())));
                then();
            } else {
                teller.tell(Event::Checked(Err(Trouble::Refused)));
            }
        });
        let options = UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Sound
            | UNAuthorizationOptions::Badge;
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(options, &answered);
    }
}

define_class!(
    // SAFETY: `NSObject` can be subclassed freely, and there is no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "CanardNotificationDelegate"]
    #[ivars = Teller]
    struct Delegate;

    // SAFETY: the protocol has no further requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the methods have the signatures that the protocol requires.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Without this, macOS shows no notifications while the app is in
        /// front. Messages in the conversation that the user is looking at
        /// never get this far.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            answer: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            answer.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            let key = response.notification().request().identifier();
            self.ivars().tell(Event::Opened(key.to_string()));
            done.call(());
        }
    }
);

impl Delegate {
    fn new(teller: Teller) -> Retained<Self> {
        let this = Self::alloc().set_ivars(teller);
        // SAFETY: `init` is the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}
