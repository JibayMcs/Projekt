//! Node wgpu textures registered with the egui-wgpu renderer (thumbnails, viewer, output
//! window). A node texture is stable as long as it is not recreated: it is only re-registered
//! if the engine changed it.
//!
//! The editor thumbnails do not show the full-resolution texture: a pyramid of reductions (on
//! the GPU, with no readback to the CPU) brings it down to a size suited to the zoom (power of
//! two, at least 1 texture pixel per screen pixel), which keeps the preview sharp and flicker
//! free at every zoom and lightens sampling. Each step halves the previous one (exact 2x2 box
//! filter) except the last, which goes to the target size: the average thus covers the whole
//! area of the source pixels, even for a 4K source.
//!
//! A thumbnail that is not animated is always a copy, even when no reduction is worth it: showing
//! the node texture itself would make it move whenever the node is recomputed for an output.

use std::collections::{BTreeSet, HashMap, HashSet};

use eframe::egui_wgpu::RenderState;
use egui::TextureId;
use projekt_engine::Engine;
use projekt_graph::{Graph, Node, NodeId};

/// Format of the reduced thumbnails.
const THUMBNAIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Minimum width of a reduced thumbnail (pixels).
const WIDTH_MIN: u32 = 32;
/// Number of reduction calls after which an unused intermediate step is released from the
/// pool.
const AGE_MAX_POOL: u64 = 120;
/// Maximum samples per axis of a step. A step never reduces by more than two per axis (see
/// [`reduction_steps`]): two samples per axis exactly cover the box.
const SAMPLES_MAX: u32 = 2;

const SHADER: &str = r#"
struct Reduction { step: vec2<f32>, n: vec2<f32>, };
@group(0) @binding(0) var<uniform> r: Reduction;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;
struct Output { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Output {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Output;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}
@fragment
fn fs(in: Output) -> @location(0) vec4<f32> {
    var acc = vec4<f32>(0.0);
    for (var iy = 0u; iy < u32(r.n.y); iy = iy + 1u) {
        for (var ix = 0u; ix < u32(r.n.x); ix = ix + 1u) {
            let d = (vec2<f32>(f32(ix), f32(iy)) + vec2<f32>(0.5)) / r.n - vec2<f32>(0.5);
            acc = acc + textureSampleLevel(src, smp, in.uv + d * r.step, 0.0);
        }
    }
    return acc / (r.n.x * r.n.y);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Reduction {
    /// Size of one target pixel in source coordinates (0..1).
    step: [f32; 2],
    /// Samples per axis.
    n: [f32; 2],
}

struct Reducer {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Reducer {
    fn new(device: &wgpu::Device) -> Self {
        let input = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("projekt.thumbnail"),
            entries: &[
                input(
                    0,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
                input(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                input(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("projekt.thumbnail"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("projekt.thumbnail"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("projekt.thumbnail"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: THUMBNAIL_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, layout, sampler }
    }
}

/// Reduced thumbnail of a node.
struct Thumbnail {
    target: wgpu::Texture,
    view_target: wgpu::TextureView,
    /// Binding of the first step (reading the engine texture), reused as long as the source and
    /// the size of the first step do not change.
    binding: Option<BindingSource>,
    id: TextureId,
}

/// Binding (uniform buffer and bind group) of the first step of a pyramid.
struct BindingSource {
    source: wgpu::Texture,
    output: (u32, u32),
    group: wgpu::BindGroup,
}

/// Intermediate step of a pyramid, shared between nodes (the passes of one encoder run in
/// order: a step of the same size can serve several thumbnails).
struct Intermediate {
    view: wgpu::TextureView,
    /// Bindings reading this step, by size of the next step (uniform buffer included).
    bindings: HashMap<(u32, u32), wgpu::BindGroup>,
    /// Number of the last reduction that used it (see [`AGE_MAX_POOL`]).
    used: u64,
}

/// Pool of intermediate steps, by size: no texture, buffer or bind group recreated at every
/// refresh of the animated previews.
#[derive(Default)]
struct ReductionPool {
    steps: HashMap<(u32, u32), Intermediate>,
    /// Number of the current reduction.
    call: u64,
}

impl ReductionPool {
    /// View of the intermediate step of size `size` (created on first need).
    fn step(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &mut Intermediate {
        let call = self.call;
        let e = self.steps.entry(size).or_insert_with(|| {
            let t = thumbnail_texture(device, size.0, size.1);
            Intermediate { view: t.create_view(&wgpu::TextureViewDescriptor::default()), bindings: HashMap::new(), used: call }
        });
        e.used = call;
        e
    }

    /// Releases the steps unused for [`AGE_MAX_POOL`] reductions.
    fn prune(&mut self) {
        let call = self.call;
        self.steps.retain(|_, e| call.saturating_sub(e.used) <= AGE_MAX_POOL);
    }
}

/// Texture of a thumbnail (or an intermediate step) of `width` x `height` pixels.
fn thumbnail_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("projekt.thumbnail"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: THUMBNAIL_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Encodes the pyramid of reductions of `source` (view `view`) into the thumbnail `m`: one
/// pass per step (see [`reduction_steps`]). The intermediate steps, their buffers and their
/// bindings come from the `pool`; the binding of the first step is kept in the thumbnail.
fn encode_pyramid(
    device: &wgpu::Device,
    r: &Reducer,
    pool: &mut ReductionPool,
    encoder: &mut wgpu::CommandEncoder,
    source: &wgpu::Texture,
    view: &wgpu::TextureView,
    m: &mut Thumbnail,
) {
    let size_source = (source.width(), source.height());
    let steps = reduction_steps(size_source, (m.target.width(), m.target.height()));
    let last = steps.len() - 1;
    let mut input = size_source;
    for (i, (w, h)) in steps.into_iter().enumerate() {
        let binding = if i == 0 {
            let valid = m.binding.as_ref().is_some_and(|l| l.source == *source && l.output == (w, h));
            if !valid {
                let group = bind(device, r, size_source, view, (w, h));
                m.binding = Some(BindingSource { source: source.clone(), output: (w, h), group });
            }
            m.binding.as_ref().map(|l| l.group.clone()).expect("first-step binding")
        } else {
            let e = pool.step(device, input);
            let view_input = e.view.clone();
            e.bindings.entry((w, h)).or_insert_with(|| bind(device, r, input, &view_input, (w, h))).clone()
        };
        let view_output = if i == last { m.view_target.clone() } else { pool.step(device, (w, h)).view.clone() };
        {
            let mut p = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("projekt.thumbnail"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view_output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&r.pipeline);
            p.set_bind_group(0, &binding, &[]);
            p.draw(0..3, 0..1);
        }
        input = (w, h);
    }
}

/// Binding of a step: from a source of size `(sl, sh)` to a target of `(width, height)`.
fn bind(
    device: &wgpu::Device,
    r: &Reducer,
    (sl, sh): (u32, u32),
    view: &wgpu::TextureView,
    (width, height): (u32, u32),
) -> wgpu::BindGroup {
    use wgpu::util::DeviceExt;
    let n = |s: u32, c: u32| (s as f32 / c as f32).ceil().clamp(1.0, SAMPLES_MAX as f32);
    let params = Reduction {
        step: [1.0 / width as f32, 1.0 / height as f32],
        n: [n(sl, width), n(sh, height)],
    };
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("projekt.thumbnail"),
        contents: bytemuck::bytes_of(&params),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("projekt.thumbnail"),
        layout: &r.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&r.sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(view) },
        ],
    })
}

#[derive(Default)]
pub struct Previews {
    cache: HashMap<NodeId, (wgpu::Texture, TextureId)>,
    thumbs: HashMap<NodeId, Thumbnail>,
    reducer: Option<Reducer>,
    pool: ReductionPool,
}

/// Nodes of `thumbs` that are not in `visible`: their thumbnails are to be released.
fn off_screen(thumbs: impl Iterator<Item = NodeId>, visible: &[NodeId]) -> Vec<NodeId> {
    let visible: HashSet<&NodeId> = visible.iter().collect();
    thumbs.filter(|n| !visible.contains(n)).collect()
}

/// Sizes of the steps of a reduction from `source` to `target` (in pixels, `(width, height)`),
/// target included and source excluded. As long as the target fits twice in the current size,
/// it is halved (exact 2x2 half-reduction); the last step goes to the target, with a factor
/// strictly below two.
pub fn reduction_steps(source: (u32, u32), target: (u32, u32)) -> Vec<(u32, u32)> {
    let (mut w, mut h) = source;
    let mut steps = Vec::new();
    while w >= 2 * target.0 && h >= 2 * target.1 {
        (w, h) = (w / 2, h / 2);
        steps.push((w, h));
    }
    steps.push(target);
    steps
}

/// Width, in graph units, the thumbnail of each of `nodes` is displayed at in the editor level
/// `level`, in the same order: the node's own body (a resized node shows its preview larger, so
/// its thumbnail must stay sharp), or the body of the component that shows it. Automatic size
/// for a node displayed by neither.
pub fn display_widths(g: &Graph, level: Option<NodeId>, nodes: &[NodeId]) -> Vec<f32> {
    let mut widths: HashMap<NodeId, f32> = HashMap::new();
    for n in nodes.iter().filter_map(|n| g.node(*n)).filter(|n| n.parent == level) {
        let shown = if g.is_component(n.id) || g.is_replicator(n.id) { crate::view::component_preview(g, n.id) } else { None };
        for target in std::iter::once(n.id).chain(shown) {
            let w = widths.entry(target).or_default();
            *w = w.max(n.body_size()[0]);
        }
    }
    nodes.iter().map(|n| widths.get(n).copied().unwrap_or(Node::SIZE_DEFAULT[0])).collect()
}

/// Width of the reduced thumbnail for a display of `px` screen pixels on a source `source`
/// pixels wide: power of two, or `None` if the source is enough (no gain).
pub fn thumbnail_width(px: f32, source: u32) -> Option<u32> {
    let wanted = (px.max(1.0).ceil() as u32).next_power_of_two().max(WIDTH_MIN);
    (wanted.saturating_mul(4) < source.saturating_mul(3)).then_some(wanted)
}

/// Size of the thumbnail of a source of `(width, height)` pixels shown on `px` screen pixels:
/// the reduced size, or `None` to show the node texture itself, which only an animated (`live`)
/// thumbnail may do; a still one then gets a copy at the size of the source.
pub fn thumbnail_size(px: f32, (width, height): (u32, u32), live: bool) -> Option<(u32, u32)> {
    match thumbnail_width(px, width) {
        Some(w) => Some((w, ((w as f32 * height as f32 / width as f32).round() as u32).max(1))),
        None => (!live).then_some((width, height)),
    }
}

/// Rectangle of a preview of proportion `aspect` (height / width) fitted in `area`: as large as
/// the area allows, centred. Without a valid proportion, the whole area.
pub fn fit_preview(area: egui::Rect, aspect: Option<f32>) -> egui::Rect {
    let Some(aspect) = aspect.filter(|a| a.is_finite() && *a > 0.0) else {
        return area;
    };
    // Fit the width, or the height when the preview would be too tall.
    let (mut w, mut h) = (area.width(), area.width() * aspect);
    if h > area.height() {
        h = area.height();
        w = h / aspect;
    }
    egui::Rect::from_center_size(area.center(), egui::vec2(w, h))
}

/// Height of the preview in a node body `body` tall, the rest of the body taking `rest`: what
/// is left, never below `minimum`.
pub fn preview_height(body: f32, rest: f32, minimum: f32) -> f32 {
    (body - rest).max(minimum)
}

impl Previews {
    pub fn id(&self, n: NodeId) -> Option<TextureId> {
        self.cache.get(&n).map(|(_, id)| *id)
    }

    /// Texture to show in an editor thumbnail: the reduced version if it exists, otherwise the
    /// node texture.
    pub fn thumbnail_id(&self, n: NodeId) -> Option<TextureId> {
        self.thumbs.get(&n).map(|m| m.id).or_else(|| self.id(n))
    }

    pub fn update(&mut self, engine: &Engine, graph: &Graph, rs: &RenderState) {
        crate::gpu::set_surface_format(rs.target_format);
        // Flattened view: the merged output of a replicator is a node of it.
        let graph = graph.expanded();
        let mut renderer = rs.renderer.write();
        // Deleted nodes (or without texture): full texture and thumbnail released.
        let to_remove: Vec<NodeId> = self
            .cache
            .keys()
            .chain(self.thumbs.keys())
            .filter(|n| graph.node(**n).is_none() || engine.texture(**n).is_none())
            .copied()
            .collect();
        for n in to_remove {
            if let Some((_, id)) = self.cache.remove(&n) {
                renderer.free_texture(&id);
            }
            if let Some(m) = self.thumbs.remove(&n) {
                renderer.free_texture(&m.id);
            }
        }
        for node in graph.nodes() {
            let (Some(tex), Some(view)) = (engine.texture(node.id), engine.texture_view(node.id)) else { continue };
            match self.cache.get_mut(&node.id) {
                Some((t, id)) => {
                    if *t != *tex {
                        renderer.update_egui_texture_from_wgpu_texture(&rs.device, view, wgpu::FilterMode::Linear, *id);
                        *t = tex.clone();
                    }
                }
                None => {
                    let id = renderer.register_native_texture(&rs.device, view, wgpu::FilterMode::Linear);
                    self.cache.insert(node.id, (tex.clone(), id));
                }
            }
        }
    }

    /// Reduces the textures of `nodes` (each displayed as a thumbnail as wide, in screen pixels,
    /// as the matching entry of `px`) to textures of a suitable size. A single GPU submission, no CPU readback.
    /// Only the thumbnails of `refresh` are recomputed (the others keep their last image,
    /// unless they do not exist yet or their size changes). An animated node (`live`) whose
    /// source is already small enough has no thumbnail of its own, see [`thumbnail_size`].
    /// The thumbnails of nodes absent from `nodes` (out of view) are released: when they
    /// reappear, they are recreated from the current content.
    pub fn reduce(
        &mut self,
        engine: &mut Engine,
        rs: &RenderState,
        nodes: &[NodeId],
        refresh: &[NodeId],
        live: &BTreeSet<NodeId>,
        px: &[f32],
    ) {
        let device = &rs.device;
        let reducer = self.reducer.get_or_insert_with(|| Reducer::new(device));
        self.pool.call += 1;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("projekt.thumbnails") });
        let mut frame_gpu = engine.begin_preview_timing(&mut encoder);
        let mut renderer = rs.renderer.write();
        for n in off_screen(self.thumbs.keys().copied(), nodes) {
            if let Some(m) = self.thumbs.remove(&n) {
                renderer.free_texture(&m.id);
            }
        }
        let mut passes = 0;
        let refresh: HashSet<&NodeId> = refresh.iter().collect();
        for (&n, &px) in nodes.iter().zip(px) {
            let (Some(source), Some(view)) = (engine.texture(n), engine.texture_view(n)) else { continue };
            let Some((width, height)) = thumbnail_size(px, (source.width(), source.height()), live.contains(&n)) else {
                if let Some(m) = self.thumbs.remove(&n) {
                    renderer.free_texture(&m.id);
                }
                continue;
            };
            // The source texture may change (a switch relaying another input): a still thumbnail
            // does not follow it.
            let fresh = !refresh.contains(&n)
                && self.thumbs.get(&n).is_some_and(|m| m.target.width() == width && m.target.height() == height);
            if fresh {
                continue;
            }
            let to_create = self.thumbs.get(&n).is_none_or(|m| m.target.width() != width || m.target.height() != height);
            if to_create {
                let target = thumbnail_texture(device, width, height);
                let view_target = target.create_view(&wgpu::TextureViewDescriptor::default());
                let id = match self.thumbs.get(&n) {
                    Some(m) => {
                        renderer.update_egui_texture_from_wgpu_texture(device, &view_target, wgpu::FilterMode::Linear, m.id);
                        m.id
                    }
                    None => renderer.register_native_texture(device, &view_target, wgpu::FilterMode::Linear),
                };
                self.thumbs.insert(n, Thumbnail { target, view_target, binding: None, id });
            }
            let Some(m) = self.thumbs.get_mut(&n) else { continue };
            encode_pyramid(device, reducer, &mut self.pool, &mut encoder, source, view, m);
            passes += 1;
        }
        if passes == 0 {
            return;
        }
        self.pool.prune();
        if let Some(image) = frame_gpu.as_ref() {
            engine.end_preview_timing(image, &mut encoder);
        }
        rs.queue.submit(Some(encoder.finish()));
        if let Some(image) = frame_gpu.take() {
            engine.submitted_preview_timing(image);
        }
    }

    pub fn clear(&mut self, rs: &RenderState) {
        let mut renderer = rs.renderer.write();
        for (_, (_, id)) in self.cache.drain() {
            renderer.free_texture(&id);
        }
        for (_, m) in self.thumbs.drain() {
            renderer.free_texture(&m.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reduced_thumbnail_follows_the_zoom_by_powers_of_two() {
        // 168 screen px on a 1920 source: 256; zoom 0.5: 128; zoom 3: 512.
        assert_eq!(thumbnail_width(168.0, 1920), Some(256));
        assert_eq!(thumbnail_width(84.0, 1920), Some(128));
        assert_eq!(thumbnail_width(504.0, 1920), Some(512));
        // Source already small: no reduction.
        assert_eq!(thumbnail_width(168.0, 256), None);
        assert_eq!(thumbnail_width(10.0, 1920), Some(WIDTH_MIN));
    }

    #[test]
    fn a_still_thumbnail_never_shows_the_node_texture() {
        // Worth reducing: same size whether it moves or not.
        for live in [true, false] {
            assert_eq!(thumbnail_size(168.0, (1920, 1080), live), Some((256, 144)));
        }
        // Source already small: the animated one shows it, the still one keeps a copy.
        assert_eq!(thumbnail_size(168.0, (256, 144), true), None);
        assert_eq!(thumbnail_size(168.0, (256, 144), false), Some((256, 144)));
    }

    #[test]
    fn the_reduction_goes_through_half_reductions() {
        // 1920x1080 to 256x144: two exact half-reductions, then the final step (factor 1.875).
        assert_eq!(reduction_steps((1920, 1080), (256, 144)), vec![(960, 540), (480, 270), (256, 144)]);
        // 4K to 128 px: the source is never reduced by more than two per step.
        let steps = reduction_steps((3840, 2160), (128, 72));
        assert_eq!(steps.last(), Some(&(128, 72)));
        let mut previous = (3840, 2160);
        for (w, h) in &steps {
            assert!(previous.0 < 2 * w + 2 && previous.1 < 2 * h + 2, "step too large: {previous:?} to {w}x{h}");
            previous = (*w, *h);
        }
        // A target already reached in one step needs no half-reduction.
        assert_eq!(reduction_steps((300, 200), (256, 171)), vec![(256, 171)]);
    }

    #[test]
    fn each_thumbnail_is_sized_by_its_own_node() {
        use projekt_graph::{Command, History};
        let mut h = History::new(Graph::new());
        let mut add = |kind: &str| h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let (big, small) = (add("texture.noise"), add("texture.noise"));
        h.apply(Command::ResizeNode { node: big, size: Some([1000.0, 500.0]) }).unwrap();
        assert_eq!(display_widths(h.graph(), None, &[big, small]), vec![1000.0, Node::SIZE_DEFAULT[0]]);
        // A component shows the preview of an inner node at the size of its own body.
        let screen = h.apply(Command::AddNode { kind: "output.screen".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        h.apply(Command::Connect { from: (small, "output".into()), to: (screen, "input".into()) }).unwrap();
        let component = h.apply(Command::Group { nodes: vec![small], name: None }).unwrap().created.unwrap();
        h.apply(Command::ResizeNode { node: component, size: Some([600.0, 300.0]) }).unwrap();
        let inner = crate::view::component_preview(h.graph(), component).unwrap();
        assert_eq!(display_widths(h.graph(), None, &[component, inner, big]), vec![600.0, 600.0, 1000.0]);
    }

    #[test]
    fn a_preview_is_fitted_in_the_body_with_its_aspect_ratio() {
        let area = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(200.0, 100.0));
        // Same proportion as the area: it fills it.
        assert_eq!(fit_preview(area, Some(0.5)), area);
        // Square in a wide area: the height is the limit, the preview is centred.
        let square = fit_preview(area, Some(1.0));
        assert_eq!(square, egui::Rect::from_center_size(area.center(), egui::vec2(100.0, 100.0)));
        // Wide in a tall area: the width is the limit, centred vertically.
        let tall = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 300.0));
        let wide = fit_preview(tall, Some(0.25));
        assert_eq!(wide.size(), egui::vec2(100.0, 25.0));
        assert_eq!(wide.center(), tall.center());
        // Any proportion: inside the area, same ratio, and the area is used in one direction.
        for aspect in [0.1, 0.56, 0.9, 1.7, 4.0] {
            let r = fit_preview(area, Some(aspect));
            assert!(area.contains_rect(r.shrink(1e-3)), "{aspect}: {r:?} outside {area:?}");
            assert!((r.height() / r.width() - aspect).abs() < 1e-3, "{aspect}: wrong proportion {r:?}");
            assert!(r.width() == area.width() || r.height() == area.height(), "{aspect}: dead area {r:?}");
        }
        // Unknown proportion: the whole area.
        assert_eq!(fit_preview(area, None), area);
        assert_eq!(fit_preview(area, Some(f32::NAN)), area);
        assert_eq!(fit_preview(area, Some(0.0)), area);
    }

    #[test]
    fn the_preview_takes_what_the_rest_of_the_body_leaves() {
        assert_eq!(preview_height(100.0, 30.0, 24.0), 70.0);
        assert_eq!(preview_height(100.0, 0.0, 24.0), 100.0);
        // The rest fills the body: the preview keeps its minimum rather than growing the node.
        assert_eq!(preview_height(100.0, 95.0, 24.0), 24.0);
    }

    #[test]
    fn thumbnails_out_of_view_are_to_be_released() {
        let (a, b, c) = (NodeId(1), NodeId(2), NodeId(3));
        assert_eq!(off_screen([a, b, c].into_iter(), &[b]), vec![a, c]);
        assert!(off_screen([a].into_iter(), &[a]).is_empty(), "a visible thumbnail is kept");
        assert_eq!(off_screen([a].into_iter(), &[]), vec![a], "nothing visible: everything is released");
    }
}
