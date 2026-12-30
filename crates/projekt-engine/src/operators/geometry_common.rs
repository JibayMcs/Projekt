//! Building blocks shared by the Geometry nodes (this file declares no operator):
//! - [`Producer`] and [`GeometryNode`]: a Geometry node only codes the computation of its
//!   geometry; it is recomputed only if its parameters, its inputs, its files
//!   ([`Producer::external_signature`]) or the time ([`Producer::time_dependent`]) change, and its
//!   geometry only if [`Producer::key`] changes too (so downstream nodes are not recomputed on
//!   every frame). An input whose material
//!   alone changed (a linked texture, a material value) does not recompute anything either: the
//!   output takes the new material, see [`follow_materials`];
//! - the preview: the geometry drawn shaded or in wireframe, slowly rotating, framed
//!   on its bounding sphere, in the node's `preview` output texture. The rotation alone redraws
//!   the node only while its preview is looked at (see [`Operator::animated_preview`]). Point clouds and splats
//!   are drawn from a sample of their points: with deformers, only the sample is deformed
//!   (the preview never bakes the geometry).

use std::rc::Rc;

use crate::deform::{DeformedPoint, Deformer};
use crate::gpu_state::GpuState;
use crate::geometry::Geometry;
use crate::particles3d::{PARTICLE_WGSL, ParticleCloud};
use crate::bindings::{Binding, BindingKind};
use crate::render3d::{Camera, Target3d, Render3dConfig, Draw, VertexLayout};
use crate::{Context, Operator, Params, OpResult, NodeTexture};

/// The computation specific to a Geometry node.
pub(crate) trait Producer: Default + 'static {
    /// Geometry input ports of the node (their change triggers the recomputation).
    const INPUTS: &'static [&'static str] = &[];

    /// Those of [`Producer::INPUTS`] that take GPU particles ([`Geometry::particles`]) and hand
    /// them over to the output. On the others the node is in error: the CPU cannot read their
    /// points, and they must not vanish without a word.
    const PARTICLE_INPUTS: &'static [&'static str] = &[];

    /// Computes the geometry. A connected Geometry input that has no geometry yet (upstream node
    /// in error) is read through `ctx.geometry(port)`, which is then `None`. Nodes that do not
    /// read the points use `ctx.geometry_deferred(port)` (no bake).
    ///
    /// The result must not depend on the materials of the inputs, other than by handing one of
    /// them over to the output: it is not called again when they alone change.
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String>;

    /// Extra lines of the node info, after the vertex and triangle counts.
    fn details(&self) -> Option<String> {
        None
    }

    /// Called on every evaluation, before [`Producer::key`], with write access to the frame: for
    /// a producer that records GPU work (the readback of a texture input...).
    fn update(&mut self, _ctx: &mut Context<'_>) -> Result<(), String> {
        Ok(())
    }

    /// Value that forces the recomputation when it changes, in addition to the parameters, the
    /// inputs and [`Producer::external_signature`] (the time of an animated node...). Only read
    /// when the node is evaluated: a key that follows the time needs
    /// [`Producer::time_dependent`].
    fn key(&self, _ctx: &Context<'_>) -> u64 {
        0
    }

    /// True if the geometry changes with time (see [`Operator::time_dependent`]): the node is
    /// then evaluated at each new instant, even when it is only a dependency. The rotation of the
    /// preview does not count.
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        false
    }

    /// See [`Operator::warning`].
    fn warning(&self) -> Option<String> {
        None
    }

    /// See [`Operator::gpu_bytes`].
    fn gpu_bytes(&self) -> u64 {
        0
    }

    /// Fingerprint of the files the geometry is read from (see
    /// [`Operator::external_signature`]); part of the key too. Read through
    /// [`crate::files::stamp`]: asked on every frame.
    fn external_signature(&self, _params: &Params<'_>, _project_folder: Option<&std::path::Path>) -> u64 {
        0
    }
}

/// The output to give when the inputs went from `old` to `new` and only their materials
/// changed: `output` itself if it carries none of those materials (a merge drops them), else
/// `output` with the new one, without computing the points again. `None` if more than materials
/// changed, or if an input gained or lost its material: the node then computes its geometry.
fn follow_materials(output: &Rc<Geometry>, old: &[Option<Rc<Geometry>>], new: &[Option<Rc<Geometry>>]) -> Option<Rc<Geometry>> {
    if old.len() != new.len() {
        return None;
    }
    let mut material = None;
    for (a, b) in old.iter().zip(new) {
        match (a, b) {
            (Some(a), Some(b)) if Rc::ptr_eq(a, b) => {}
            (Some(a), Some(b)) if a.same_points(b) && a.material.is_some() == b.material.is_some() => {
                if let (Some(was), Some(is), Some(carried)) = (&a.material, &b.material, &output.material)
                    && Rc::ptr_eq(was, carried)
                {
                    material = Some(is.clone());
                }
            }
            (None, None) => {}
            _ => return None,
        }
    }
    Some(match material {
        Some(m) => Rc::new(output.restyled_material(Some(m))),
        None => output.clone(),
    })
}

/// Operator of a Geometry node: cached computation of a [`Producer`] and preview.
pub(crate) struct GeometryNode<P: Producer> {
    producer: P,
    /// Last successful computation: key, inputs (kept alive so that `Rc::ptr_eq` is reliable)
    /// and result.
    #[allow(clippy::type_complexity)]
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
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        self.producer.time_dependent(params)
    }

    /// The preview rotates: the node is redrawn every frame while it is looked at (the geometry
    /// computation, however, is cached as long as nothing has changed).
    fn animated_preview(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&std::path::Path>) -> u64 {
        self.producer.external_signature(params, project_folder)
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let refused = |p: &&&str| !P::PARTICLE_INPUTS.contains(*p) && ctx.geometry_deferred(p).is_some_and(|g| g.particles.is_some());
        if let Some(port) = P::INPUTS.iter().find(refused) {
            return Err(projekt_i18n::t!("engine.particles3d.unsupported", port = port));
        }
        self.producer.update(ctx)?;
        // The received geometries, not baked: their bake is cached on them, so the same ones
        // give the same baked points.
        let inputs: Vec<Option<Rc<Geometry>>> = P::INPUTS.iter().map(|p| ctx.geometry_deferred(p).cloned()).collect();
        let key = {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut h = DefaultHasher::new();
            self.producer.key(ctx).hash(&mut h);
            self.producer.external_signature(&ctx.params, ctx.project_folder).hash(&mut h);
            h.finish()
        };
        let params = ctx.params.fingerprint();
        let reused = self
            .last
            .as_ref()
            .filter(|(p, k, _, _)| *p == params && *k == key)
            .and_then(|(_, _, old, g)| follow_materials(g, old, &inputs).map(|new| (!Rc::ptr_eq(g, &new), new)));
        // `changed`: the output is another value, downstream nodes read it again.
        let changed = match reused {
            Some((changed, g)) => {
                // The latest inputs are kept: the previous ones (and their textures) are released.
                self.last = Some((params, key, inputs, g));
                changed
            }
            None => {
                self.last = None;
                let g = Rc::new(self.producer.produce(ctx)?);
                self.last = Some((params, key, inputs, g));
                true
            }
        };
        let g = self.last.as_ref().map(|d| d.3.clone()).expect("computed geometry");
        let output = ctx.output_texture()?;
        // Nobody looks at the preview (the node only feeds a render or an export): not drawn,
        // the engine has it drawn once it is looked at.
        if ctx.preview_watched() {
            self.preview.draw(ctx, &g, output)?;
        }
        self.output = Some(output.clone());
        Ok(if changed { OpResult::Geometry(g) } else { OpResult::Unchanged })
    }

    fn info(&self) -> Option<String> {
        let (_, _, _, g) = self.last.as_ref()?;
        let copies = if g.instance_count() == 1 {
            String::new()
        } else {
            projekt_i18n::t!("engine.geometry.info_copies", count = g.instance_count())
        };
        if let Some(p) = &g.particles {
            return Some(format!("{}{copies}", projekt_i18n::t!("engine.particles3d.info", count = p.capacity)));
        }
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
        if let Some(details) = self.producer.details() {
            text = format!("{text}\n{details}");
        }
        Some(text)
    }

    fn warning(&self) -> Option<String> {
        self.producer.warning()
    }

    fn gpu_bytes(&self) -> u64 {
        self.producer.gpu_bytes()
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

/// Preview of GPU particles, read in the vertex shader: one pixel per particle, without lighting.
/// `p.x`: one slot drawn every `p.x`.
const PARTICLES_SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    p: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> particles: array<Particle>;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) c: vec4<f32>,
};

@vertex
fn vs(
    @location(0) m0: vec4<f32>,
    @location(1) m1: vec4<f32>,
    @location(2) m2: vec4<f32>,
    @location(3) m3: vec4<f32>,
    @location(4) c: vec4<f32>,
    @builtin(vertex_index) i: u32,
) -> S {
    let p = particles[i * u32(u.p.x)];
    // A dead particle is out of the image.
    var o = S(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec4<f32>(0.0));
    if p.age < p.life {
        o = S(u.vp * (mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(p.position, 1.0)), particle_color(p) * c);
    }
    return o;
}

@fragment
fn fs(i: S) -> @location(0) vec4<f32> {
    return vec4<f32>(i.c.rgb, 1.0);
}
"#;

/// Points drawn by the preview of a point cloud, of splats or of particles.
const PREVIEW_POINTS_MAX: usize = 60_000;
/// Splats less opaque than this are left out of the preview (floaters, haze).
const PREVIEW_OPACITY_MIN: f32 = 0.2;

/// Sampled points of a point cloud or of splats before any deformer (point cloud vertices, then
/// splat centers), read once per source. They keep their index among all the points of the
/// geometry, so that the random numbers of the deformers match those of the bake.
struct PointSample {
    /// The data the sample was read from (kept alive so that `Rc::ptr_eq` is reliable).
    mesh: Rc<crate::geometry::Mesh>,
    splats: Option<Rc<crate::splats::SplatCloud>>,
    points: Vec<DeformedPoint>,
}

impl PointSample {
    fn new(g: &Geometry) -> Self {
        let vertices = g.mesh.vertices.len();
        let splats = g.splats.as_ref().map_or(0, |s| s.len());
        let sampled = |n: usize| (0..n).step_by(n.div_ceil(PREVIEW_POINTS_MAX).max(1));
        let cloud = if g.mesh.is_point_cloud() { vertices } else { 0 };
        let points = sampled(cloud)
            .chain(sampled(splats).map(|i| vertices + i))
            .map(|i| crate::deform::raw_point(g, i).expect("sampled point in range"))
            .collect();
        Self { mesh: g.mesh.clone(), splats: g.splats.clone(), points }
    }

    fn is_of(&self, g: &Geometry) -> bool {
        Rc::ptr_eq(&self.mesh, &g.mesh)
            && match (&self.splats, &g.splats) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }

    /// Writes into `out` the position and linear color of the sampled points once `stack` is
    /// applied to them, without the nearly transparent splats. The sample is at most
    /// [`PREVIEW_POINTS_MAX`] points, deformed on this thread without copying it: the cost does
    /// not grow with the number of points of the source.
    fn deform_into(&self, stack: &[Deformer], out: &mut Vec<[f32; 7]>) {
        let vertices = self.mesh.vertices.len();
        out.clear();
        crate::deform::for_each_deformed(stack, &self.points, |p| {
            if (p.index as usize) < vertices || p.color[3] >= PREVIEW_OPACITY_MIN {
                out.push([p.position[0], p.position[1], p.position[2], p.color[0], p.color[1], p.color[2], 1.0]);
            }
        });
    }
}

/// Preview of a point cloud or of splats: the sample of its source and, in `buffer`, the sample
/// deformed by `deformers`.
struct PointsPreview {
    sample: PointSample,
    deformers: Rc<[Deformer]>,
    vertices: Vec<[f32; 7]>,
    /// Large enough for the whole sample.
    buffer: wgpu::Buffer,
    /// Vertices and splats of the source: while they stay the same (an animated cloud), the
    /// framing is kept, so that the preview does not jitter nor sort every frame.
    source_len: (usize, usize),
    /// Framing in local space: center and radius of the 2 % to 98 % percentile box, so that a
    /// few far floaters do not shrink the scan to a dot. `None` while no point is visible.
    framing: Option<([f32; 3], f32)>,
}

impl PointsPreview {
    fn source_len(g: &Geometry) -> (usize, usize) {
        (g.mesh.vertices.len(), g.splats.as_ref().map_or(0, |s| s.len()))
    }

    fn new(device: &wgpu::Device, queue: &wgpu::Queue, g: &Geometry) -> Self {
        let sample = PointSample::new(g);
        let mut preview = Self {
            buffer: Self::buffer(device, sample.points.len()),
            sample,
            deformers: g.deformers.clone(),
            vertices: Vec::new(),
            source_len: Self::source_len(g),
            framing: None,
        };
        preview.upload(queue);
        preview
    }

    fn buffer(device: &wgpu::Device, points: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("geometry.preview.points"),
            size: (points.max(1) * std::mem::size_of::<[f32; 7]>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Brings the preview up to date with `g`, rewriting the buffer in place when possible. The
    /// source is only sampled again when its mesh or splats change.
    fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, g: &Geometry) {
        if !self.sample.is_of(g) {
            if self.source_len != Self::source_len(g) {
                *self = Self::new(device, queue, g);
                return;
            }
            // An animated cloud: same size as before, the framing is kept.
            self.sample = PointSample::new(g);
            let size = (self.sample.points.len() * std::mem::size_of::<[f32; 7]>()) as u64;
            if self.buffer.size() < size {
                self.buffer = Self::buffer(device, self.sample.points.len());
            }
        } else if Rc::ptr_eq(&self.deformers, &g.deformers) {
            return;
        }
        self.deformers = g.deformers.clone();
        self.upload(queue);
    }

    fn upload(&mut self, queue: &wgpu::Queue) {
        self.sample.deform_into(&self.deformers, &mut self.vertices);
        if self.framing.is_none() {
            self.framing = robust_sphere(&self.vertices);
        }
        queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.vertices));
    }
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
        if let Some(particles) = g.particles.as_deref().filter(|_| !g.instances.is_empty()) {
            self.points = None;
            return self.draw_particles(ctx, g, particles, output, background);
        }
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
                stride: size_of::<crate::geometry::Instance>() as u64,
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

    /// Preview of particles, framed on their estimated bounds, in slow orbit.
    fn draw_particles(
        &mut self,
        ctx: &mut Context<'_>,
        g: &Geometry,
        particles: &ParticleCloud,
        output: &NodeTexture,
        background: [f32; 4],
    ) -> Result<(), String> {
        let mut config = Render3dConfig::new(ctx.output_format());
        config.topology = wgpu::PrimitiveTopology::PointList;
        config.bindings = vec![BindingKind::Uniform, BindingKind::Storage { read_only: true }];
        config.layouts = vec![VertexLayout {
            step: wgpu::VertexStepMode::Instance,
            stride: size_of::<crate::geometry::Instance>() as u64,
            attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
        }];
        let pipeline = ctx.pipeline_3d("geometry.preview.particles", &config, || format!("{PARTICLE_WGSL}{PARTICLES_SHADER}"))?;
        let (center, radius) = g.bounding_sphere().unwrap_or(([0.0; 3], 1.0));
        let radius = radius.max(1e-3);
        let fov = 40.0f32;
        let distance = radius / (fov.to_radians() / 2.0).sin() * 1.1;
        let mut camera = Camera::orbit(center, distance, ctx.time * 25.0, 22.0, fov, output.width as f32 / output.height.max(1) as f32);
        camera.near = (distance * 0.02).max(1e-4);
        camera.far = distance + radius * 6.0 + 1.0;
        let step = particles.count.div_ceil(PREVIEW_POINTS_MAX as u32).max(1);
        let mut uniforms: Vec<f32> = camera.view_projection().iter().flatten().copied().collect();
        uniforms.extend([step as f32, 0.0, 0.0, 0.0]);
        let instances = g.instance_buffer(ctx.device);
        let (depth, _) = self.state.depth(ctx.device, "depth", output.width, output.height);
        ctx.draw_3d(
            &pipeline,
            &Target3d { color: &output.view, depth: Some(&depth.view), background },
            &[Binding::Uniform(bytemuck::cast_slice(&uniforms)), Binding::Storage(&particles.buffer)],
            &Draw { vertices: &[instances], indices: None, vertex_count: particles.count.div_ceil(step), instance_count: g.instances.len() as u32 },
        );
        Ok(())
    }

    /// Preview of a point cloud or of splats: sampled colored points, framed on the bulk of
    /// the points of the first instance, in slow orbit.
    fn draw_points(&mut self, ctx: &mut Context<'_>, g: &Geometry, output: &NodeTexture, background: [f32; 4]) -> Result<(), String> {
        let device = ctx.device;
        match &mut self.points {
            Some(p) => p.update(device, ctx.queue, g),
            None => self.points = Some(PointsPreview::new(device, ctx.queue, g)),
        }
        let p = self.points.as_ref().expect("points preview");
        let Some((center, radius)) = p.framing else {
            ctx.clear(&output.view, background);
            return Ok(());
        };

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
                stride: size_of::<crate::geometry::Instance>() as u64,
                attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            },
        ];
        let pipeline = ctx.pipeline_3d("geometry.preview.points", &config, || POINTS_SHADER.to_string())?;

        // Framing on the bulk of the points, moved by the first instance.
        let first = g.instances.first().map_or_else(crate::render3d::identity, |i| i.matrix);
        let center = crate::geometry::transform_point(&first, center);
        let scale = (0..3).map(|c| (first[c][0].powi(2) + first[c][1].powi(2) + first[c][2].powi(2)).sqrt()).fold(0.0f32, f32::max);
        let radius = (radius * scale.max(1e-6)).max(1e-3);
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
            &Draw { vertices: &[&p.buffer, instances], indices: None, vertex_count: p.vertices.len() as u32, instance_count: g.instances.len() as u32 },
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

    use std::rc::Rc;

    use super::{PREVIEW_OPACITY_MIN, PointSample};
    use crate::deform::{BlendMode, ColorBlend, ColorDeform, ColorSource, Deformer, Measure, PointsNoise, Scatter};
    use crate::geometry::Geometry;
    use crate::points;

    fn noise(time: f32) -> Deformer {
        let noise = PointsNoise { curl: true, amplitude: 0.5, frequency: 1.3, speed: 1.0, seed: 4, axis_amount: [1.0; 3], octaves: 2 };
        Deformer::Noise { noise, time }
    }

    fn deformed(source: &Geometry, stack: &[Deformer]) -> Rc<Geometry> {
        let mut g = Geometry::with_instances(source.mesh.clone(), source.instances.clone()).with_splats(source.splats.clone());
        g.deformers = stack.to_vec().into();
        Rc::new(g)
    }

    #[test]
    fn a_still_geometry_is_not_recomputed_but_its_preview_turns_while_looked_at() {
        use crate::tests::{add_node, engine, link, param};
        use projekt_graph::{Command, ParamValue};
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, cube, t, "input");
        param(&mut g, t, "scale", ParamValue::Float(1.5));
        let r = add_node(&mut g, "texture.render3d");
        link(&mut g, t, r, "object1");
        // A mere dependency: its preview is not drawn...
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let geometry = e.geometry(t).expect("geometry").clone();
        // ...until it is looked at, even at the same instant.
        let report = e.evaluate(g.graph(), 0.0, &[r, t]).unwrap();
        assert_eq!(report.recomputed, vec![t], "{report:?}");
        assert!(preview_drawn(&e, t));
        assert!(Rc::ptr_eq(&geometry, e.geometry(t).unwrap()), "same geometry");
        let first = e.read_rgba8(t).unwrap();

        // Only a dependency of the 3D render: neither node is evaluated again as time goes on.
        for time in [0.5, 1.0] {
            let report = e.evaluate(g.graph(), time, &[r]).unwrap();
            assert!(report.reused.contains(&cube) && report.reused.contains(&t), "{report:?}");
            assert!(!report.recomputed.contains(&cube) && !report.recomputed.contains(&t), "{report:?}");
        }
        assert_eq!(e.read_rgba8(t).unwrap(), first, "preview left as it was");

        // Asked as a preview: the preview turns, the geometry stays the same value.
        let report = e.evaluate(g.graph(), 1.5, &[r, t]).unwrap();
        assert!(report.recomputed.contains(&t) && !report.recomputed.contains(&cube), "{report:?}");
        assert!(Rc::ptr_eq(&geometry, e.geometry(t).unwrap()), "same geometry");
        let turned = e.read_rgba8(t).unwrap();
        assert_ne!(turned, first, "the preview turned");
        // Same instant: nothing to redraw.
        let report = e.evaluate(g.graph(), 1.5, &[r, t]).unwrap();
        assert!(!report.recomputed.contains(&t), "{report:?}");

        // A node reading the preview texture looks at it too.
        let mix = add_node(&mut g, "texture.mix");
        g.apply(Command::Connect { from: (t, "preview".into()), to: (mix, "a".into()) }).unwrap();
        e.evaluate(g.graph(), 1.5, &[r, mix]).unwrap();
        let report = e.evaluate(g.graph(), 2.0, &[r, mix]).unwrap();
        assert!(report.recomputed.contains(&t) && !report.recomputed.contains(&cube), "{report:?}");

        // A geometry animated by time stays recomputed as a mere dependency.
        let wave = add_node(&mut g, "geometry.deform");
        link(&mut g, cube, wave, "input");
        param(&mut g, wave, "noise_amplitude", ParamValue::Float(0.2));
        param(&mut g, wave, "noise_speed", ParamValue::Float(1.0));
        link(&mut g, wave, r, "object2");
        e.evaluate(g.graph(), 2.0, &[r]).unwrap();
        let report = e.evaluate(g.graph(), 2.5, &[r]).unwrap();
        assert!(report.recomputed.contains(&wave) && report.reused.contains(&t), "{report:?}");
    }

    #[test]
    fn geometry_preview_sample_matches_the_bake() {
        use crate::deform::motion::fixtures::{cloud, splats};
        let mut source = splats(70_000, 1);
        source.mesh = cloud(130_001).mesh;
        let scatter = Deformer::Scatter(Scatter {
            amount: 0.7,
            distance: 2.0,
            mode: 0,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            turbulence: 0.3,
            turbulence_scale: 1.0,
            delay: 0.5,
            spread: 0.5,
            seed: 3,
            gravity: 1.0,
            shrink: 0.5,
            fade: 1.0,
        });
        let stops = [(0.0, [0.0, 0.0, 1.0, 1.0]), (1.0, [1.0, 0.0, 0.0, 1.0])];
        let color = Deformer::Color(ColorDeform {
            source: ColorSource::gradient(Measure::Height, &stops, (-1.0, 1.0)),
            blend: ColorBlend { mode: BlendMode::Replace, mix: 0.8, alpha: 0.7 },
            clear_view_dependent: true,
        });
        let g = deformed(&source, &[noise(0.7), scatter, color]);
        let sample = PointSample::new(&g);
        let mut out = Vec::new();
        sample.deform_into(&g.deformers, &mut out);
        assert!(!g.is_baked(), "the preview does not bake");
        let baked = g.baked();
        let vertices = g.vertex_count();
        let visible: Vec<_> = sample
            .points
            .iter()
            .map(|p| (p.index as usize, points::point(&baked, p.index as usize).unwrap()))
            .filter(|(i, b)| *i < vertices || b.color[3] >= PREVIEW_OPACITY_MIN)
            .collect();
        assert!(visible.len() < sample.points.len(), "some splats faded out");
        assert_eq!(out.len(), visible.len());
        for (v, (i, b)) in out.iter().zip(visible) {
            for k in 0..3 {
                assert!((v[k] - b.position[k]).abs() < 1e-5, "point {i}: {v:?} != {:?}", b.position);
                assert!((v[3 + k] - b.color[k]).abs() < 2e-3, "point {i}: {v:?} != {:?}", b.color);
            }
        }
    }

    #[test]
    fn geometry_preview_of_an_animated_noise_does_not_bake() {
        use crate::tests::*;
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_noise");
        link(&mut g, cube, n, "input");
        for time in [0.0, 0.5] {
            e.evaluate(g.graph(), time, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            assert!(preview_drawn(&e, n));
            assert!(e.info(n).is_some());
            let out = e.geometry(n).unwrap();
            assert_eq!(out.deformers.len(), 1);
            assert!(!out.is_baked());
        }
    }

    /// `cargo test --release -p projekt-engine --lib geometry_common::tests::geometry_preview_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "performance measurement, run by hand in release"]
    fn geometry_preview_cost_of_an_animated_noise_on_one_million_points() {
        use crate::deform::motion::fixtures::{cloud, splats};
        for (kind, source) in [("points", cloud(1_000_000)), ("splats", splats(1_000_000, 3))] {
            let sample = PointSample::new(&source);
            let mut out = Vec::new();
            let runs = 300;
            let start = std::time::Instant::now();
            for frame in 0..runs {
                let g = deformed(&source, &[noise(frame as f32 / 60.0)]);
                assert!(sample.is_of(&g));
                sample.deform_into(&g.deformers, &mut out);
                std::hint::black_box(&out);
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
            println!("preview of a noise on 1M {kind}: {ms:.3} ms per frame ({} points)", out.len());
            assert!(ms < 2.0, "{ms} ms per frame");
        }
    }
}
