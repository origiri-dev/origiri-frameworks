//! Slint + `ViewportBridge` integration helpers for `NodeGraphEngine` and `GpuNodeGraph`.

use origiri_viewport::ViewportBridge;
use slint::wgpu_30::wgpu;
use slint::{Color, Image};

use origiri_canvas::LodLevel;
use crate::engine::NodeGraphEngine;
use crate::gpu::{GpuNodeGraph, GraphTheme};
use crate::types::NodeId;

/// Converts a Slint `Color` into straight normalized RGBA `[r, g, b, a]`.
pub fn slint_color_to_rgba(c: Color) -> [f32; 4] {
    [
        c.red() as f32 / 255.0,
        c.green() as f32 / 255.0,
        c.blue() as f32 / 255.0,
        c.alpha() as f32 / 255.0,
    ]
}

/// Converts a Slint `Color` with an explicit alpha override.
pub fn slint_color_with_alpha(c: Color, alpha: f32) -> [f32; 4] {
    [
        c.red() as f32 / 255.0,
        c.green() as f32 / 255.0,
        c.blue() as f32 / 255.0,
        alpha,
    ]
}

/// Manages the `GpuNodeGraph` and `ViewportBridge` lifecycle for a single pane.
pub struct GraphViewportRenderer {
    gpu: GpuNodeGraph,
    bridge: ViewportBridge,
}

impl GraphViewportRenderer {
    pub fn new(device: &wgpu::Device, physical_width: u32, physical_height: u32) -> Self {
        Self {
            gpu: GpuNodeGraph::new(device),
            bridge: ViewportBridge::new(physical_width.max(1), physical_height.max(1)),
        }
    }

    /// Renders one frame of `engine` into a Slint `Image`.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        physical_size: (u32, u32),
        pixel_scale: f32,
        time_sec: f32,
        theme: &GraphTheme,
        engine: &NodeGraphEngine,
    ) -> Result<Option<Image>, String> {
        let w = physical_size.0.max(1);
        let h = physical_size.1.max(1);
        self.bridge.resize(w, h);
        let vp_frame = self.bridge.begin_frame(device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("node-graph-frame"),
        });
        self.gpu.render(
            device,
            queue,
            &mut encoder,
            &vp_frame.view(),
            (w, h),
            pixel_scale,
            time_sec,
            theme,
            engine,
        );
        vp_frame
            .submit(encoder, queue)
            .map_err(|e| format!("{e:?}"))
    }
}

/// Returns the `NodeId`s that should be mounted as Slint virtualized overlays for the current
/// viewport and LOD level (empty only when zoomed out to `LodLevel::Overview`).
pub fn virtualized_node_ids(engine: &mut NodeGraphEngine, view_size: [f32; 2]) -> Vec<NodeId> {
    if engine.camera.lod_level() == LodLevel::Overview {
        return Vec::new();
    }
    let indices = engine.visible_node_indices(view_size);
    let nodes = engine.nodes();
    indices.into_iter().map(|i| nodes[i].id).collect()
}
