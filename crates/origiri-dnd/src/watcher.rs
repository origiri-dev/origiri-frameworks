//! Slint/winit window watcher and Linux/Wayland `smithay-clipboard` dispatcher.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};

use crate::{DragData, DragEvent};

/// Watches a Slint window for external drags and calls `on_event` on the Slint event loop.
///
/// This sets [`on_winit_window_event`](WinitWindowAccessor::on_winit_window_event) on `window`.
/// If the window already has its own `on_winit_window_event` callback (such as
/// `origiri-workspace`), use [`WindowDropWatcher`] instead and forward events to
/// [`WindowDropWatcher::handle_winit_event`].
pub fn watch(window: &slint::Window, on_event: impl Fn(DragEvent) + 'static) {
    let mut watcher = WindowDropWatcher::new(on_event);
    window.on_winit_window_event(move |winit_window, event| {
        watcher.handle_winit_event(winit_window, event);
        EventResult::Propagate
    });
}

/// Convenience wrapper around [`watch`] for apps that only handle dropped local files.
pub fn watch_files(
    window: &slint::Window,
    on_drop: impl Fn(Vec<PathBuf>, Option<(f32, f32)>) + 'static,
) {
    watch(window, move |event| {
        if let DragEvent::Drop { data, at } = event
            && !data.files.is_empty()
        {
            on_drop(data.files, at);
        }
    });
}

/// Per-window drop watcher for callers that already own `on_winit_window_event`.
///
/// Unregisters the underlying Wayland surface automatically when dropped.
pub struct WindowDropWatcher {
    deliver: Rc<dyn Fn(DragEvent)>,
    #[cfg(target_os = "linux")]
    accepts: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    #[cfg(target_os = "linux")]
    surface: Option<usize>,
}

impl WindowDropWatcher {
    /// Creates a watcher that delivers [`DragEvent`]s to `on_event` on the Slint event loop.
    pub fn new(on_event: impl Fn(DragEvent) + 'static) -> Self {
        Self {
            deliver: Rc::new(on_event),
            #[cfg(target_os = "linux")]
            accepts: None,
            #[cfg(target_os = "linux")]
            surface: None,
        }
    }

    /// Creates a watcher that only reports dropped local files to `on_drop`.
    pub fn on_files_dropped(
        on_drop: impl Fn(Vec<PathBuf>, Option<(f32, f32)>) + 'static,
    ) -> Self {
        Self::new(move |event| {
            if let DragEvent::Drop { data, at } = event
                && !data.files.is_empty()
            {
                on_drop(data.files, at);
            }
        })
    }

    /// Sets a predicate checked on Wayland when a drag enters the window.
    pub fn with_accepts(mut self, accepts: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        #[cfg(target_os = "linux")]
        {
            self.accepts = Some(Arc::new(accepts));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = accepts;
        self
    }

    /// Feeds a winit `WindowEvent` from `on_winit_window_event` into the watcher.
    pub fn handle_winit_event(&mut self, window: &slint::Window, event: &WindowEvent) {
        #[cfg(target_os = "linux")]
        if self.surface.is_none() || matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_))
        {
            wayland::watch(window, &mut self.surface, &self.deliver, &self.accepts);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = window;

        if let WindowEvent::DroppedFile(path) = event {
            (self.deliver)(DragEvent::Drop {
                data: DragData {
                    files: vec![path.clone()],
                    urls: Vec::new(),
                },
                at: None,
            });
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for WindowDropWatcher {
    fn drop(&mut self) {
        wayland::forget(&mut self.surface);
    }
}

#[cfg(target_os = "linux")]
mod wayland {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex, Once};

    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use smithay_clipboard::{DragEvent as ClipboardDragEvent, DragHandler};

    use crate::{DragData, DragEvent};

    type Deliver = Rc<dyn Fn(DragEvent)>;
    type Accepts = Option<Arc<dyn Fn() -> bool + Send + Sync>>;

    thread_local! {
        /// Watched surfaces on the UI thread, keyed by `wl_surface` proxy address.
        static WATCHED: RefCell<HashMap<usize, Deliver>> = RefCell::default();
    }

    /// Watched surfaces and their optional `accepts` predicate, for the clipboard thread.
    static SURFACES: Mutex<Option<HashMap<usize, Accepts>>> = Mutex::new(None);

    pub fn watch(
        window: &slint::Window,
        known: &mut Option<usize>,
        deliver: &Deliver,
        accepts: &Accepts,
    ) {
        let handle = window.window_handle();
        let Ok(handle) = handle.window_handle() else {
            return;
        };
        let RawWindowHandle::Wayland(handle) = handle.as_raw() else {
            return;
        };
        let surface = handle.surface.as_ptr() as usize;
        if *known != Some(surface) {
            forget(known);
            *known = Some(surface);
            WATCHED.with_borrow_mut(|watched| watched.insert(surface, deliver.clone()));
            if let Ok(mut surfaces) = SURFACES.lock() {
                surfaces
                    .get_or_insert_with(HashMap::new)
                    .insert(surface, accepts.clone());
            }
        }
        static HANDLER: Once = Once::new();
        HANDLER.call_once(|| smithay_clipboard::set_drag_handler(Dispatcher::default()));
    }

    pub fn forget(known: &mut Option<usize>) {
        if let Some(surface) = known.take() {
            let _ = WATCHED.try_with(|watched| watched.borrow_mut().remove(&surface));
            if let Ok(mut surfaces) = SURFACES.lock()
                && let Some(map) = surfaces.as_mut()
            {
                map.remove(&surface);
            }
        }
    }

    #[derive(Default)]
    struct Dispatcher {
        active: Mutex<DragData>,
    }

    impl DragHandler for Dispatcher {
        fn accepts(&self, surface: usize) -> bool {
            let Ok(surfaces) = SURFACES.lock() else {
                return false;
            };
            let Some(Some(accepts)) = surfaces.as_ref().map(|map| map.get(&surface)) else {
                return false;
            };
            accepts.as_ref().is_none_or(|f| f())
        }

        fn drag(&self, surface: usize, event: ClipboardDragEvent) {
            let Ok(mut active) = self.active.lock() else {
                return;
            };
            let event = match event {
                ClipboardDragEvent::Enter { uri_list, x, y } => {
                    let data = DragData::from_uri_list(&uri_list);
                    *active = data.clone();
                    DragEvent::Enter {
                        data,
                        at: Some((x as f32, y as f32)),
                    }
                }
                ClipboardDragEvent::Motion { x, y } => DragEvent::Motion {
                    at: Some((x as f32, y as f32)),
                },
                ClipboardDragEvent::Leave => {
                    *active = DragData::default();
                    DragEvent::Leave
                }
                ClipboardDragEvent::Drop { x, y } => {
                    let data = std::mem::take(&mut *active);
                    DragEvent::Drop {
                        data,
                        at: Some((x as f32, y as f32)),
                    }
                }
            };
            let _ = slint::invoke_from_event_loop(move || {
                let deliver = WATCHED.with_borrow(|watched| watched.get(&surface).cloned());
                if let Some(deliver) = deliver {
                    deliver(event);
                }
            });
        }
    }
}
