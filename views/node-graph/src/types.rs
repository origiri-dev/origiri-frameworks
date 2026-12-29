//! Core data types for the general-purpose node graph engine.

/// Stable identifier for a node in the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

/// Stable identifier for a socket on a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SocketId(pub u32);

/// Stable identifier for a directed link between two sockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId(pub u32);

/// Direction of a socket on a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SocketDir {
    Input,
    Output,
}

/// Definition of a typed input or output socket.
#[derive(Debug, Clone, PartialEq)]
pub struct SocketDef {
    pub id: SocketId,
    pub dir: SocketDir,
    pub label: String,
    /// Optional type name for connection compatibility checks (empty = wildcard).
    pub type_name: String,
    /// Normalized RGBA color `[r, g, b, a]` in `0.0..=1.0`.
    pub color: [f32; 4],
    /// Y offset in node-local content coordinates (relative to node top).
    pub local_y: f32,
}

/// Visual accent colors for a node card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeCategoryStyle {
    /// Accent bar / badge color `[r, g, b, a]`.
    pub accent: [f32; 4],
    /// Subtle header background tint `[r, g, b, a]`.
    pub header_tint: [f32; 4],
}

impl Default for NodeCategoryStyle {
    fn default() -> Self {
        Self {
            accent: [0.35, 0.56, 0.85, 1.0],
            header_tint: [0.18, 0.21, 0.26, 1.0],
        }
    }
}

/// A node in world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: NodeId,
    pub title: String,
    pub category: String,
    pub style: NodeCategoryStyle,
    /// Top-left position in world space.
    pub pos: [f32; 2],
    /// Width and height in world space.
    pub size: [f32; 2],
    pub min_width: f32,
    pub header_height: f32,
    pub sockets: Vec<SocketDef>,
    pub output_node: bool,
    pub executing: bool,
    pub collapsed: bool,
}

impl origiri_canvas::Bounded for Node {
    fn bounds(&self) -> origiri_canvas::Rect {
        origiri_canvas::Rect::new(self.pos[0], self.pos[1], self.size[0], self.size[1])
    }
}

impl Node {
    /// Returns the world-space position of a socket's dot center.
    pub fn socket_world_pos(&self, socket: &SocketDef) -> [f32; 2] {
        let x = match socket.dir {
            SocketDir::Input => self.pos[0],
            SocketDir::Output => self.pos[0] + self.size[0],
        };
        [x, self.pos[1] + socket.local_y]
    }

    /// Finds a socket by ID.
    pub fn socket(&self, id: SocketId) -> Option<&SocketDef> {
        self.sockets.iter().find(|s| s.id == id)
    }
}

/// A directed connection between an output socket and an input socket.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub id: LinkId,
    pub from_node: NodeId,
    pub from_socket: SocketId,
    pub to_node: NodeId,
    pub to_socket: SocketId,
    /// Normalized RGBA color `[r, g, b, a]` in `0.0..=1.0`.
    pub color: [f32; 4],
}

/// Monotonic revision counters for incremental GPU and UI synchronization.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Revisions {
    /// Bumped when nodes or links are added, removed, or reconnected.
    pub topology: u64,
    /// Bumped when node positions, sizes, or execution states change.
    pub layout: u64,
    /// Bumped when selection or hover highlights change.
    pub selection: u64,
    /// Bumped when camera pan or zoom changes.
    pub camera: u64,
}
