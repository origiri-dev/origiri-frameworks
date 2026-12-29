//! General-purpose wgpu + Slint hybrid node graph engine and renderer.

pub mod engine;
pub mod gpu;
pub mod host;
pub mod slint_bridge;
pub mod types;

pub use engine::{CursorKind, HoverTarget, NodeGraphEngine, PendingLink, PressOutcome};
pub use gpu::{GpuNodeGraph, GraphTheme};
pub use host::GraphFrameHost;
pub use origiri_canvas::{Camera, LodLevel, Rect, SpatialGrid};
pub use slint_bridge::{
    GraphViewportRenderer, slint_color_to_rgba, slint_color_with_alpha, virtualized_node_ids,
};
pub use types::{
    Link, LinkId, Node, NodeCategoryStyle, NodeId, Revisions, SocketDef, SocketDir, SocketId,
};
