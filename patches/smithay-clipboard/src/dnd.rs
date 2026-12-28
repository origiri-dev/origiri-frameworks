//! Drags from other applications, received on the clipboard's data device.
//!
//! Not part of upstream smithay-clipboard. Some compositors (Hyprland) send drags only to the
//! first `wl_data_device` a client creates, so a second one made just for drops gets nothing.

use std::io::{ErrorKind, Read};
use std::os::unix::io::AsRawFd;
use std::sync::OnceLock;

use sctk::data_device_manager::data_offer::DragOffer;
use sctk::reexports::calloop::{PostAction, RegistrationToken};
use sctk::reexports::client::Proxy;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_surface::WlSurface;

use crate::state::{State, set_non_blocking};

const URI_LIST: &str = "text/uri-list";

/// One step of a drag over a surface, in surface coordinates (logical pixels).
#[derive(Clone, Debug)]
pub enum DragEvent {
    /// The drag is over the surface, carrying this `text/uri-list`. Sent once the list has
    /// been read, always before any other event of the drag.
    Enter { uri_list: String, x: f64, y: f64 },
    Motion { x: f64, y: f64 },
    Leave,
    Drop { x: f64, y: f64 },
}

/// Receives drags that carry a `text/uri-list`. Called on the clipboard thread. Surfaces are
/// identified by the address of their `wl_surface` proxy, as in `raw-window-handle`.
pub trait DragHandler: Send + Sync + 'static {
    /// Whether drops on this surface are wanted.
    fn accepts(&self, surface: usize) -> bool;
    fn drag(&self, surface: usize, event: DragEvent);
}

static HANDLER: OnceLock<Box<dyn DragHandler>> = OnceLock::new();

/// Sets the process-wide drag handler. Only the first call has an effect.
pub fn set_drag_handler(handler: impl DragHandler) {
    let _ = HANDLER.set(Box::new(handler));
}

fn send(surface: usize, event: DragEvent) {
    if let Some(handler) = HANDLER.get() {
        handler.drag(surface, event);
    }
}

pub(crate) struct ActiveDrag {
    surface: usize,
    offer: DragOffer,
    x: f64,
    y: f64,
    /// The pending read of the uri list; `None` once the handler was sent `Enter`.
    reading: Option<RegistrationToken>,
    /// Dropped while the uri list was still being read.
    dropped: bool,
}

impl State {
    pub(crate) fn drag_entered(
        &mut self,
        offer: Option<DragOffer>,
        surface: &WlSurface,
        x: f64,
        y: f64,
    ) {
        self.drag_cancelled();
        let Some(offer) = offer else {
            return;
        };
        let surface = surface.id().as_ptr() as usize;
        let wanted = HANDLER.get().is_some_and(|handler| handler.accepts(surface))
            && offer.with_mime_types(|types| types.iter().any(|mime| mime == URI_LIST));
        if !wanted {
            offer.accept_mime_type(offer.serial, None);
            return;
        };

        offer.accept_mime_type(offer.serial, Some(URI_LIST.to_string()));
        offer.set_actions(DndAction::Copy, DndAction::Copy);
        let Some(reading) = self.read_uri_list(&offer) else {
            offer.accept_mime_type(offer.serial, None);
            return;
        };
        self.drag =
            Some(ActiveDrag { surface, offer, x, y, reading: Some(reading), dropped: false });
    }

    pub(crate) fn drag_moved(&mut self, x: f64, y: f64) {
        if let Some(drag) = self.drag.as_mut() {
            (drag.x, drag.y) = (x, y);
            if drag.reading.is_none() {
                send(drag.surface, DragEvent::Motion { x, y });
            }
        }
    }

    pub(crate) fn drag_left(&mut self) {
        // A dropped offer stays valid after the drag leaves.
        if self.drag.as_ref().is_some_and(|drag| !drag.dropped) {
            self.drag_cancelled();
        }
    }

    /// `offer` is the current state of the drag's offer, with the action the compositor chose.
    pub(crate) fn drag_dropped(&mut self, offer: Option<DragOffer>) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        if let Some(offer) = offer {
            drag.offer = offer;
        }
        if drag.reading.is_some() {
            drag.dropped = true;
            self.drag = Some(drag);
        } else {
            drag.finish();
        }
    }

    fn drag_cancelled(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag.reading {
            Some(reading) => self.loop_handle.remove(reading),
            None => send(drag.surface, DragEvent::Leave),
        }
        if drag.dropped {
            drag.offer.destroy();
        }
    }

    /// Reads the offer's uri list without blocking the clipboard thread.
    fn read_uri_list(&self, offer: &DragOffer) -> Option<RegistrationToken> {
        let pipe = offer.receive(URI_LIST.to_string()).ok()?;
        set_non_blocking(pipe.as_raw_fd()).ok()?;
        let mut buffer = [0; 4096];
        let mut content = Vec::new();
        self.loop_handle
            .insert_source(pipe, move |_, file, state: &mut State| {
                // Safety: the file is only read from, never closed or replaced.
                let file = unsafe { file.get_mut() };
                loop {
                    match file.read(&mut buffer) {
                        Ok(0) => {
                            state.uri_list_read(Some(String::from_utf8_lossy(&content).into()));
                            break PostAction::Remove;
                        },
                        Ok(n) => content.extend_from_slice(&buffer[..n]),
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            break PostAction::Continue;
                        },
                        Err(err) if err.kind() == ErrorKind::Interrupted => {},
                        Err(_) => {
                            state.uri_list_read(None);
                            break PostAction::Remove;
                        },
                    }
                }
            })
            .ok()
    }

    fn uri_list_read(&mut self, uri_list: Option<String>) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        drag.reading = None;
        let Some(uri_list) = uri_list else {
            if drag.dropped {
                drag.offer.destroy();
            } else {
                drag.offer.accept_mime_type(drag.offer.serial, None);
            }
            return;
        };
        send(drag.surface, DragEvent::Enter { uri_list, x: drag.x, y: drag.y });
        if drag.dropped {
            drag.finish();
        } else {
            self.drag = Some(drag);
        }
    }
}

impl ActiveDrag {
    /// Hands the drop to the handler and completes the drag with the source.
    fn finish(self) {
        send(self.surface, DragEvent::Drop { x: self.x, y: self.y });
        // Finishing without a chosen action is a protocol error, which would end the connection.
        if !self.offer.selected_action.is_empty() {
            self.offer.finish();
        }
        self.offer.destroy();
    }
}
