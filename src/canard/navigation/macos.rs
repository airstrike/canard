//! Some mice send a discrete AppKit swipe instead of a mouse button.
//! The windowing library doesn't report this event.

use std::ptr::{self, NonNull};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask};
use tokio::sync::mpsc;
use ui::runtime::Task;

use super::Message;

/// Owned and removed on the main thread, along with the window's history.
pub(super) struct Monitor(Retained<AnyObject>);

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: This is the token returned when we installed the monitor.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

pub(super) fn swipes() -> Option<(Monitor, Task<Message>)> {
    let main = MainThreadMarker::new()?;
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let handler = RcBlock::new(move |raw: NonNull<NSEvent>| {
        // SAFETY: AppKit passes a live event for the duration of this callback.
        let event = unsafe { raw.as_ref() };
        if let Some(message) = navigation(event, main)
            && sender.send(message).is_ok()
        {
            // Do not also dispatch the swipe to the responder chain.
            ptr::null_mut()
        } else {
            raw.as_ptr()
        }
    });
    // SAFETY: The local monitor runs on the main thread and returns either
    // the event it was given or null. It never receives scroll wheel events.
    let token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::Swipe, &handler)?
    };
    let task = Task::stream(sipper::sipper(async move |mut output| {
        while let Some(message) = receiver.recv().await {
            output.send(message).await;
        }
    }));
    Some((Monitor(token), task))
}

fn navigation(event: &NSEvent, main: MainThreadMarker) -> Option<Message> {
    let window = event.window(main)?;
    if !NSApplication::sharedApplication(main).isActive()
        || !window.isKeyWindow()
        || !window.isMainWindow()
        || window.attachedSheet().is_some()
    {
        return None;
    }
    super::swipe(event.deltaX(), event.deltaY())
}
