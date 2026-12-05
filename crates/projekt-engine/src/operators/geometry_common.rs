//! Building blocks shared by the Geometry nodes (this file declares no operator):
//! - [`Producer`] and [`GeometryNode`]: a Geometry node only codes the computation of its
//!   geometry; it is recomputed only if its parameters, its inputs or [`Producer::key`]
//!   change (so downstream nodes are not recomputed on every frame);
//! - the preview: the geometry drawn shaded or in wireframe, slowly rotating, framed
//!   on its bounding sphere, in the node's `preview` output texture.

use std::rc::Rc;

use crate::gpu_state::GpuState;
use crate::geometry::Geometry;
use crate::bindings::{Binding, BindingKind};
use crate::render3d::{Camera, Target3d, Render3dConfig, Draw, VertexLayout};
use crate::{Context, Operator, Params, OpResult, NodeTexture};

/// The computation specific to a Geometry node.
pub(crate) trait Producer: Default + 'static {
    /// Geometry input ports of the node (their change triggers the recomputation).
    const INPUTS: &'static [&'static str] = &[];

    /// Computes the geometry. A connected Geometry input that has no geometry yet (upstream node
    /// in error) is read through `ctx.geometry(port)`, which is then `None`. Nodes that do not
    /// read the points use `ctx.geometry_deferred(port)` (no bake).
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String>;

    /// Called on every evaluation, before [`Producer::key`], with write access to the frame: for
    /// a producer that records GPU work (the readback of a texture input...).
    fn update(&mut self, _ctx: &mut Context<'_>) -> Result<(), String> {
        Ok(())
    }

    /// Value that forces the recomputation when it changes, in addition to the parameters and inputs
    /// (the time of an animated node, the date of a file...).
    fn key(&self, _ctx: &Context<'_>) -> u64 {
        0
    }
}

/// Operator of a Geometry node: cached computation of a [`Producer`] and preview.
pub(crate) struct GeometryNode<P: Producer> {
    producer: P,
    /// Last successful computation: key, inputs (kept alive so that `Rc::ptr_eq` is reliable)
    /// and result.
    last: Option<(u64, u64, Vec<Option<Rc<Geometry>>>, Rc<Geometry>)>,
    preview: Preview,
    output: Option<NodeTexture>,
}

impl<P: Producer> Default for GeometryNode<P> {
    fn default() -> Self {
        Self { producer: P::default(), last: None, preview: Preview::default(), output: None }
    }
}

impl<P: Producer> Operator for GeometryNode<P> {
    /// The preview rotates: the node is redrawn every frame (the geometry computation,
    /// however, is cached as long as nothing has changed).
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        self.producer.update(ctx)?;
        // The received geometries, not baked: their bake is cached on them, so the same ones
        // give the same baked points.
        let inputs: Vec<Option<Rc<Geometry>>> = P::INPUTS.iter().map(|p| ctx.geometry_deferred(p).cloned()).collect();
        let (params, key) = (ctx.params.fingerprint(), self.producer.key(ctx));
        let up_to_date = self.last.as_ref().is_some_and(|(p, k, e, _)| {
            *p == params
                && *k == key
                && e.len() == inputs.len()
                && e.iter().zip(&inputs).all(|(a, b)| match (a, b) {
                    (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                })
        });
        let recomputed = !up_to_date;
        if recomputed {
            self.last = None;
            let g = Rc::new(self.producer.produce(ctx)?);
            self.last = Some((params, key, inputs, g));
        }
        let g = self.last.as_ref().map(|d| d.3.clone()).expect("computed geometry");
        let output = ctx.output_texture()?;
        self.preview.draw(ctx, &g, output)?;
        self.output = Some(output.clone());
        Ok(if recomputed { OpResult::Geometry(g) } else { OpResult::Unchanged })
    }

    fn info(&self) -> Option<String> {
        let (_, _, _, g) = self.last.as_ref()?;
        let copies = if g.instance_count() == 1 {
            String::new()
        } else {
            projekt_i18n::t!("engine.geometry.info_copies", count = g.instance_count())
        };
        let splats = g.splats.as_ref().map_or(0, |s| s.len());
        if g.mesh.is_point_cloud() || (splats > 0 && g.mesh.vertices.is_empty()) {
            let mut parts = Vec::new();
            if g.mesh.is_point_cloud() {
                parts.push(projekt_i18n::t!("engine.geometry.info_points", points = g.vertex_count()));
            }
            if splats > 0 {
                parts.push(projekt_i18n::t!("engine.geometry.info_splats", splats = splats));
            }
            return Some(format!("{}{copies}", parts.join(", ")));
        }
        let mut text = projekt_i18n::t!("engine.geometry.info", vertices = g.vertex_count(), triangles = g.mesh.triangle_count(), copies = copies);
        if splats > 0 {
            text = format!("{text}, {}", projekt_i18n::t!("engine.geometry.info_splats", splats = splats));
        }
        Some(text)
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.output.iter().map(|t| ("preview".to_string(), t.clone())).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Preview

const SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    // p = (1 if the mesh has a texture, 1 for wireframe, 0, 0)
    p: vec4<f32>,
    light: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) n: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) c: vec4<f32>,
};

@vertex
fn vs(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) c: vec4<f32>,
) -> S {
    let m = mat4x4<f32>(m0, m1, m2, m3);
    // Cofactors of the 3x3 part: the normal stays correct with a non-uniform scale.
    let nn = n.x * cross(m1.xyz, m2.xyz) + n.y * cross(m2.xyz, m0.xyz) + n.z * cross(m0.xyz, m1.xyz);
    return S(u.vp * (m * vec4<f32>(p, 1.0)), nn, uv, c);
}

@fragment
fn fs(i: S) -> @location(0) vec4<f32> {
    var base = i.c;
    if u.p.x > 0.5 {
        base = base * textureSampleLevel(tex, smp, i.uv, 0.0);
    }
    if u.p.y > 0.5 {
        return vec4<f32>(base.rgb, 1.0);
    }
    let light = normalize(u.light.xyz);
    let d = abs(dot(normalize(i.n), light));
    return vec4<f32>(base.rgb * (0.25 + 0.75 * d), 1.0);
}
"#;

/// Preview of point clouds and splats: one pixel per point, colored, without lighting.
const POINTS_SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) c: vec4<f32>,
};

@vertex
fn vs(
    @location(0) p: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) c: vec4<f32>,
) -> S {
    let m = mat4x4<f32>(m0, m1, m2, m3);
    return S(u.vp * (m * vec4<f32>(p, 1.0)), color * c);
}

@fragment
fn fs(i: S) -> @location(0) vec4<f32> {
    return vec4<f32>(i.c.rgb, 1.0);
}
"#;

/// Points drawn by the preview of a point cloud or of splats.
const PREVIEW_POINTS_MAX: usize = 60_000;
/// Splats less opaque than this are left out of the preview (floaters, haze).
const PREVIEW_OPACITY_MIN: f32 = 0.2;

/// Sampled points of a point cloud or of splats, uploaded once per geometry.
struct PointsPreview {
    /// The data the buffer was built from (kept alive so that `Rc::ptr_eq` is reliable).
    mesh: Rc<crate::geometry::Mesh>,
    splats: Option<Rc<crate::splats::SplatCloud>>,
    deformers: Rc<[crate::deform::Deformer]>,
    buffer: wgpu::Buffer,
    count: u32,
    /// Vertices and splats of the source: while they stay the same (an animated cloud), the
    /// framing is kept, so that the preview does not jitter nor sort every frame.
    source_len: (usize, usize),
    /// Framing in local space: center and radius of the 2 % to 98 % percentile box, so that a
    /// few far floaters do not shrink the scan to a dot.
    center: [f32; 3],
    radius: f32,
}

/// Position and linear color of the sampled points: point cloud vertices, then splat centers.
/// The deformers of `g` are applied to the sampled points only (see
/// [`crate::deform::Deformer::apply_point`]): the cost does not grow with the number of points.
fn sample_points(g: &Geometry) -> Vec<[f32; 7]> {
    let mut points = Vec::new();
    let deformed = |index: usize| {
        let mut p = crate::deform::raw_point(g, index).expect("sampled point in range");
        crate::deform::deform_point(&g.deformers, &mut p);
        p
    };
    let vertices = g.mesh.vertices.len();
    if g.mesh.is_point_cloud() {
        let step = vertices.div_ceil(PREVIEW_POINTS_MAX).max(1);
        for i in (0..vertices).step_by(step) {
            let (p, c) = if g.deformers.is_empty() {
                (g.mesh.vertices[i].position, g.mesh.color(i))
            } else {
                let d = deformed(i);
                (d.position, d.color)
            };
            points.push([p[0], p[1], p[2], c[0], c[1], c[2], 1.0]);
        }
    }
    if let Some(s) = &g.splats {
        let n = s.len();
        let step = n.div_ceil(PREVIEW_POINTS_MAX).max(1);
        for i in (0..n).step_by(step) {
            let (p, c) = if g.deformers.is_empty() {
                let c = s.linear_color(i);
                (s.positions[i], [c[0], c[1], c[2], s.opacities[i]])
            } else {
                let d = deformed(vertices + i);
                (d.position, d.color)
            };
            if c[3] < PREVIEW_OPACITY_MIN {
                continue;
            }
            points.push([p[0], p[1], p[2], c[0], c[1], c[2], 1.0]);
        }
    }
    points
}

/// Center and radius of the box between the 2nd and 98th percentiles of each axis.
fn robust_sphere(points: &[[f32; 7]]) -> Option<([f32; 3], f32)> {
    if points.is_empty() {
        return None;
    }
    let mut low = [0.0; 3];
    let mut high = [0.0; 3];
    let mut axis: Vec<f32> = Vec::with_capacity(points.len());
    for k in 0..3 {
        axis.clear();
        axis.extend(points.iter().map(|p| p[k]).filter(|v| v.is_finite()));
        if axis.is_empty() {
            return None;
        }
        let mut at = |q: f32| {
            let rank = ((axis.len() - 1) as f32 * q).round() as usize;
            *axis.select_nth_unstable_by(rank, f32::total_cmp).1
        };
        low[k] = at(0.02);
        high[k] = at(0.98);
    }
    let center = std::array::from_fn(|k| (low[k] + high[k]) / 2.0);
    let radius = ((high[0] - low[0]).powi(2) + (high[1] - low[1]).powi(2) + (high[2] - low[2]).powi(2)).sqrt() / 2.0;
    Some((center, radius))
}

#[derive(Default)]
struct Preview {
    state: GpuState,
    points: Option<PointsPreview>,
}

impl Preview {
    fn draw(&mut self, ctx: &mut Context<'_>, g: &Geometry, output: &NodeTexture) -> Result<(), String> {
        let background = [0.07, 0.08, 0.10, 1.0];
        let has_splats = g.splats.as_ref().is_some_and(|s| !s.is_empty());
        if !g.instances.is_empty() && (g.mesh.is_point_cloud() || (has_splats && g.mesh.indices.is_empty())) {
            return self.draw_points(ctx, g, output, background);
        }
        self.points = None;
        if g.instances.is_empty() || g.mesh.indices.is_empty() {
            ctx.clear(&output.view, background);
            return Ok(());
        }
        let device = ctx.device;
        let wireframe = ctx.params.int("preview_mode") == 1;
        let mut config = Render3dConfig::new(ctx.output_format());
        if wireframe {
            config.topology = wgpu::PrimitiveTopology::LineList;
        }
        config.bindings = vec![BindingKind::Uniform, BindingKind::FilterableTexture, BindingKind::Sampler];
        config.layouts = vec![
            VertexLayout {
                step: wgpu::VertexStepMode::Vertex,
                stride: 32,
                attributes: vec![
                    (wgpu::VertexFormat::Float32x3, 0),
                    (wgpu::VertexFormat::Float32x3, 12),
                    (wgpu::VertexFormat::Float32x2, 24),
                ],
            },
            VertexLayout {
                step: wgpu::VertexStepMode::Instance,
                stride: 80,
                attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            },
        ];
        let key = if wireframe { "geometry.preview.wireframe" } else { "geometry.preview.shaded" };
        let pipeline = ctx.pipeline_3d(key, &config, || SHADER.to_string())?;

        // Framing on the bounding sphere of all the instances, in slow orbit.
        let (center, radius) = g.bounding_sphere().unwrap_or(([0.0; 3], 1.0));
        let radius = radius.max(1e-3);
        let fov = 40.0f32;
        let distance = radius / (fov.to_radians() / 2.0).sin() * 1.1;
        let aspect = output.width as f32 / output.height.max(1) as f32;
        let mut camera = Camera::orbit(center, distance, ctx.time * 25.0, 22.0, fov, aspect);
        camera.near = (distance * 0.02).max(1e-4);
        camera.far = distance + radius * 3.0 + 1.0;
        let vp = camera.view_projection();

        let texture = g.mesh.texture_view(device, ctx.queue);
        let mut uniforms: Vec<f32> = vp.iter().flatten().copied().collect();
        uniforms.extend([if texture.is_some() { 1.0 } else { 0.0 }, if wireframe { 1.0 } else { 0.0 }, 0.0, 0.0]);
        uniforms.extend([0.4, 0.8, 0.5, 0.0]);
        let texture_view = texture.cloned().unwrap_or_else(|| ctx.view_or_empty(""));
        let sampler = ctx.sampler().clone();

        let buffers = g.mesh.buffers(device);
        let instances = g.instance_buffer(device);
        let (indices, count) = if wireframe { (&buffers.edges, buffers.edge_count) } else { (&buffers.indices, buffers.index_count) };
        let (depth, _) = self.state.depth(device, "depth", output.width, output.height);
        ctx.draw_3d(
            &pipeline,
            &Target3d { color: &output.view, depth: Some(&depth.view), background },
            &[Binding::Uniform(bytemuck::cast_slice(&uniforms)), Binding::Texture(&texture_view), Binding::Sampler(&sampler)],
            &Draw {
                vertices: &[&buffers.vertices, instances],
                indices: Some((indices, count)),
                vertex_count: 0,
                instance_count: g.instances.len() as u32,
            },
        );
        Ok(())
    }

    /// Preview of a point cloud or of splats: sampled colored points, framed on the bulk of
    /// the points of the first instance, in slow orbit.
    fn draw_points(&mut self, ctx: &mut Context<'_>, g: &Geometry, output: &NodeTexture, background: [f32; 4]) -> Result<(), String> {
        let device = ctx.device;
        let fresh = self.points.as_ref().is_some_and(|p| {
            Rc::ptr_eq(&p.mesh, &g.mesh)
                && Rc::ptr_eq(&p.deformers, &g.deformers)
                && match (&p.splats, &g.splats) {
                    (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if !fresh {
            let points = sample_points(g);
            let source_len = (g.mesh.vertices.len(), g.splats.as_ref().map_or(0, |s| s.len()));
            let bytes: &[u8] = bytemuck::cast_slice(&points);
            // An animated cloud: same size as before, the framing and the buffer are reused.
            if let Some(p) = self.points.as_mut().filter(|p| p.source_len == source_len && p.buffer.size() >= bytes.len() as u64) {
                ctx.queue.write_buffer(&p.buffer, 0, bytes);
                p.mesh = g.mesh.clone();
                p.splats = g.splats.clone();
                p.deformers = g.deformers.clone();
                p.count = points.len() as u32;
            } else {
                let Some((center, radius)) = robust_sphere(&points) else {
                    self.points = None;
                    ctx.clear(&output.view, background);
                    return Ok(());
                };
                use wgpu::util::DeviceExt;
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("geometry.preview.points"),
                    contents: bytes,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                });
                self.points = Some(PointsPreview {
                    mesh: g.mesh.clone(),
                    splats: g.splats.clone(),
                    deformers: g.deformers.clone(),
                    buffer,
                    count: points.len() as u32,
                    source_len,
                    center,
                    radius,
                });
            }
        }
        let p = self.points.as_ref().expect("points preview");

        let mut config = Render3dConfig::new(ctx.output_format());
        config.topology = wgpu::PrimitiveTopology::PointList;
        config.bindings = vec![BindingKind::Uniform];
        config.layouts = vec![
            VertexLayout {
                step: wgpu::VertexStepMode::Vertex,
                stride: 28,
                attributes: vec![(wgpu::VertexFormat::Float32x3, 0), (wgpu::VertexFormat::Float32x4, 12)],
            },
            VertexLayout {
                step: wgpu::VertexStepMode::Instance,
                stride: 80,
                attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            },
        ];
        let pipeline = ctx.pipeline_3d("geometry.preview.points", &config, || POINTS_SHADER.to_string())?;

        // Framing on the bulk of the points, moved by the first instance.
        let first = g.instances.first().map_or_else(crate::render3d::identity, |i| i.matrix);
        let center = crate::geometry::transform_point(&first, p.center);
        let scale = (0..3).map(|c| (first[c][0].powi(2) + first[c][1].powi(2) + first[c][2].powi(2)).sqrt()).fold(0.0f32, f32::max);
        let radius = (p.radius * scale.max(1e-6)).max(1e-3);
        let fov = 40.0f32;
        let distance = radius / (fov.to_radians() / 2.0).sin() * 1.1;
        let aspect = output.width as f32 / output.height.max(1) as f32;
        let mut camera = Camera::orbit(center, distance, ctx.time * 25.0, 22.0, fov, aspect);
        camera.near = (distance * 0.02).max(1e-4);
        camera.far = distance + radius * 6.0 + 1.0;
        let vp = camera.view_projection();
        let uniforms: Vec<f32> = vp.iter().flatten().copied().collect();

        let instances = g.instance_buffer(device);
        let (depth, _) = self.state.depth(device, "depth", output.width, output.height);
        ctx.draw_3d(
            &pipeline,
            &Target3d { color: &output.view, depth: Some(&depth.view), background },
            &[Binding::Uniform(bytemuck::cast_slice(&uniforms))],
            &Draw { vertices: &[&p.buffer, instances], indices: None, vertex_count: p.count, instance_count: g.instances.len() as u32 },
        );
        Ok(())
    }
}

/// Reading of the numeric parameters of primitives: an integer of known range.
pub(crate) fn nonneg_int(params: &Params<'_>, id: &str) -> u32 {
    params.int(id).max(0) as u32
}

#[cfg(test)]
pub(crate) mod tests {
    use projekt_graph::{Graph, History, NodeId};

    /// Reads the preview pixels of a node and tells whether they are not all background.
    pub(crate) fn preview_drawn(e: &crate::Engine, n: NodeId) -> bool {
        let img = e.read_rgba8(n).expect("reading the preview");
        let background = *img.get_pixel(0, 0);
        img.pixels().any(|p| p != &background)
    }

    pub(crate) fn new_history() -> History {
        History::new(Graph::new())
    }
}
