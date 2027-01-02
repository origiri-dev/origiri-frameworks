//! 2D camera (pan, zoom, LOD classification) for the node graph viewport.

use crate::spatial::Rect;

/// Level-of-detail tier determined by the current zoom factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LodLevel {
    /// Full detail: wgpu card + Slint interactive widgets (`zoom >= 0.65`).
    Detail,
    /// Mid-range: wgpu card + title/socket dots only, no Slint widgets (`0.25 <= zoom < 0.65`).
    Compact,
    /// Far overview: wgpu colored blocks + links only (`zoom < 0.25`).
    Overview,
}

/// Viewport camera mapping between world coordinates and screen (logical pixel) coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// World-space coordinate at the top-left of the viewport `(0, 0)`.
    pub pan: [f32; 2],
    /// Zoom scale factor (`1.0` = 100%).
    pub zoom: f32,
    pub min_zoom: f32,
    pub max_zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            zoom: 1.0,
            min_zoom: 0.08,
            max_zoom: 3.0,
        }
    }
}

impl Camera {
    pub fn lod_level(&self) -> LodLevel {
        if self.zoom >= 0.40 {
            LodLevel::Detail
        } else if self.zoom >= 0.20 {
            LodLevel::Compact
        } else {
            LodLevel::Overview
        }
    }

    pub fn world_to_screen(&self, world: [f32; 2]) -> [f32; 2] {
        [
            (world[0] - self.pan[0]) * self.zoom,
            (world[1] - self.pan[1]) * self.zoom,
        ]
    }

    pub fn screen_to_world(&self, screen: [f32; 2]) -> [f32; 2] {
        [
            screen[0] / self.zoom + self.pan[0],
            screen[1] / self.zoom + self.pan[1],
        ]
    }

    /// Returns the currently visible world-space rectangle for a viewport of `view_size`.
    pub fn visible_world_rect(&self, view_size: [f32; 2]) -> Rect {
        let w = (view_size[0].max(0.0)) / self.zoom;
        let h = (view_size[1].max(0.0)) / self.zoom;
        Rect::new(self.pan[0], self.pan[1], w, h)
    }

    /// Pans the camera by a delta in screen pixels.
    pub fn pan_by_screen(&mut self, delta_screen: [f32; 2]) {
        self.pan[0] -= delta_screen[0] / self.zoom;
        self.pan[1] -= delta_screen[1] / self.zoom;
    }

    /// Zooms around a fixed screen-space pivot point.
    pub fn zoom_at(&mut self, factor: f32, screen_pivot: [f32; 2]) -> bool {
        let new_zoom = (self.zoom * factor).clamp(self.min_zoom, self.max_zoom);
        if (new_zoom - self.zoom).abs() < 1e-6 {
            return false;
        }
        let world_before = self.screen_to_world(screen_pivot);
        self.zoom = new_zoom;
        self.pan[0] = world_before[0] - screen_pivot[0] / self.zoom;
        self.pan[1] = world_before[1] - screen_pivot[1] / self.zoom;
        true
    }

    /// Fits `bounds` into `view_size` with `padding` (in screen pixels).
    pub fn fit_bounds(&mut self, bounds: Rect, view_size: [f32; 2], padding: f32) {
        if bounds.w <= 0.0 || bounds.h <= 0.0 || view_size[0] <= 0.0 || view_size[1] <= 0.0 {
            return;
        }
        let avail_w = (view_size[0] - padding * 2.0).max(32.0);
        let avail_h = (view_size[1] - padding * 2.0).max(32.0);
        let zx = avail_w / bounds.w;
        let zy = avail_h / bounds.h;
        self.zoom = zx.min(zy).clamp(self.min_zoom, 1.2);
        let cx = bounds.x + bounds.w * 0.5;
        let cy = bounds.y + bounds.h * 0.5;
        self.pan[0] = cx - (view_size[0] * 0.5) / self.zoom;
        self.pan[1] = cy - (view_size[1] * 0.5) / self.zoom;
    }
}
