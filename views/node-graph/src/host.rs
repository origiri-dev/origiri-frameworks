//! Shared vsync-synced frame host for wgpu + Slint hybrid node graph views.
//!
//! Keeps Slint model/property mutations strictly on the event loop (outside
//! `BeforeRendering`) and renders the wgpu backdrop texture strictly inside
//! `BeforeRendering`, advancing momentum after each presented frame via
//! `AfterRendering`. This avoids `Timer` drift and mid-frame model mutation
//! flicker.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use slint::{GraphicsAPI, Image, RenderingState};

use crate::engine::NodeGraphEngine;
use crate::gpu::GraphTheme;
use crate::slint_bridge::GraphViewportRenderer;

/// Owns the dirty flags, cached GPU inputs, offscreen renderer, and pending
/// backdrop image for a single hybrid node graph pane.
pub struct GraphFrameHost {
    momentum_active: Cell<bool>,
    dirty: Cell<bool>,
    ui_queued: Cell<bool>,
    gpu_dirty: Cell<bool>,
    cached_theme: RefCell<Option<GraphTheme>>,
    cached_viewport: Cell<(f32, f32, f32)>,
    pending_backdrop: RefCell<Option<Image>>,
    gpu_renderer: RefCell<Option<GraphViewportRenderer>>,
    started_at: Instant,
}

impl Default for GraphFrameHost {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphFrameHost {
    pub fn new() -> Self {
        Self {
            momentum_active: Cell::new(false),
            dirty: Cell::new(true),
            ui_queued: Cell::new(false),
            gpu_dirty: Cell::new(true),
            cached_theme: RefCell::new(None),
            cached_viewport: Cell::new((1.0, 1.0, 1.0)),
            pending_backdrop: RefCell::new(None),
            gpu_renderer: RefCell::new(None),
            started_at: Instant::now(),
        }
    }

    /// Marks the view dirty and queues one event-loop UI sync via `schedule`.
    pub fn mark_dirty(&self, schedule: impl FnOnce()) {
        self.dirty.set(true);
        self.schedule_ui_sync(schedule);
    }

    /// Coalesces rapid calls into a single queued event-loop pass.
    pub fn schedule_ui_sync(&self, schedule: impl FnOnce()) {
        if self.ui_queued.replace(true) {
            return;
        }
        schedule();
    }

    /// Call at the start of the queued event-loop callback.
    pub fn begin_ui_sync(&self) {
        self.ui_queued.set(false);
    }

    /// Consumes the dirty flag.
    pub fn take_dirty(&self) -> bool {
        self.dirty.replace(false)
    }

    /// Sets the dirty flag (for example after ticking momentum).
    pub fn set_dirty(&self, dirty: bool) {
        self.dirty.set(dirty);
    }

    /// Starts momentum if not already running and queues a UI sync.
    pub fn start_momentum(&self, schedule: impl FnOnce()) {
        if self.momentum_active.replace(true) {
            return;
        }
        self.mark_dirty(schedule);
    }

    /// Whether momentum is currently animating.
    pub fn momentum_active(&self) -> bool {
        self.momentum_active.get()
    }

    /// Updates whether momentum is still active.
    pub fn set_momentum_active(&self, active: bool) {
        self.momentum_active.set(active);
    }

    /// Records the theme and viewport on the event loop so `BeforeRendering`
    /// never reads Slint globals, and marks the wgpu backdrop dirty.
    pub fn commit_frame(&self, view_w: f32, view_h: f32, scale: f32, theme: GraphTheme) {
        *self.cached_theme.borrow_mut() = Some(theme);
        self.cached_viewport.set((view_w, view_h, scale));
        self.gpu_dirty.set(true);
    }

    /// Takes a newly (re)created backdrop image to assign on the event loop.
    pub fn take_pending_backdrop(&self) -> Option<Image> {
        self.pending_backdrop.borrow_mut().take()
    }

    /// Handles Slint rendering notifications:
    /// - `RenderingSetup`: calls `on_setup` (typically `mark_dirty`).
    /// - `BeforeRendering`: renders wgpu only; never touches Slint models.
    ///   If the texture was (re)created, stores it and invokes `on_new_backdrop`.
    /// - `AfterRendering`: if momentum is active, invokes `on_next_frame`.
    /// - `RenderingTeardown`: drops GPU resources.
    pub fn on_rendering_notifier(
        &self,
        rendering: &RenderingState,
        api: &GraphicsAPI,
        engine: &NodeGraphEngine,
        on_setup: impl FnOnce(),
        on_new_backdrop: impl FnOnce(),
        on_next_frame: impl FnOnce(),
    ) {
        match (rendering, api) {
            (RenderingState::RenderingSetup, GraphicsAPI::WGPU30 { .. }) => {
                on_setup();
            }
            (RenderingState::BeforeRendering, GraphicsAPI::WGPU30 { device, queue, .. }) => {
                if self.gpu_dirty.replace(false) {
                    let (view_w, view_h, scale) = self.cached_viewport.get();
                    let phys_w = ((view_w * scale).round() as u32).max(1);
                    let phys_h = ((view_h * scale).round() as u32).max(1);
                    if let Some(theme) = self.cached_theme.borrow().as_ref() {
                        let mut renderer_slot = self.gpu_renderer.borrow_mut();
                        let renderer = renderer_slot
                            .get_or_insert_with(|| GraphViewportRenderer::new(device, phys_w, phys_h));
                        let elapsed = self.started_at.elapsed().as_secs_f32();
                        if let Ok(Some(img)) = renderer.render(
                            device,
                            queue,
                            (phys_w, phys_h),
                            scale,
                            elapsed,
                            theme,
                            engine,
                        ) {
                            *self.pending_backdrop.borrow_mut() = Some(img);
                            on_new_backdrop();
                        }
                    }
                }
            }
            (RenderingState::AfterRendering, _) => {
                if self.momentum_active.get() {
                    on_next_frame();
                }
            }
            (RenderingState::RenderingTeardown, _) => {
                *self.gpu_renderer.borrow_mut() = None;
                *self.pending_backdrop.borrow_mut() = None;
            }
            _ => {}
        }
    }
}
