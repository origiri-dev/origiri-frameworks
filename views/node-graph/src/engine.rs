//! Pure-Rust node graph state machine: pan/zoom camera, selection, gestures, and spatial culling.

use std::collections::{HashMap, HashSet};

use origiri_canvas::{
    Camera, Rect, SpatialGrid, WheelMomentum, cubic_bezier_point, segments_intersect,
};
use crate::types::{
    Link, LinkId, Node, NodeCategoryStyle, NodeId, Revisions, SocketDef, SocketDir, SocketId,
};

const SOCKET_HIT_RADIUS_PX: f32 = 11.0;
const RESIZE_EDGE_PX: f32 = 8.0;
const LINK_HIT_DISTANCE_PX: f32 = 7.0;
const BEZIER_SAMPLES: usize = 12;

/// Mouse cursor hint for the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorKind {
    Default,
    Resize,
    Socket,
}

/// Element currently hovered under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverTarget {
    None,
    Node(NodeId),
    ResizeEdge(NodeId),
    Socket(NodeId, SocketId),
    Link(LinkId),
}

/// Outcome returned by `NodeGraphEngine::press` so hosts can trigger domain actions (e.g. image pick).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressOutcome {
    None,
    /// The user clicked inside a node's body area.
    NodeBody(NodeId),
}

#[derive(Debug, Clone)]
enum Gesture {
    Idle,
    Pan,
    MoveNodes {
        moved: bool,
    },
    ResizeNode {
        node: NodeId,
    },
    ConnectSocket {
        from_node: NodeId,
        from_socket: SocketId,
        from_dir: SocketDir,
        color: [f32; 4],
        cursor_world: [f32; 2],
    },
    BoxSelect {
        start_world: [f32; 2],
        end_world: [f32; 2],
    },
    CutLinks {
        points_world: Vec<[f32; 2]>,
    },
}

/// Pending connection line being dragged by the user (in world coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingLink {
    pub from_world: [f32; 2],
    pub to_world: [f32; 2],
    pub from_is_output: bool,
    pub color: [f32; 4],
    pub source_node: NodeId,
    pub source_socket: SocketId,
}

/// General-purpose node graph engine.
pub struct NodeGraphEngine {
    nodes: Vec<Node>,
    node_index: HashMap<NodeId, usize>,
    links: Vec<Link>,
    spatial: SpatialGrid,
    spatial_dirty: bool,
    pub camera: Camera,
    momentum: WheelMomentum,
    selected_nodes: HashSet<NodeId>,
    selected_links: HashSet<LinkId>,
    hovered: HoverTarget,
    cursor: CursorKind,
    gesture: Gesture,
    pub revisions: Revisions,
    next_node_id: u32,
    next_link_id: u32,
}

impl Default for NodeGraphEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeGraphEngine {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            node_index: HashMap::new(),
            links: Vec::new(),
            spatial: SpatialGrid::new(),
            spatial_dirty: false,
            camera: Camera::default(),
            momentum: WheelMomentum::default(),
            selected_nodes: HashSet::new(),
            selected_links: HashSet::new(),
            hovered: HoverTarget::None,
            cursor: CursorKind::Default,
            gesture: Gesture::Idle,
            revisions: Revisions::default(),
            next_node_id: 1,
            next_link_id: 1,
        }
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    pub fn selected_nodes(&self) -> &HashSet<NodeId> {
        &self.selected_nodes
    }

    pub fn selected_links(&self) -> &HashSet<LinkId> {
        &self.selected_links
    }

    pub fn hovered(&self) -> HoverTarget {
        self.hovered
    }

    pub fn cursor(&self) -> CursorKind {
        self.cursor
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.node_index.get(&id).map(|&i| &self.nodes[i])
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        if let Some(&i) = self.node_index.get(&id) {
            self.spatial_dirty = true;
            self.revisions.layout += 1;
            Some(&mut self.nodes[i])
        } else {
            None
        }
    }

    /// Adds a new node and returns its assigned `NodeId`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_node(
        &mut self,
        title: impl Into<String>,
        category: impl Into<String>,
        style: NodeCategoryStyle,
        pos: [f32; 2],
        size: [f32; 2],
        min_width: f32,
        header_height: f32,
        sockets: Vec<SocketDef>,
        output_node: bool,
    ) -> NodeId {
        let id = NodeId(self.next_node_id);
        self.next_node_id += 1;
        let idx = self.nodes.len();
        self.nodes.push(Node {
            id,
            title: title.into(),
            category: category.into(),
            style,
            pos,
            size,
            min_width,
            header_height,
            sockets,
            output_node,
            executing: false,
            collapsed: false,
        });
        self.node_index.insert(id, idx);
        self.spatial_dirty = true;
        self.revisions.topology += 1;
        self.revisions.layout += 1;
        id
    }

    /// Connects an output socket to an input socket if compatible and not already connected.
    pub fn connect(
        &mut self,
        from_node: NodeId,
        from_socket: SocketId,
        to_node: NodeId,
        to_socket: SocketId,
    ) -> Option<LinkId> {
        if from_node == to_node {
            return None;
        }
        let (out_def, in_def) = {
            let n_from = self.node(from_node)?;
            let n_to = self.node(to_node)?;
            let s_from = n_from.socket(from_socket)?;
            let s_to = n_to.socket(to_socket)?;
            if s_from.dir != SocketDir::Output || s_to.dir != SocketDir::Input {
                return None;
            }
            if !sockets_compatible(s_from, s_to) {
                return None;
            }
            (s_from.color, s_to)
        };
        let _ = in_def;

        // Replace existing connection into the same input socket (single-input semantics).
        self.links
            .retain(|l| !(l.to_node == to_node && l.to_socket == to_socket));

        let id = LinkId(self.next_link_id);
        self.next_link_id += 1;
        self.links.push(Link {
            id,
            from_node,
            from_socket,
            to_node,
            to_socket,
            color: out_def,
        });
        self.revisions.topology += 1;
        Some(id)
    }

    /// Removes all selected nodes and links.
    pub fn delete_selected(&mut self) -> bool {
        if self.selected_nodes.is_empty() && self.selected_links.is_empty() {
            return false;
        }
        let removed_nodes = !self.selected_nodes.is_empty();
        if removed_nodes {
            self.links.retain(|l| {
                !self.selected_nodes.contains(&l.from_node)
                    && !self.selected_nodes.contains(&l.to_node)
                    && !self.selected_links.contains(&l.id)
            });
            self.nodes.retain(|n| !self.selected_nodes.contains(&n.id));
            self.rebuild_node_index();
            self.spatial_dirty = true;
        } else {
            self.links.retain(|l| !self.selected_links.contains(&l.id));
        }
        self.selected_nodes.clear();
        self.selected_links.clear();
        self.revisions.topology += 1;
        self.revisions.selection += 1;
        true
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.node_index.clear();
        self.links.clear();
        self.selected_nodes.clear();
        self.selected_links.clear();
        self.hovered = HoverTarget::None;
        self.gesture = Gesture::Idle;
        self.spatial_dirty = true;
        self.revisions.topology += 1;
        self.revisions.layout += 1;
        self.revisions.selection += 1;
    }

    /// Replaces node/link selection and hovered state from an external controller.
    pub fn set_selection_and_hover(
        &mut self,
        selected_nodes: HashSet<NodeId>,
        selected_links: HashSet<LinkId>,
        hovered: HoverTarget,
    ) {
        self.selected_nodes = selected_nodes;
        self.selected_links = selected_links;
        self.hovered = hovered;
        self.revisions.selection += 1;
    }

    /// Connects two sockets directly with an explicit `LinkId` (for syncing external graphs).
    pub fn push_raw_link(&mut self, link: Link) {
        self.links.push(link);
        self.revisions.topology += 1;
    }

    /// Adds a node with an explicit `NodeId` (for syncing external graphs).
    pub fn push_raw_node(&mut self, node: Node) {
        let idx = self.nodes.len();
        self.node_index.insert(node.id, idx);
        self.nodes.push(node);
        self.spatial_dirty = true;
        self.revisions.topology += 1;
        self.revisions.layout += 1;
    }

    /// Sets an active gesture overlay (pending link, box select, or cut line) from an external controller.
    pub fn set_external_pending_link(&mut self, pending: Option<PendingLink>) {
        if let Some(p) = pending {
            self.gesture = Gesture::ConnectSocket {
                from_node: p.source_node,
                from_socket: p.source_socket,
                from_dir: if p.from_is_output {
                    SocketDir::Output
                } else {
                    SocketDir::Input
                },
                color: p.color,
                cursor_world: p.to_world,
            };
        } else if matches!(self.gesture, Gesture::ConnectSocket { .. }) {
            self.gesture = Gesture::Idle;
        }
    }

    pub fn set_external_box_select(&mut self, rect: Option<Rect>) {
        if let Some(r) = rect {
            self.gesture = Gesture::BoxSelect {
                start_world: [r.x, r.y],
                end_world: [r.x + r.w, r.y + r.h],
            };
        } else if matches!(self.gesture, Gesture::BoxSelect { .. }) {
            self.gesture = Gesture::Idle;
        }
    }

    pub fn set_external_cut_line(&mut self, pts: Option<Vec<[f32; 2]>>) {
        if let Some(points_world) = pts {
            self.gesture = Gesture::CutLinks { points_world };
        } else if matches!(self.gesture, Gesture::CutLinks { .. }) {
            self.gesture = Gesture::Idle;
        }
    }

    fn rebuild_node_index(&mut self) {
        self.node_index.clear();
        for (i, n) in self.nodes.iter().enumerate() {
            self.node_index.insert(n.id, i);
        }
    }

    fn ensure_spatial(&mut self) {
        if self.spatial_dirty {
            self.spatial.rebuild(&self.nodes, 12.0);
            self.spatial_dirty = false;
        }
    }

    /// Returns indices into `self.nodes()` that intersect the current viewport.
    pub fn visible_node_indices(&mut self, view_size: [f32; 2]) -> Vec<usize> {
        self.ensure_spatial();
        let rect = self.camera.visible_world_rect(view_size).expand(16.0);
        self.spatial.query_rect(rect, &self.nodes)
    }

    /// Returns the active dragged connection line, if any.
    pub fn pending_link(&self) -> Option<PendingLink> {
        if let Gesture::ConnectSocket {
            from_node,
            from_socket,
            from_dir,
            color,
            cursor_world,
        } = self.gesture
        {
            let node = self.node(from_node)?;
            let sock = node.socket(from_socket)?;
            return Some(PendingLink {
                from_world: node.socket_world_pos(sock),
                to_world: cursor_world,
                from_is_output: from_dir == SocketDir::Output,
                color,
                source_node: from_node,
                source_socket: from_socket,
            });
        }
        None
    }

    /// Returns the active rubber-band selection rectangle in world coordinates, if any.
    pub fn selection_box_world(&self) -> Option<Rect> {
        if let Gesture::BoxSelect {
            start_world,
            end_world,
        } = self.gesture
        {
            Some(Rect::from_points(start_world, end_world))
        } else {
            None
        }
    }

    /// Returns the active cut-line polyline in world coordinates, if any.
    pub fn cut_line_world(&self) -> Option<&[[f32; 2]]> {
        if let Gesture::CutLinks { points_world } = &self.gesture {
            Some(points_world)
        } else {
            None
        }
    }

    /// Fits all nodes into `view_size`.
    pub fn fit_all(&mut self, view_size: [f32; 2]) {
        if self.nodes.is_empty() {
            self.camera.pan = [0.0, 0.0];
            self.camera.zoom = 1.0;
            self.revisions.camera += 1;
            return;
        }
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for n in &self.nodes {
            min_x = min_x.min(n.pos[0]);
            min_y = min_y.min(n.pos[1]);
            max_x = max_x.max(n.pos[0] + n.size[0]);
            max_y = max_y.max(n.pos[1] + n.size[1]);
        }
        self.camera.fit_bounds(
            Rect::new(min_x, min_y, max_x - min_x, max_y - min_y),
            view_size,
            48.0,
        );
        self.revisions.camera += 1;
    }

    /// Hit-tests at `screen_pt` (sockets -> resize edge -> node body -> link).
    pub fn hit_test(&mut self, screen_pt: [f32; 2]) -> HoverTarget {
        self.ensure_spatial();
        let world_pt = self.camera.screen_to_world(screen_pt);
        let socket_r = SOCKET_HIT_RADIUS_PX / self.camera.zoom;
        let resize_margin = RESIZE_EDGE_PX / self.camera.zoom;

        let candidates = self.spatial.query_point(
            world_pt,
            socket_r.max(resize_margin),
            &self.nodes,
        );

        // Topmost node first.
        for &idx in candidates.iter().rev() {
            let n = &self.nodes[idx];
            // 1. Sockets
            for s in &n.sockets {
                let sp = n.socket_world_pos(s);
                let dx = world_pt[0] - sp[0];
                let dy = world_pt[1] - sp[1];
                if dx * dx + dy * dy <= socket_r * socket_r {
                    return HoverTarget::Socket(n.id, s.id);
                }
            }
            // 2. Right resize edge
            let right = n.pos[0] + n.size[0];
            if (world_pt[0] - right).abs() <= resize_margin
                && world_pt[1] >= n.pos[1]
                && world_pt[1] <= n.pos[1] + n.size[1]
            {
                return HoverTarget::ResizeEdge(n.id);
            }
            // 3. Node body
            let body = Rect::new(n.pos[0], n.pos[1], n.size[0], n.size[1]);
            if body.contains(world_pt) {
                return HoverTarget::Node(n.id);
            }
        }

        // 4. Links
        let link_r = LINK_HIT_DISTANCE_PX / self.camera.zoom;
        if let Some(lid) = self.hit_test_link(world_pt, link_r) {
            return HoverTarget::Link(lid);
        }

        HoverTarget::None
    }

    fn hit_test_link(&self, world_pt: [f32; 2], threshold: f32) -> Option<LinkId> {
        let thresh_sq = threshold * threshold;
        for link in self.links.iter().rev() {
            let Some((p0, p1, p2, p3)) = self.link_bezier(link) else {
                continue;
            };
            // Quick AABB reject
            let min_x = p0[0].min(p3[0]).min(p1[0]).min(p2[0]) - threshold;
            let max_x = p0[0].max(p3[0]).max(p1[0]).max(p2[0]) + threshold;
            let min_y = p0[1].min(p3[1]).min(p1[1]).min(p2[1]) - threshold;
            let max_y = p0[1].max(p3[1]).max(p1[1]).max(p2[1]) + threshold;
            if world_pt[0] < min_x
                || world_pt[0] > max_x
                || world_pt[1] < min_y
                || world_pt[1] > max_y
            {
                continue;
            }
            let mut prev = p0;
            for step in 1..=BEZIER_SAMPLES {
                let t = step as f32 / BEZIER_SAMPLES as f32;
                let cur = cubic_bezier_point(p0, p1, p2, p3, t);
                if dist_sq_to_segment(world_pt, prev, cur) <= thresh_sq {
                    return Some(link.id);
                }
                prev = cur;
            }
        }
        None
    }

    pub fn link_bezier(&self, link: &Link) -> Option<([f32; 2], [f32; 2], [f32; 2], [f32; 2])> {
        let n_from = self.node(link.from_node)?;
        let n_to = self.node(link.to_node)?;
        let s_from = n_from.socket(link.from_socket)?;
        let s_to = n_to.socket(link.to_socket)?;
        let p0 = n_from.socket_world_pos(s_from);
        let p3 = n_to.socket_world_pos(s_to);
        let dx = ((p3[0] - p0[0]).abs() * 0.5).clamp(40.0, 220.0);
        let p1 = [p0[0] + dx, p0[1]];
        let p2 = [p3[0] - dx, p3[1]];
        Some((p0, p1, p2, p3))
    }

    pub fn hover(&mut self, screen_pt: [f32; 2]) {
        let target = self.hit_test(screen_pt);
        let cursor = match target {
            HoverTarget::Socket(_, _) => CursorKind::Socket,
            HoverTarget::ResizeEdge(_) => CursorKind::Resize,
            _ => CursorKind::Default,
        };
        if target != self.hovered || cursor != self.cursor {
            self.hovered = target;
            self.cursor = cursor;
            self.revisions.selection += 1;
        }
    }

    pub fn press(&mut self, screen_pt: [f32; 2]) -> PressOutcome {
        let target = self.hit_test(screen_pt);
        let world_pt = self.camera.screen_to_world(screen_pt);
        match target {
            HoverTarget::Socket(nid, sid) => {
                if let Some(node) = self.node(nid)
                    && let Some(sock) = node.socket(sid)
                {
                    self.gesture = Gesture::ConnectSocket {
                        from_node: nid,
                        from_socket: sid,
                        from_dir: sock.dir,
                        color: sock.color,
                        cursor_world: world_pt,
                    };
                }
                PressOutcome::None
            }
            HoverTarget::ResizeEdge(nid) => {
                self.selected_nodes.clear();
                self.selected_links.clear();
                self.selected_nodes.insert(nid);
                self.revisions.selection += 1;
                self.gesture = Gesture::ResizeNode { node: nid };
                PressOutcome::None
            }
            HoverTarget::Node(nid) => {
                if !self.selected_nodes.contains(&nid) {
                    self.selected_nodes.clear();
                    self.selected_links.clear();
                    self.selected_nodes.insert(nid);
                    self.revisions.selection += 1;
                }
                self.gesture = Gesture::MoveNodes { moved: false };
                PressOutcome::NodeBody(nid)
            }
            HoverTarget::Link(lid) => {
                self.selected_nodes.clear();
                self.selected_links.clear();
                self.selected_links.insert(lid);
                self.revisions.selection += 1;
                self.gesture = Gesture::Idle;
                PressOutcome::None
            }
            HoverTarget::None => {
                if !self.selected_nodes.is_empty() || !self.selected_links.is_empty() {
                    self.selected_nodes.clear();
                    self.selected_links.clear();
                    self.revisions.selection += 1;
                }
                self.gesture = Gesture::Pan;
                PressOutcome::None
            }
        }
    }

    pub fn box_press(&mut self, screen_pt: [f32; 2]) {
        let world_pt = self.camera.screen_to_world(screen_pt);
        self.gesture = Gesture::BoxSelect {
            start_world: world_pt,
            end_world: world_pt,
        };
    }

    pub fn cut_press(&mut self, screen_pt: [f32; 2]) {
        let world_pt = self.camera.screen_to_world(screen_pt);
        self.gesture = Gesture::CutLinks {
            points_world: vec![world_pt],
        };
    }

    pub fn drag(&mut self, delta_screen: [f32; 2], screen_pt: [f32; 2]) {
        let world_pt = self.camera.screen_to_world(screen_pt);
        match &mut self.gesture {
            Gesture::Idle => {}
            Gesture::Pan => {
                self.camera.pan_by_screen(delta_screen);
                self.revisions.camera += 1;
            }
            Gesture::MoveNodes { moved } => {
                let dx = delta_screen[0] / self.camera.zoom;
                let dy = delta_screen[1] / self.camera.zoom;
                if dx != 0.0 || dy != 0.0 {
                    *moved = true;
                    for n in &mut self.nodes {
                        if self.selected_nodes.contains(&n.id) {
                            n.pos[0] += dx;
                            n.pos[1] += dy;
                        }
                    }
                    self.spatial_dirty = true;
                    self.revisions.layout += 1;
                }
            }
            Gesture::ResizeNode { node } => {
                let nid = *node;
                let dx = delta_screen[0] / self.camera.zoom;
                if let Some(n) = self.node_mut(nid) {
                    n.size[0] = (n.size[0] + dx).max(n.min_width);
                }
            }
            Gesture::ConnectSocket { cursor_world, .. } => {
                *cursor_world = world_pt;
            }
            Gesture::BoxSelect { end_world, .. } => {
                *end_world = world_pt;
            }
            Gesture::CutLinks { points_world } => {
                points_world.push(world_pt);
            }
        }
    }

    pub fn release(&mut self, screen_pt: [f32; 2]) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        match gesture {
            Gesture::ConnectSocket {
                from_node,
                from_socket,
                from_dir,
                ..
            } => {
                if let HoverTarget::Socket(to_node, to_socket) = self.hit_test(screen_pt) {
                    match from_dir {
                        SocketDir::Output => {
                            self.connect(from_node, from_socket, to_node, to_socket);
                        }
                        SocketDir::Input => {
                            self.connect(to_node, to_socket, from_node, from_socket);
                        }
                    }
                }
            }
            Gesture::BoxSelect {
                start_world,
                end_world,
            } => {
                let rect = Rect::from_points(start_world, end_world);
                self.ensure_spatial();
                let hits = self.spatial.query_rect(rect, &self.nodes);
                self.selected_nodes.clear();
                self.selected_links.clear();
                for idx in hits {
                    self.selected_nodes.insert(self.nodes[idx].id);
                }
                self.revisions.selection += 1;
            }
            Gesture::CutLinks { points_world } => {
                if points_world.len() >= 2 {
                    self.apply_cut_line(&points_world);
                }
            }
            _ => {}
        }
    }

    fn apply_cut_line(&mut self, cut_pts: &[[f32; 2]]) {
        let mut to_remove = HashSet::new();
        for link in &self.links {
            let Some((p0, p1, p2, p3)) = self.link_bezier(link) else {
                continue;
            };
            let mut prev = p0;
            'sample: for step in 1..=BEZIER_SAMPLES {
                let t = step as f32 / BEZIER_SAMPLES as f32;
                let cur = cubic_bezier_point(p0, p1, p2, p3, t);
                for seg in cut_pts.windows(2) {
                    if segments_intersect(prev, cur, seg[0], seg[1]) {
                        to_remove.insert(link.id);
                        break 'sample;
                    }
                }
                prev = cur;
            }
        }
        if !to_remove.is_empty() {
            self.links.retain(|l| !to_remove.contains(&l.id));
            self.revisions.topology += 1;
        }
    }

    /// Feeds scroll wheel delta into zoom momentum. Returns `true` if momentum animation is active.
    pub fn wheel(&mut self, delta_y: f32, screen_pt: [f32; 2]) -> bool {
        let factor = (1.0 + delta_y * 0.0015).clamp(0.75, 1.35);
        if self.camera.zoom_at(factor, screen_pt) {
            self.revisions.camera += 1;
        }
        self.momentum.on_wheel(delta_y as f64) && self.momentum.is_active()
    }

    /// Advances zoom momentum by one frame. Returns `true` if still active.
    pub fn tick_momentum(&mut self, screen_pt: [f32; 2]) -> bool {
        let old_zoom = self.camera.zoom as f64;
        if let Some((new_zoom, _, _)) = self.momentum.tick(old_zoom, [0.0, 0.0], [0.0, 0.0]) {
            let factor = (new_zoom / old_zoom) as f32;
            if self.camera.zoom_at(factor, screen_pt) {
                self.revisions.camera += 1;
            }
        }
        self.momentum.is_active()
    }
}

/// Checks whether an output socket can connect to an input socket.
pub fn sockets_compatible(out_sock: &SocketDef, in_sock: &SocketDef) -> bool {
    if out_sock.type_name.is_empty() || in_sock.type_name.is_empty() {
        return true;
    }
    out_sock.type_name == in_sock.type_name
}

fn dist_sq_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-6 {
        let dx = p[0] - a[0];
        let dy = p[1] - a[1];
        return dx * dx + dy * dy;
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len_sq).clamp(0.0, 1.0);
    let proj_x = a[0] + t * abx;
    let proj_y = a[1] + t * aby;
    let dx = p[0] - proj_x;
    let dy = p[1] - proj_y;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_sockets() -> Vec<SocketDef> {
        vec![
            SocketDef {
                id: SocketId(1),
                dir: SocketDir::Input,
                label: "in".into(),
                type_name: "IMAGE".into(),
                color: [0.3, 0.7, 0.9, 1.0],
                local_y: 40.0,
            },
            SocketDef {
                id: SocketId(2),
                dir: SocketDir::Output,
                label: "out".into(),
                type_name: "IMAGE".into(),
                color: [0.3, 0.7, 0.9, 1.0],
                local_y: 40.0,
            },
        ]
    }

    #[test]
    fn connect_and_type_check() {
        let mut engine = NodeGraphEngine::new();
        let n1 = engine.add_node(
            "A",
            "Cat",
            NodeCategoryStyle::default(),
            [0.0, 0.0],
            [180.0, 80.0],
            120.0,
            26.0,
            sample_sockets(),
            false,
        );
        let mut s2 = sample_sockets();
        s2[0].type_name = "LATENT".into();
        let n2 = engine.add_node(
            "B",
            "Cat",
            NodeCategoryStyle::default(),
            [300.0, 0.0],
            [180.0, 80.0],
            120.0,
            26.0,
            s2,
            false,
        );
        let n3 = engine.add_node(
            "C",
            "Cat",
            NodeCategoryStyle::default(),
            [300.0, 140.0],
            [180.0, 80.0],
            120.0,
            26.0,
            sample_sockets(),
            true,
        );

        // Self-connection rejected
        assert!(engine.connect(n1, SocketId(2), n1, SocketId(1)).is_none());
        // Type mismatch rejected
        assert!(engine.connect(n1, SocketId(2), n2, SocketId(1)).is_none());
        // Matching type succeeds
        assert!(engine.connect(n1, SocketId(2), n3, SocketId(1)).is_some());
        assert_eq!(engine.links().len(), 1);
    }

    #[test]
    fn spatial_culling_handles_thousands_of_nodes() {
        let mut engine = NodeGraphEngine::new();
        for row in 0..50 {
            for col in 0..100 {
                engine.add_node(
                    "Node",
                    "Cat",
                    NodeCategoryStyle::default(),
                    [col as f32 * 240.0, row as f32 * 140.0],
                    [180.0, 90.0],
                    120.0,
                    26.0,
                    vec![],
                    false,
                );
            }
        }
        assert_eq!(engine.nodes().len(), 5000);
        let visible = engine.visible_node_indices([800.0, 600.0]);
        assert!(visible.len() < 40, "expected < 40 visible nodes, got {}", visible.len());
        assert!(!visible.is_empty());
    }

    #[test]
    fn drag_node_and_box_select() {
        let mut engine = NodeGraphEngine::new();
        let n1 = engine.add_node(
            "N1",
            "Cat",
            NodeCategoryStyle::default(),
            [100.0, 100.0],
            [160.0, 80.0],
            120.0,
            26.0,
            vec![],
            false,
        );
        engine.press([150.0, 130.0]);
        engine.drag([25.0, 15.0], [175.0, 145.0]);
        engine.release([175.0, 145.0]);
        assert_eq!(engine.node(n1).unwrap().pos, [125.0, 115.0]);

        engine.press([10.0, 10.0]); // deselect
        assert!(engine.selected_nodes().is_empty());
        engine.box_press([100.0, 100.0]);
        engine.drag([200.0, 150.0], [300.0, 250.0]);
        engine.release([300.0, 250.0]);
        assert!(engine.selected_nodes().contains(&n1));
    }
}
