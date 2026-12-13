//! What [`super::super::detect`] reads on macOS (the appearance, via
//! `dark-light`, and `AppleAccentColor`) changes together with these
//! distributed notifications, observed on a thread of our own that runs a
//! CFRunLoop for their delivery.

use std::ptr::NonNull;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFRunLoop};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

use super::{Change, Changed, WatchError};

const NOTIFICATIONS: [&str; 3] = [
    // Light/dark.
    "AppleInterfaceThemeChangedNotification",
    // Accent and highlight color.
    "AppleColorPreferencesChangedNotification",
    "AppleAquaColorVariantChanged",
];

/// CFRunLoopStop may be called from any thread.
struct RunLoop(CFRetained<CFRunLoop>);
unsafe impl Send for RunLoop {}

pub(super) struct Watcher {
    run_loop: RunLoop,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.run_loop.0.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn start(changed: Changed) -> Result<Watcher, WatchError> {
    let (run_loop_tx, run_loop_rx) = mpsc::channel();
    let changed = Arc::new(Mutex::new(changed));
    let thread = std::thread::Builder::new()
        .name("origiri-theme-watch".into())
        .spawn(move || {
            let center = NSDistributedNotificationCenter::defaultCenter();
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                let mut changed = changed.lock().unwrap_or_else(|e| e.into_inner());
                changed(Change::All);
            });
            // With no queue, distributed notifications are delivered through
            // the run loop of the thread that registered the observer.
            let observers: Vec<_> = NOTIFICATIONS
                .iter()
                .map(|name| unsafe {
                    center.addObserverForName_object_queue_usingBlock(
                        Some(&NSString::from_str(name)),
                        None,
                        None,
                        &block,
                    )
                })
                .collect();
            let Some(run_loop) = CFRunLoop::current() else {
                return;
            };
            if run_loop_tx.send(RunLoop(run_loop)).is_err() {
                return;
            }
            CFRunLoop::run();
            for observer in observers {
                let observer: &AnyObject = (*observer).as_ref();
                unsafe { center.removeObserver(observer) };
            }
        })
        .map_err(|err| WatchError(format!("spawning the watcher thread failed: {err}")))?;
    let run_loop = run_loop_rx
        .recv()
        .map_err(|_| WatchError("the watcher thread has no run loop".into()))?;
    Ok(Watcher {
        run_loop,
        thread: Some(thread),
    })
}
