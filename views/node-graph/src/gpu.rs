//! wgpu canvas renderer for `NodeGraphEngine`.
//!
//! Renders the entire graph into a shared `wgpu::Texture` (via `origiri_viewport::ViewportBridge`)
//! using instanced draw calls:
//! 1. Multi-scale background dot grid
//! 2. Cubic Bezier links (typed colors, selection/hover highlight, execution flow pulse)
//! 3. SDF node cards with drop shadows, category header tint/accent bar, and LOD modes
//! 4. Zoom-scaled socket dots with compatibility highlights
//! 5. Pending connection line, cut line, and rubber-band selection box

use std::mem;

use slint::wgpu_30::wgpu;

use origiri_canvas::LodLevel;
use crate::engine::{HoverTarget, NodeGraphEngine};

const LINK_SEGMENTS: u32 = 24;

/// Theme colors passed from Slint `Tokens` each frame (straight RGBA `0.0..=1.0`).
#[derive(Debug, Clone, Copy)]
pub struct GraphTheme {
    pub background: [f32; 4],
    pub grid_dot: [f32; 4],
    pub surface: [f32; 4],
    pub border: [f32; 4],
    pub accent: [f32; 4],
    pub success: [f32; 4],
    pub destructive: [f32; 4],
    pub corner_radius: f32,
    pub border_width: f32,
}

impl Default for GraphTheme {
    fn default() -> Self {
        Self {
            background: [0.09, 0.10, 0.12, 1.0],
            grid_dot: [0.24, 0.26, 0.30, 0.55],
            surface: [0.14, 0.16, 0.19, 1.0],
            border: [0.26, 0.29, 0.34, 1.0],
            accent: [0.33, 0.60, 0.96, 1.0],
            success: [0.36, 0.78, 0.48, 1.0],
            destructive: [0.90, 0.33, 0.33, 1.0],
            corner_radius: 6.0,
            border_width: 1.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Globals {
    view_size: [f32; 2],
    pan: [f32; 2],
    zoom: f32,
    pixel_scale: f32,
    time: f32,
    lod_mode: u32,
    grid_dot: [f32; 4],
    surface: [f32; 4],
    border: [f32; 4],
    accent: [f32; 4],
    success: [f32; 4],
    box_rect: [f32; 4], // [x, y, w, h] in world space; w <= 0 means hidden
    corner_radius: f32,
    border_width: f32,
    _pad0: f32,
    _pad1: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpuNode {
    pos: [f32; 2],
    size: [f32; 2],
    accent: [f32; 4],
    header_tint: [f32; 4],
    header_height: f32,
    flags: u32, // bit 0: selected, bit 1: hovered, bit 2: executing, bit 3: output_node
    _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpuLink {
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    color: [f32; 4],
    flags: u32, // bit 0: selected, bit 1: hovered, bit 2: executing, bit 3: pending
    width: f32,
    _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpuSocket {
    pos: [f32; 2],
    flags: u32, // bit 0: compat_highlight, bit 1: dimmed
    _pad: u32,
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpuLineSeg {
    a: [f32; 2],
    b: [f32; 2],
    color: [f32; 4],
}

/// GPU resources and cached instance buffers for rendering a `NodeGraphEngine`.
pub struct GpuNodeGraph {
    globals_buf: wgpu::Buffer,
    nodes_buf: GpuStorageBuf,
    links_buf: GpuStorageBuf,
    sockets_buf: GpuStorageBuf,
    cut_buf: GpuStorageBuf,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    grid_pipeline: wgpu::RenderPipeline,
    link_pipeline: wgpu::RenderPipeline,
    node_pipeline: wgpu::RenderPipeline,
    socket_pipeline: wgpu::RenderPipeline,
    cut_pipeline: wgpu::RenderPipeline,
    box_pipeline: wgpu::RenderPipeline,

    node_count: u32,
    link_count: u32,
    socket_count: u32,
    cut_count: u32,

    cached_topology: u64,
    cached_layout: u64,
    cached_selection: u64,
}

struct GpuStorageBuf {
    buf: wgpu::Buffer,
    capacity_bytes: usize,
}

impl GpuStorageBuf {
    fn new(device: &wgpu::Device, label: &str, min_bytes: usize) -> Self {
        let cap = min_bytes.max(64);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: cap as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buf,
            capacity_bytes: cap,
        }
    }

    /// Uploads `data`, reallocating if capacity is exceeded. Returns `true` if reallocated.
    fn write<T: Copy>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, label: &str, data: &[T]) -> bool {
        let bytes = as_bytes(data);
        let needed = bytes.len().max(64);
        let mut reallocated = false;
        if needed > self.capacity_bytes {
            let new_cap = needed.next_power_of_two();
            self.buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: new_cap as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_bytes = new_cap;
            reallocated = true;
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.buf, 0, bytes);
        }
        reallocated
    }
}

impl GpuNodeGraph {
    pub fn new(device: &wgpu::Device) -> Self {
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("node-graph-globals"),
            size: mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let nodes_buf = GpuStorageBuf::new(device, "node-graph-nodes", mem::size_of::<GpuNode>() * 64);
        let links_buf = GpuStorageBuf::new(device, "node-graph-links", mem::size_of::<GpuLink>() * 128);
        let sockets_buf = GpuStorageBuf::new(device, "node-graph-sockets", mem::size_of::<GpuSocket>() * 256);
        let cut_buf = GpuStorageBuf::new(device, "node-graph-cut", mem::size_of::<GpuLineSeg>() * 64);

        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("node-graph-bgl"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(3, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(4, wgpu::BufferBindingType::Storage { read_only: true }),
            ],
        });

        let bind_group = create_bind_group(
            device,
            &bind_group_layout,
            &globals_buf,
            &nodes_buf.buf,
            &links_buf.buf,
            &sockets_buf.buf,
            &cut_buf.buf,
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("node-graph-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("node-graph-pl"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let make_pipeline = |label: &str, vs: &str, fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        Self {
            globals_buf,
            nodes_buf,
            links_buf,
            sockets_buf,
            cut_buf,
            bind_group_layout,
            bind_group,
            grid_pipeline: make_pipeline("ng-grid", "vs_fullscreen", "fs_grid"),
            link_pipeline: make_pipeline("ng-link", "vs_link", "fs_link"),
            node_pipeline: make_pipeline("ng-node", "vs_node", "fs_node"),
            socket_pipeline: make_pipeline("ng-socket", "vs_socket", "fs_socket"),
            cut_pipeline: make_pipeline("ng-cut", "vs_cut", "fs_cut"),
            box_pipeline: make_pipeline("ng-box", "vs_box", "fs_box"),
            node_count: 0,
            link_count: 0,
            socket_count: 0,
            cut_count: 0,
            cached_topology: u64::MAX,
            cached_layout: u64::MAX,
            cached_selection: u64::MAX,
        }
    }

    /// Uploads changed graph buffers and records all draw calls into `encoder`.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        physical_size: (u32, u32),
        pixel_scale: f32,
        time_sec: f32,
        theme: &GraphTheme,
        engine: &NodeGraphEngine,
    ) {
        let rev = engine.revisions;
        let pending = engine.pending_link();
        let needs_rebuild = rev.topology != self.cached_topology
            || rev.layout != self.cached_layout
            || rev.selection != self.cached_selection
            || pending.is_some();

        let mut reallocated = false;
        if needs_rebuild {
            reallocated |= self.sync_buffers(device, queue, engine, pending.as_ref());
            self.cached_topology = rev.topology;
            self.cached_layout = rev.layout;
            self.cached_selection = rev.selection;
        }

        if let Some(cut_pts) = engine.cut_line_world()
            && cut_pts.len() >= 2
        {
            let segs: Vec<GpuLineSeg> = cut_pts
                .windows(2)
                .map(|w| GpuLineSeg {
                    a: w[0],
                    b: w[1],
                    color: theme.destructive,
                })
                .collect();
            self.cut_count = segs.len() as u32;
            reallocated |= self.cut_buf.write(device, queue, "node-graph-cut", &segs);
        } else {
            self.cut_count = 0;
        }

        if reallocated {
            self.bind_group = create_bind_group(
                device,
                &self.bind_group_layout,
                &self.globals_buf,
                &self.nodes_buf.buf,
                &self.links_buf.buf,
                &self.sockets_buf.buf,
                &self.cut_buf.buf,
            );
        }

        let lod_mode = match engine.camera.lod_level() {
            LodLevel::Detail => 0,
            LodLevel::Compact => 1,
            LodLevel::Overview => 2,
        };
        let box_rect = engine
            .selection_box_world()
            .map(|r| [r.x, r.y, r.w, r.h])
            .unwrap_or([0.0, 0.0, -1.0, -1.0]);

        let globals = Globals {
            view_size: [physical_size.0 as f32, physical_size.1 as f32],
            pan: engine.camera.pan,
            zoom: engine.camera.zoom * pixel_scale,
            pixel_scale,
            time: time_sec,
            lod_mode,
            grid_dot: theme.grid_dot,
            surface: theme.surface,
            border: theme.border,
            accent: theme.accent,
            success: theme.success,
            box_rect,
            corner_radius: theme.corner_radius,
            border_width: theme.border_width,
            _pad0: 0.0,
            _pad1: 0.0,
        };
        queue.write_buffer(&self.globals_buf, 0, as_bytes(&[globals]));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("node-graph-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: theme.background[0] as f64,
                        g: theme.background[1] as f64,
                        b: theme.background[2] as f64,
                        a: theme.background[3] as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        pass.set_bind_group(0, &self.bind_group, &[]);

        // 1. Multi-scale background dot grid
        pass.set_pipeline(&self.grid_pipeline);
        pass.draw(0..6, 0..1);

        // 2. Links (including optional pending link)
        if self.link_count > 0 {
            pass.set_pipeline(&self.link_pipeline);
            pass.draw(0..(LINK_SEGMENTS * 6), 0..self.link_count);
        }

        // 3. Node cards & shadows
        if self.node_count > 0 {
            pass.set_pipeline(&self.node_pipeline);
            pass.draw(0..6, 0..self.node_count);
        }

        // 4. Socket dots (Detail & Compact LOD)
        if self.socket_count > 0 && lod_mode < 2 {
            pass.set_pipeline(&self.socket_pipeline);
            pass.draw(0..6, 0..self.socket_count);
        }

        // 5. Cut line
        if self.cut_count > 0 {
            pass.set_pipeline(&self.cut_pipeline);
            pass.draw(0..6, 0..self.cut_count);
        }

        // 6. Rubber-band selection box
        if box_rect[2] > 0.0 && box_rect[3] > 0.0 {
            pass.set_pipeline(&self.box_pipeline);
            pass.draw(0..6, 0..1);
        }
    }

    fn sync_buffers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        engine: &NodeGraphEngine,
        pending: Option<&crate::engine::PendingLink>,
    ) -> bool {
        let hovered = engine.hovered();
        let selected_nodes = engine.selected_nodes();
        let selected_links = engine.selected_links();

        let mut gpu_nodes = Vec::with_capacity(engine.nodes().len());
        let mut gpu_sockets = Vec::with_capacity(engine.nodes().len() * 4);

        let pending_source = pending.and_then(|p| {
            let n = engine.node(p.source_node)?;
            let s = n.socket(p.source_socket)?;
            Some((p.source_node, s.dir, s.type_name.as_str()))
        });

        for n in engine.nodes() {
            let mut flags = 0u32;
            if selected_nodes.contains(&n.id) {
                flags |= 1;
            }
            if matches!(hovered, HoverTarget::Node(id) | HoverTarget::ResizeEdge(id) if id == n.id) {
                flags |= 2;
            }
            if n.executing {
                flags |= 4;
            }
            if n.output_node {
                flags |= 8;
            }
            gpu_nodes.push(GpuNode {
                pos: n.pos,
                size: n.size,
                accent: n.style.accent,
                header_tint: n.style.header_tint,
                header_height: n.header_height,
                flags,
                _pad: [0; 2],
            });

            for s in &n.sockets {
                let mut sflags = 0u32;
                if let Some((src_node, src_dir, src_type)) = pending_source {
                    let is_compatible = n.id != src_node
                        && s.dir != src_dir
                        && (src_type.is_empty() || s.type_name.is_empty() || src_type == s.type_name);
                    if is_compatible {
                        sflags |= 1;
                    } else if !(n.id == src_node && s.id == pending.unwrap().source_socket) {
                        sflags |= 2;
                    }
                } else if matches!(hovered, HoverTarget::Socket(nid, sid) if nid == n.id && sid == s.id) {
                    sflags |= 1;
                }
                gpu_sockets.push(GpuSocket {
                    pos: n.socket_world_pos(s),
                    flags: sflags,
                    _pad: 0,
                    color: s.color,
                });
            }
        }

        let mut gpu_links = Vec::with_capacity(engine.links().len() + usize::from(pending.is_some()));
        for l in engine.links() {
            let Some((p0, p1, p2, p3)) = engine.link_bezier(l) else {
                continue;
            };
            let mut flags = 0u32;
            if selected_links.contains(&l.id) {
                flags |= 1;
            }
            if matches!(hovered, HoverTarget::Link(id) if id == l.id) {
                flags |= 2;
            }
            let to_exec = engine.node(l.to_node).is_some_and(|n| n.executing);
            if to_exec {
                flags |= 4;
            }
            gpu_links.push(GpuLink {
                p0,
                p1,
                p2,
                p3,
                color: l.color,
                flags,
                width: if (flags & 1) != 0 { 3.2 } else { 2.2 },
                _pad: [0; 2],
            });
        }

        if let Some(p) = pending {
            let (p0, p3) = if p.from_is_output {
                (p.from_world, p.to_world)
            } else {
                (p.to_world, p.from_world)
            };
            let dx = ((p3[0] - p0[0]).abs() * 0.5).clamp(40.0, 220.0);
            gpu_links.push(GpuLink {
                p0,
                p1: [p0[0] + dx, p0[1]],
                p2: [p3[0] - dx, p3[1]],
                p3,
                color: p.color,
                flags: 8,
                width: 2.6,
                _pad: [0; 2],
            });
        }

        self.node_count = gpu_nodes.len() as u32;
        self.socket_count = gpu_sockets.len() as u32;
        self.link_count = gpu_links.len() as u32;

        let mut reallocated = false;
        reallocated |= self.nodes_buf.write(device, queue, "node-graph-nodes", &gpu_nodes);
        reallocated |= self.sockets_buf.write(device, queue, "node-graph-sockets", &gpu_sockets);
        reallocated |= self.links_buf.write(device, queue, "node-graph-links", &gpu_links);
        reallocated
    }
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    nodes: &wgpu::Buffer,
    links: &wgpu::Buffer,
    sockets: &wgpu::Buffer,
    cut: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("node-graph-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: nodes.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: links.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: sockets.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: cut.as_entire_binding() },
        ],
    })
}

fn as_bytes<T: Copy>(slice: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(slice.as_ptr() as *const u8, mem::size_of_val(slice))
    }
}

const SHADER: &str = r#"
struct Globals {
    view_size: vec2<f32>,
    pan: vec2<f32>,
    zoom: f32,
    pixel_scale: f32,
    time: f32,
    lod_mode: u32,
    grid_dot: vec4<f32>,
    surface: vec4<f32>,
    border: vec4<f32>,
    accent: vec4<f32>,
    success: vec4<f32>,
    box_rect: vec4<f32>,
    corner_radius: f32,
    border_width: f32,
    pad0: f32,
    pad1: f32,
};

struct GpuNode {
    pos: vec2<f32>,
    size: vec2<f32>,
    accent: vec4<f32>,
    header_tint: vec4<f32>,
    header_height: f32,
    flags: u32,
    pad0: u32,
    pad1: u32,
};

struct GpuLink {
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
    p3: vec2<f32>,
    color: vec4<f32>,
    flags: u32,
    width: f32,
    pad0: u32,
    pad1: u32,
};

struct GpuSocket {
    pos: vec2<f32>,
    flags: u32,
    pad0: u32,
    color: vec4<f32>,
};

struct GpuLineSeg {
    a: vec2<f32>,
    b: vec2<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> nodes: array<GpuNode>;
@group(0) @binding(2) var<storage, read> links: array<GpuLink>;
@group(0) @binding(3) var<storage, read> sockets: array<GpuSocket>;
@group(0) @binding(4) var<storage, read> cut_segs: array<GpuLineSeg>;

fn world_to_px(w: vec2<f32>) -> vec2<f32> {
    return (w - g.pan) * g.zoom;
}

fn px_to_ndc(px: vec2<f32>) -> vec4<f32> {
    let x = (px.x / g.view_size.x) * 2.0 - 1.0;
    let y = 1.0 - (px.y / g.view_size.y) * 2.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

var<private> unit_quad: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
    vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0)
);

// --- 1. Multi-scale Dot Grid ---

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
};

@vertex fn vs_fullscreen(@builtin(vertex_index) vi: u32) -> FullscreenOut {
    let uv = unit_quad[vi];
    let px = uv * g.view_size;
    var o: FullscreenOut;
    o.pos = px_to_ndc(px);
    o.px = px;
    return o;
}

fn grid_dot_alpha(world: vec2<f32>, spacing: f32, radius_px: f32) -> f32 {
    let cell = round(world / spacing) * spacing;
    let dist_px = length((world - cell) * g.zoom);
    return clamp(radius_px + 0.5 - dist_px, 0.0, 1.0);
}

@fragment fn fs_grid(i: FullscreenOut) -> @location(0) vec4<f32> {
    let world = i.px / g.zoom + g.pan;
    let minor_fade = clamp((g.zoom - 0.35 * g.pixel_scale) / (0.45 * g.pixel_scale), 0.0, 1.0);
    let minor = grid_dot_alpha(world, 24.0, 1.0 * g.pixel_scale) * minor_fade * 0.45;
    let major = grid_dot_alpha(world, 120.0, 1.4 * g.pixel_scale) * 0.9;
    let a = max(minor, major) * g.grid_dot.a;
    return vec4<f32>(g.grid_dot.rgb, a);
}

// --- 2. Cubic Bezier Links ---

struct LinkOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) dist: f32,
    @location(1) half_w: f32,
    @location(2) t: f32,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) flags: u32,
};

fn eval_bezier(p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>, p3: vec2<f32>, t: f32) -> vec2<f32> {
    let u = 1.0 - t;
    return u*u*u*p0 + 3.0*u*u*t*p1 + 3.0*u*t*t*p2 + t*t*t*p3;
}

@vertex fn vs_link(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LinkOut {
    let l = links[ii];
    let seg = vi / 6u;
    let corner = vi % 6u;
    let segs = 24.0;
    let t0 = f32(seg) / segs;
    let t1 = f32(seg + 1u) / segs;

    let a = world_to_px(eval_bezier(l.p0, l.p1, l.p2, l.p3, t0));
    let b = world_to_px(eval_bezier(l.p0, l.p1, l.p2, l.p3, t1));
    let dir = normalize(b - a + vec2<f32>(1e-5, 0.0));
    let nrm = vec2<f32>(-dir.y, dir.x);

    let zoom_scale = clamp(g.zoom / g.pixel_scale, 0.35, 1.2);
    let half_w = l.width * 0.5 * g.pixel_scale * zoom_scale;
    let pad = half_w + 1.5 * g.pixel_scale;

    let q = unit_quad[corner]; // x along seg, y across
    let side = q.y * 2.0 - 1.0;
    let base = mix(a - dir * (1.0 * g.pixel_scale), b + dir * (1.0 * g.pixel_scale), q.x);
    let px = base + nrm * (side * pad);

    var o: LinkOut;
    o.pos = px_to_ndc(px);
    o.dist = side * pad;
    o.half_w = half_w;
    o.t = mix(t0, t1, q.x);
    o.color = l.color;
    o.flags = l.flags;
    return o;
}

@fragment fn fs_link(i: LinkOut) -> @location(0) vec4<f32> {
    let aa = clamp(i.half_w + 0.75 - abs(i.dist), 0.0, 1.0);
    var col = i.color;
    if ((i.flags & 1u) != 0u) {
        col = mix(col, g.accent, 0.65);
    } else if ((i.flags & 2u) != 0u) {
        col = mix(col, vec4<f32>(1.0, 1.0, 1.0, 1.0), 0.25);
    } else if ((i.flags & 8u) == 0u) {
        col.a *= 0.85;
    }
    if ((i.flags & 4u) != 0u) {
        let pulse = 0.5 + 0.5 * sin(i.t * 16.0 - g.time * 6.0);
        col = mix(col, vec4<f32>(1.0, 1.0, 1.0, 1.0), pulse * 0.45);
    }
    return vec4<f32>(col.rgb, col.a * aa);
}

// --- 3. SDF Node Cards & Shadows ---

struct NodeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) size_px: vec2<f32>,
    @location(2) header_px: f32,
    @location(3) accent: vec4<f32>,
    @location(4) header_tint: vec4<f32>,
    @location(5) @interpolate(flat) flags: u32,
};

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

@vertex fn vs_node(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> NodeOut {
    let n = nodes[ii];
    let top_left = world_to_px(n.pos);
    let size_px = n.size * g.zoom;
    let shadow_pad = 14.0 * g.pixel_scale;
    let q = unit_quad[vi];
    let local_px = mix(vec2<f32>(-shadow_pad), size_px + vec2<f32>(shadow_pad), q);

    var o: NodeOut;
    o.pos = px_to_ndc(top_left + local_px);
    o.local_px = local_px;
    o.size_px = size_px;
    o.header_px = n.header_height * g.zoom;
    o.accent = n.accent;
    o.header_tint = n.header_tint;
    o.flags = n.flags;
    return o;
}

@fragment fn fs_node(i: NodeOut) -> @location(0) vec4<f32> {
    let half_s = i.size_px * 0.5;
    let center_p = i.local_px - half_s;
    let radius = clamp(g.corner_radius * g.zoom, 0.0, 16.0 * g.pixel_scale);
    let d = sd_rounded_box(center_p, half_s, radius);

    // Overview LOD: lightweight tinted block + selection ring
    if (g.lod_mode == 2u) {
        let fill_a = clamp(0.5 - d, 0.0, 1.0);
        var col = mix(g.surface, i.accent, 0.35);
        if ((i.flags & 1u) != 0u) {
            col = mix(col, g.accent, 0.45);
        }
        return vec4<f32>(col.rgb, fill_a * 0.92);
    }

    // Drop shadow
    let shadow_d = sd_rounded_box(center_p - vec2<f32>(0.0, 3.0 * g.pixel_scale), half_s, radius);
    let shadow_a = exp(-max(shadow_d, 0.0) / (5.5 * g.pixel_scale)) * 0.36;
    var out_col = vec4<f32>(0.0, 0.0, 0.0, shadow_a);

    // Card fill
    let body_a = clamp(0.5 - d, 0.0, 1.0);
    if (body_a > 0.0) {
        var fill = g.surface;
        if (i.header_px > 0.0 && i.local_px.y <= i.header_px) {
            fill = i.header_tint;
            if ((i.flags & 4u) != 0u) {
                fill = mix(fill, g.success, 0.28);
            }
        }
        // Left category accent bar
        let bar_w = clamp(3.5 * g.zoom, 2.0, 5.0 * g.pixel_scale);
        if (i.header_px > 0.0 && i.local_px.x <= bar_w && i.local_px.y <= i.header_px) {
            fill = i.accent;
        }
        // Subtle divider below header
        if (i.header_px > 0.0 && abs(i.local_px.y - i.header_px) < 0.75 * g.pixel_scale) {
            fill = mix(fill, g.border, 0.7);
        }

        // Border
        var border_w = max(g.border_width, 0.5) * g.pixel_scale;
        var border_col = g.border;
        if ((i.flags & 4u) != 0u) {
            border_w = 2.2 * g.pixel_scale;
            border_col = g.success;
        } else if ((i.flags & 1u) != 0u) {
            border_w = 2.0 * g.pixel_scale;
            border_col = g.accent;
        } else if ((i.flags & 2u) != 0u) {
            border_col = mix(g.border, g.accent, 0.45);
        }
        let border_t = clamp(d + border_w, 0.0, 1.0);
        let card = mix(fill, border_col, border_t);
        out_col = mix(out_col, vec4<f32>(card.rgb, 1.0), body_a);
    }
    return out_col;
}

// --- 4. Socket Dots ---

struct SocketOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) flags: u32,
};

@vertex fn vs_socket(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> SocketOut {
    let s = sockets[ii];
    let center = world_to_px(s.pos);
    let r = clamp(5.0 * g.zoom, 2.5 * g.pixel_scale, 7.0 * g.pixel_scale);
    let pad = r + 5.0 * g.pixel_scale;
    let q = unit_quad[vi] * 2.0 - 1.0;

    var o: SocketOut;
    o.pos = px_to_ndc(center + q * pad);
    o.local_px = q * pad;
    o.radius = r;
    o.color = s.color;
    o.flags = s.flags;
    return o;
}

@fragment fn fs_socket(i: SocketOut) -> @location(0) vec4<f32> {
    let dist = length(i.local_px);
    var alpha_mul = 1.0;
    if ((i.flags & 2u) != 0u) {
        alpha_mul = 0.28;
    }

    // Compatible highlight outer ring
    var col = vec4<f32>(0.0);
    if ((i.flags & 1u) != 0u) {
        let ring_d = abs(dist - (i.radius + 2.8 * g.pixel_scale));
        let ring_a = clamp(1.3 * g.pixel_scale - ring_d, 0.0, 1.0);
        col = vec4<f32>(i.color.rgb, ring_a * 0.85);
    }

    let outer_a = clamp(i.radius + 1.2 * g.pixel_scale - dist, 0.0, 1.0);
    let inner_a = clamp(i.radius - dist, 0.0, 1.0);
    let dot_col = mix(g.surface, i.color, inner_a);
    let final_col = mix(col, vec4<f32>(dot_col.rgb, 1.0), outer_a);
    return vec4<f32>(final_col.rgb, final_col.a * alpha_mul);
}

// --- 5. Cut Line ---

struct CutOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex fn vs_cut(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> CutOut {
    let s = cut_segs[ii];
    let a = world_to_px(s.a);
    let b = world_to_px(s.b);
    let dir = normalize(b - a + vec2<f32>(1e-5, 0.0));
    let nrm = vec2<f32>(-dir.y, dir.x);
    let q = unit_quad[vi];
    let side = q.y * 2.0 - 1.0;
    let px = mix(a, b, q.x) + nrm * (side * 1.5 * g.pixel_scale);
    var o: CutOut;
    o.pos = px_to_ndc(px);
    o.color = s.color;
    return o;
}

@fragment fn fs_cut(i: CutOut) -> @location(0) vec4<f32> {
    return i.color;
}

// --- 6. Rubber-band Selection Box ---

struct BoxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) size_px: vec2<f32>,
};

@vertex fn vs_box(@builtin(vertex_index) vi: u32) -> BoxOut {
    let tl = world_to_px(g.box_rect.xy);
    let sz = g.box_rect.zw * g.zoom;
    let q = unit_quad[vi];
    var o: BoxOut;
    o.pos = px_to_ndc(tl + q * sz);
    o.local_px = q * sz;
    o.size_px = sz;
    return o;
}

@fragment fn fs_box(i: BoxOut) -> @location(0) vec4<f32> {
    let edge = min(
        min(i.local_px.x, i.size_px.x - i.local_px.x),
        min(i.local_px.y, i.size_px.y - i.local_px.y)
    );
    let is_border = edge < 1.5 * g.pixel_scale;
    if (is_border) {
        return vec4<f32>(g.accent.rgb, 0.9);
    }
    return vec4<f32>(g.accent.rgb, 0.14);
}
"#;
