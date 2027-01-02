//! Reports when macOS minimizes the window. The windowing library doesn't.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2_app_kit::{NSWindowDidMiniaturizeNotification, NSWindowWillMiniaturizeNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use tokio::sync::mpsc;
use ui::runtime::Task;

/// Sends `true` when the window starts to move into the Dock, and `false` once
/// it is there. The task runs as long as the app.
pub fn changes() -> Task<bool> {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    // SAFETY: AppKit defines both names, and they never change.
    let names = unsafe {
        [
            (NSWindowWillMiniaturizeNotification, true),
            (NSWindowDidMiniaturizeNotification, false),
        ]
    };
    for (name, is_minimizing) in names {
        let sender = sender.clone();
        let handler = RcBlock::new(move |_: NonNull<NSNotification>| {
            // Sending fails when the app is quitting. That doesn't matter.
            let _ = sender.send(is_minimizing);
        });
        // SAFETY: the handler only uses the sender, which works on every
        // thread. The center keeps the handler, because nothing removes it.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                None,
                &handler,
            );
        }
    }
    Task::stream(sipper::sipper(async move |mut output| {
        while let Some(is_minimizing) = receiver.recv().await {
            output.send(is_minimizing).await;
        }
    }))
}
