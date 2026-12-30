//! Drawing of the GPU particles ([`crate::particles3d`]) in the scene pass of `texture.render3d`.
//!
//! **Quads** (points and sprites). One draw per object: six vertices per slot of the buffer, read
//! in the vertex shader (the dead ones are moved out of the image), and one instance per instance
//! of the geometry. The quad faces the camera POSITION, not its plane: a disc looks the same
//! whatever its place in the image, and the six faces of a panoramic render agree on their edges.
//! With `stretch`, the quad turns to the velocity on screen and grows a trail behind the particle.
//!
//! Three variants: `Opaque` (points with alpha blending: depth written, alpha by dithering, drawn
//! before the splats), `Additive` and `Alpha` (blended without depth writes, after the splats, in
//! slot order). A sorted `Alpha` draw first lists the living particles of every copy by distance
//! to the camera (the radix sort of the splats), then draws that list indirectly.
//!
//! The quads are unlit and cast no shadow. Of the material they take the color, the emission
//! and their textures (stretched over each quad) and, in Points mode, the size in pixels, the
//! roundness and the attenuation; its WGSL shader is ignored, with a warning on the node.
//!
//! **Meshes** ([`Swarm`]). With a mesh, the object pipeline itself draws it once per particle:
//! its vertex shader reads the particle of the instance and places the mesh on it, the rest
//! (materials, lights, shadows, environment, fog) is that of any object.

use std::rc::Rc;

use super::{Render3dConfig, SCENE_WGSL, with_emission};
use crate::bindings::{Binding, BindingKind};
use crate::compute::ComputePipeline;
use crate::geometry::{Geometry, Instance};
use crate::material::{Material, RenderMode};
use crate::particles3d::{PARTICLE_WGSL, ParticleCloud, copy_records};
use crate::pass_cache::SlotList;
use crate::render3d::{Camera, Draw, Render3dPipeline, VertexLayout};
use crate::splat_render::PairSorter;
use crate::Context;

/// Most particles (times the copies of the geometry) that are sorted.
pub(super) const MAX_SORTED: u32 = 1 << 20;
/// Most triangles of the meshes of the particles of one object (particles x instances of the
/// mesh x instances of the object x triangles). Beyond, only one particle out of n is drawn.
pub(super) const MAX_MESH_TRIANGLES: u64 = 20_000_000;

/// The gradient texture read at the share `t` of the life.
const GRADIENT_WGSL: &str = r#"
fn projekt_gradient(gradient: texture_2d<f32>, at: sampler, t: f32) -> vec4<f32> {
    let half_texel = 0.5 / f32(textureDimensions(gradient).x);
    return textureSampleLevel(gradient, at, vec2<f32>(clamp(t, half_texel, 1.0 - half_texel), 0.5), 0.0);
}
"#;

const DRAW_WGSL: &str = r#"
struct Look {
    // Color of the material, its alpha included.
    color: vec4<f32>,
    // rgb: emission, w: intensity
    emission: vec4<f32>,
    // x: color texture, y: emission texture, z: fade in, w: fade out
    options: vec4<f32>,
    // x: size at the end of the life, y: diameter in pixels (0: the size of each particle),
    // z: attenuation of the size in pixels, w: 1 if round
    size: vec4<f32>,
    // xyz: up direction of the camera, w: softness (0: hard edge)
    up: vec4<f32>,
    // Tints at birth and at the end of the life.
    tint_start: vec4<f32>,
    tint_end: vec4<f32>,
    // x: size at birth, y: trail in seconds of travel, z: 1 with a gradient, w: 1 with a sprite
    life: vec4<f32>,
    // x: slots of a copy in the sorted list
    order: vec4<f32>,
};
@group(0) @binding(1) var<uniform> look: Look;
@group(0) @binding(2) var<storage, read> particles: array<Particle>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;
@group(0) @binding(4) var emission_tex: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;
@group(0) @binding(6) var gradient_tex: texture_2d<f32>;
@group(0) @binding(7) var sprite_tex: texture_2d<f32>;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Share of the light lost in the fog.
    @location(2) @interpolate(flat) haze: f32,
    // Length of the trail, in radii.
    @location(3) @interpolate(flat) tail: f32,
    @location(4) uv: vec2<f32>,
};
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

// Corner `k` of the quad of the particle of `slot`, seen through the copy `m` of color `c`.
fn place(slot: u32, m: mat4x4<f32>, c: vec4<f32>, k: u32) -> S {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    // Out of the image: dead particles.
    var o = S(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec2<f32>(0.0), vec4<f32>(0.0), 0.0, 0.0, vec2<f32>(0.0));
    let p = particles[slot];
    if p.age >= p.life {
        return o;
    }
    let t = p.age / p.life;
    let wp = (m * vec4<f32>(p.position, 1.0)).xyz;
    let to_eye = scene.camera.xyz - wp;
    let dist = max(length(to_eye), 1e-6);
    // World size of a pixel at the depth of the particle (`scene.up` holds the tangent of half
    // the field of view).
    let depth = max((scene.vp * vec4<f32>(wp, 1.0)).w, scene.viewport.z);
    let pixel = 2.0 * depth * length(scene.up.xyz) / scene.viewport.y;
    let volume = abs(dot(m[0].xyz, cross(m[1].xyz, m[2].xyz)));
    var radius = 0.5 * p.size * pow(volume, 1.0 / 3.0) * mix(look.life.x, look.size.x, t);
    if look.size.y > 0.0 {
        radius = 0.5 * look.size.y / (1.0 + look.size.z * dist) * pixel;
    }
    var alpha = clamp((1.0 - t) / max(look.options.w, 1e-4), 0.0, 1.0);
    // Without fade in, a particle is visible from the instant of its birth.
    if look.options.z > 0.0 {
        alpha = alpha * clamp(t / look.options.z, 0.0, 1.0);
    }
    // Smaller than a pixel: drawn at that size, and fainter when blended, so that the far
    // particles neither flicker nor get brighter than they are.
    let smallest = MIN_RADIUS * pixel;
    if radius < smallest {
        if BLENDED {
            alpha = alpha * (radius * radius) / (smallest * smallest);
        }
        // A size of zero is invisible.
        radius = select(smallest, 0.0, radius <= 0.0);
    }

    let d = to_eye / dist;
    var side = cross(look.up.xyz, d);
    if dot(side, side) < 1e-6 {
        side = cross(vec3<f32>(0.31, 0.17, 0.94), d);
    }
    side = normalize(side);
    var trail = 0.0;
    if look.life.y > 0.0 && radius > 0.0 {
        let velocity = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz) * p.velocity;
        let across = velocity - d * dot(velocity, d);
        let speed = length(across);
        if speed > 1e-6 {
            side = across / speed;
            trail = speed * look.life.y;
        }
    }
    let corner = corners[k];
    var offset = (side * corner.x + cross(d, side) * corner.y) * radius;
    o.corner = corner;
    if trail > 0.0 {
        o.tail = trail / radius;
        if corner.x < 0.0 {
            offset = offset - side * trail;
            o.corner.x = corner.x - o.tail;
        }
    }
    o.pos = scene.vp * vec4<f32>(wp + offset, 1.0);
    o.uv = vec2<f32>(0.5 + 0.5 * corner.x, 0.5 - 0.5 * corner.y);
    var tint = look.tint_start + (look.tint_end - look.tint_start) * t;
    if look.life.z > 0.5 {
        tint = tint * projekt_gradient(gradient_tex, smp, t);
    }
    let own = particle_color(p) * c * look.color * tint;
    o.color = vec4<f32>(own.rgb * look.emission.w, clamp(own.a * alpha, 0.0, 1.0));
    o.haze = 1.0 - exp(-scene.fog.w * dist);
    return o;
}

@fragment
fn fs(i: S) -> Output {
    // A disc, or a capsule along the trail.
    let r = length(vec2<f32>(i.corner.x - clamp(i.corner.x, -i.tail, 0.0), i.corner.y));
    if look.size.w > 0.5 && r > 1.0 { discard; }
    let uv = i.uv;
    var color = i.color;
    if look.options.x > 0.5 {
        color = color * textureSampleLevel(color_tex, smp, uv, 0.0);
    }
    var emission = look.emission.rgb;
    if look.options.y > 0.5 {
        emission = emission * textureSampleLevel(emission_tex, smp, uv, 0.0).rgb;
    }
    if look.life.w > 0.5 {
        let texel = textureSampleLevel(sprite_tex, smp, uv, 0.0);
        color = color * texel;
        emission = emission * texel.rgb;
    }
    var alpha = clamp(color.a, 0.0, 1.0);
    if look.up.w > 0.0 {
        alpha = alpha * (1.0 - smoothstep(1.0 - look.up.w, 1.0, r));
    }
    var o: Output;
    /*BLENDING*/
    return o;
}
"#;

/// Entry point of the quads in slot order: one instance per instance of the geometry.
const SLOTS_WGSL: &str = r#"
@vertex
fn vs(
    @location(0) m0: vec4<f32>,
    @location(1) m1: vec4<f32>,
    @location(2) m2: vec4<f32>,
    @location(3) m3: vec4<f32>,
    @location(4) c: vec4<f32>,
    @builtin(vertex_index) vi: u32,
) -> S {
    return place(vi / 6u, mat4x4<f32>(m0, m1, m2, m3), c, vi % 6u);
}
"#;

/// Entry point of the sorted quads: the list holds `copy * slots + slot`.
const SORTED_WGSL: &str = r#"
struct ParticleCopy { m: mat4x4<f32>, color: vec4<f32> };
@group(0) @binding(8) var<storage, read> copies: array<ParticleCopy>;
@group(0) @binding(9) var<storage, read> pairs: array<u32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> S {
    let item = pairs[2u * (vi / 6u) + 1u];
    let slots = u32(look.order.x);
    let copy = copies[item / slots];
    return place(item % slots, copy.m, copy.color, vi % 6u);
}
"#;

/// Lists the living particles of every copy with their distance to the camera as a key, the
/// farthest first.
const KEYS_WGSL: &str = r#"
struct Keys {
    eye: vec4<f32>,
    // x: slots of a copy, y: slots of all the copies
    counts: vec4<u32>,
};
@group(0) @binding(0) var<uniform> u: Keys;
@group(0) @binding(1) var<storage, read> particles: array<Particle>;
struct ParticleCopy { m: mat4x4<f32>, color: vec4<f32> };
@group(0) @binding(2) var<storage, read> copies: array<ParticleCopy>;
@group(0) @binding(3) var<storage, read_write> pairs: array<u32>;
@group(0) @binding(4) var<storage, read_write> counter: array<atomic<u32>>;

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i >= u.counts.y { return; }
    let p = particles[i % u.counts.x];
    if p.age >= p.life { return; }
    let wp = (copies[i / u.counts.x].m * vec4<f32>(p.position, 1.0)).xyz;
    let k = atomicAdd(&counter[0], 1u);
    pairs[2u * k] = 0xffffffffu - bitcast<u32>(distance(u.eye.xyz, wp));
    pairs[2u * k + 1u] = i;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    Opaque,
    Additive,
    Alpha,
}

impl Variant {
    /// Final color, and value of the second target.
    fn blending(self) -> (&'static str, &'static str) {
        match self {
            // Same dithering as the points of a point cloud.
            Variant::Opaque => (
                r#"
    let dither = fract(52.9829189 * fract(dot(i.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    if alpha < 0.999 && alpha <= dither { discard; }
    o.color = vec4<f32>(mix(color.rgb + emission, scene.fog.rgb, i.haze), 1.0);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * (1.0 - i.haze), 1.0);",
            ),
            Variant::Additive => (
                r#"
    alpha = alpha * (1.0 - i.haze);
    o.color = vec4<f32>((color.rgb + emission) * alpha, alpha);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * alpha, alpha);",
            ),
            Variant::Alpha => (
                r#"
    o.color = vec4<f32>(mix(color.rgb + emission, scene.fog.rgb, i.haze) * alpha, alpha);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * (1.0 - i.haze) * alpha, alpha);",
            ),
        }
    }
}

fn source(variant: Variant, halo: bool, sorted: bool) -> String {
    let (color, emission) = variant.blending();
    let blended = variant != Variant::Opaque;
    let entry = if sorted { SORTED_WGSL } else { SLOTS_WGSL };
    let source = format!("{SCENE_WGSL}{PARTICLE_WGSL}{GRADIENT_WGSL}{DRAW_WGSL}{entry}")
        .replace("/*BLENDING*/", color)
        .replace("MIN_RADIUS", if blended { "0.75" } else { "0.5" })
        .replace("BLENDED", if blended { "true" } else { "false" });
    with_emission(&source, halo, emission)
}

/// Sort buffers of the sorted draws, one per draw, kept between frames.
#[derive(Default)]
pub(super) struct Sorts(Vec<OrderBuffers>);

impl Sorts {
    /// Bytes of the sort buffers and of the copies of the geometry, for every draw.
    pub(super) fn bytes(&self) -> u64 {
        self.0.iter().map(|b| b.sorter.bytes() + b.copies.size()).sum()
    }
}

struct OrderBuffers {
    sorter: PairSorter,
    /// Matrices and colors of the copies of the geometry.
    copies: wgpu::Buffer,
}

/// What a sorted draw reads.
struct Sorted {
    pairs: wgpu::Buffer,
    /// Draw arguments at byte 16.
    counter: wgpu::Buffer,
    copies: wgpu::Buffer,
}

impl Sorts {
    /// Encodes the sort of `cloud` seen from `eye` with the buffers number `index`.
    fn encode(&mut self, ctx: &mut Context<'_>, index: usize, cloud: &ParticleCloud, instances: &[Instance], eye: [f32; 3]) -> Result<Sorted, String> {
        let items = cloud.count * instances.len() as u32;
        // The buffers follow the capacity, so that a filling cloud does not reallocate them.
        let room = (u64::from(cloud.capacity) * instances.len() as u64).min(u64::from(MAX_SORTED)) as u32;
        let records = copy_records(instances);
        let bytes: &[u8] = bytemuck::cast_slice(&records);
        let copies = || {
            ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.particles.sorted_copies"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        if self.0.len() <= index {
            let buffers = OrderBuffers { sorter: PairSorter::new(ctx.device, room)?, copies: copies() };
            self.0.push(buffers);
        }
        let buffers = &mut self.0[index];
        buffers.sorter.reserve(ctx.device, room);
        if buffers.copies.size() < bytes.len() as u64 {
            buffers.copies = copies();
        }
        ctx.queue.write_buffer(&buffers.copies, 0, bytes);
        ctx.queue.write_buffer(buffers.sorter.counter(), 0, bytemuck::cast_slice(&[0u32; 8]));
        let read = BindingKind::Storage { read_only: true };
        let write = BindingKind::Storage { read_only: false };
        let keys: Rc<ComputePipeline> = ctx.compute_pipeline(
            "particles3d.sort_keys",
            "main",
            &[BindingKind::Uniform, read, read, write, write],
            || format!("{PARTICLE_WGSL}{KEYS_WGSL}"),
        )?;
        let uniforms = [eye[0].to_bits(), eye[1].to_bits(), eye[2].to_bits(), 0, cloud.count, items, 0, 0];
        ctx.compute(
            &keys,
            &[
                Binding::Uniform(bytemuck::cast_slice(&uniforms)),
                Binding::Storage(&cloud.buffer),
                Binding::Storage(&buffers.copies),
                Binding::Storage(buffers.sorter.pairs()),
                Binding::Storage(buffers.sorter.counter()),
            ],
            [items.div_ceil(256), 1, 1],
        );
        buffers.sorter.order(ctx.resources.passes.node(ctx.node), ctx.device, ctx.queue, ctx.encoder);
        Ok(Sorted { pairs: buffers.sorter.pairs().clone(), counter: buffers.sorter.counter().clone(), copies: buffers.copies.clone() })
    }
}

/// The quads of the particles of one object of the scene.
pub(super) struct ParticleDraw {
    geometry: Rc<Geometry>,
    cloud: Rc<ParticleCloud>,
    pipeline: Rc<Render3dPipeline>,
    look: [f32; 36],
    color_tex: wgpu::TextureView,
    emission_tex: wgpu::TextureView,
    gradient_tex: wgpu::TextureView,
    sprite_tex: wgpu::TextureView,
    sorted: Option<Sorted>,
    /// Drawn before the splats, with the meshes.
    pub opaque: bool,
}

/// Prepares the draws of the quads of `objects`, and encodes their sorts. `base` gives the
/// format, the samples, the second target and the depth comparison of the pass. The flag says
/// that a cloud asked to be sorted and is too large for it.
pub(super) fn prepare(
    ctx: &mut Context<'_>,
    sorts: &mut Sorts,
    objects: &[Rc<Geometry>],
    base: &Render3dConfig,
    camera: &Camera,
) -> Result<(Vec<ParticleDraw>, bool), String> {
    let default_material = Material::default();
    let mut draws = Vec::new();
    let (mut sorted_draws, mut too_large) = (0, false);
    for g in objects {
        let Some(cloud) = g.particles.as_ref().filter(|p| p.count > 0 && p.maps.mesh.is_none() && !g.instances.is_empty()) else { continue };
        let s = &cloud.style;
        let m = g.material.as_deref().unwrap_or(&default_material);
        let variant = match (s.additive, s.sprite) {
            (true, _) => Variant::Additive,
            (false, true) => Variant::Alpha,
            (false, false) => Variant::Opaque,
        };
        let opaque = variant == Variant::Opaque;
        let mut sorted = None;
        if s.sorted && variant == Variant::Alpha {
            let room = u64::from(MAX_SORTED).min(crate::splat_render::capacity(ctx.device));
            if u64::from(cloud.count) * g.instances.len() as u64 <= room {
                sorted = Some(sorts.encode(ctx, sorted_draws, cloud, &g.instances, camera.position)?);
                sorted_draws += 1;
            } else {
                too_large = true;
            }
        }
        let mut config = Render3dConfig::new(base.format);
        config.samples = base.samples;
        config.second_target = base.second_target;
        config.comparison = base.comparison;
        config.depth_write = opaque;
        config.additive = variant == Variant::Additive;
        config.alpha_over = config.additive;
        config.premultiplied = variant == Variant::Alpha;
        config.bindings = vec![
            BindingKind::Uniform,
            BindingKind::Uniform,
            BindingKind::Storage { read_only: true },
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::Sampler,
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
        ];
        let is_sorted = sorted.is_some();
        if is_sorted {
            config.bindings.extend([BindingKind::Storage { read_only: true }; 2]);
        } else {
            config.layouts = vec![VertexLayout {
                step: wgpu::VertexStepMode::Instance,
                stride: size_of::<Instance>() as u64,
                attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            }];
        }
        let key = format!("render3d.particles.{variant:?}.{}.{}.{:?}.{is_sorted}", base.samples, base.second_target, base.comparison);
        let pipeline = ctx.pipeline_3d(&key, &config, || source(variant, base.second_target, is_sorted))?;
        let points = m.mode == RenderMode::Points;
        let textured = cloud.maps.sprite.is_some();
        let [a, b] = [s.color_start, s.color_end];
        draws.push(ParticleDraw {
            geometry: g.clone(),
            cloud: cloud.clone(),
            pipeline,
            look: [
                m.color[0], m.color[1], m.color[2], m.color[3],
                m.emission[0], m.emission[1], m.emission[2], s.intensity,
                f32::from(m.color_texture.is_some()), f32::from(m.emission_texture.is_some()), s.fade_in, s.fade_out,
                s.size_end,
                if points { m.point_size.max(1.0) } else { 0.0 },
                m.point_attenuation.max(0.0),
                f32::from(!textured && (!points || m.point_round)),
                camera.up[0], camera.up[1], camera.up[2],
                if s.sprite && !points && !textured { s.softness } else { 0.0 },
                a[0], a[1], a[2], a[3],
                b[0], b[1], b[2], b[3],
                s.size_start, s.stretch, f32::from(cloud.maps.gradient.is_some()), f32::from(textured),
                cloud.count as f32, 0.0, 0.0, 0.0,
            ],
            color_tex: m.color_texture.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            emission_tex: m.emission_texture.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            gradient_tex: cloud.maps.gradient.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            sprite_tex: cloud.maps.sprite.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            sorted,
            opaque,
        });
    }
    sorts.0.truncate(sorted_draws);
    Ok((draws, too_large))
}

impl ParticleDraw {
    pub(super) fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        slots: &mut SlotList,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
    ) {
        let mut bindings = vec![
            Binding::UniformBuffer(scene),
            Binding::Uniform(bytemuck::cast_slice(&self.look)),
            Binding::Storage(&self.cloud.buffer),
            Binding::Texture(&self.color_tex),
            Binding::Texture(&self.emission_tex),
            Binding::Sampler(sampler),
            Binding::Texture(&self.gradient_tex),
            Binding::Texture(&self.sprite_tex),
        ];
        if let Some(sorted) = &self.sorted {
            bindings.extend([Binding::Storage(&sorted.copies), Binding::Storage(&sorted.pairs)]);
            let binding = self.pipeline.bind(slots, device, queue, &bindings);
            self.pipeline.draw_indirect_bound(pass, &binding, &sorted.counter, 16);
            return;
        }
        let binding = self.pipeline.bind(slots, device, queue, &bindings);
        let draw = Draw {
            vertices: &[self.geometry.instance_buffer(device)],
            indices: None,
            vertex_count: self.cloud.count * 6,
            instance_count: self.geometry.instances.len() as u32,
        };
        self.pipeline.draw_bound(pass, &binding, &draw);
    }

    /// Most particles this draw can show.
    pub(super) fn capacity(&self) -> usize {
        self.cloud.capacity as usize * self.geometry.instances.len()
    }
}

// ---------------------------------------------------------------------------------------------
// One mesh per particle

/// Bindings the mesh variant adds after those of the object pipeline.
const MESH_BINDINGS: [BindingKind; 4] = [
    BindingKind::Uniform,
    BindingKind::Storage { read_only: true },
    BindingKind::Storage { read_only: true },
    BindingKind::FilterableTexture,
];

/// Declarations of the mesh variant of the object module, bound from `first`.
pub(super) fn mesh_declarations(first: usize) -> String {
    format!(
        r#"{PARTICLE_WGSL}{GRADIENT_WGSL}
struct ProjektSwarm {{
    tint_start: vec4<f32>,
    tint_end: vec4<f32>,
    // x: size at birth, y: at the end, z: fade in, w: fade out
    age: vec4<f32>,
    // x: intensity, y: 1 if turned to the velocity, z: 1 with a gradient
    options: vec4<f32>,
    // x: instances of the mesh, y: one particle drawn every `y` slots
    counts: vec4<u32>,
}};
struct ProjektCopy {{ m: mat4x4<f32>, color: vec4<f32> }};
@group(0) @binding({first}) var<uniform> projekt_swarm: ProjektSwarm;
@group(0) @binding({}) var<storage, read> projekt_particles: array<Particle>;
@group(0) @binding({}) var<storage, read> projekt_copies: array<ProjektCopy>;
@group(0) @binding({}) var projekt_gradient_tex: texture_2d<f32>;

// Rotation that takes +Y to the direction of `v` (none for a null velocity).
fn projekt_heading(v: vec3<f32>) -> mat3x3<f32> {{
    let length2 = dot(v, v);
    var y = vec3<f32>(0.0, 1.0, 0.0);
    if length2 > 1e-12 {{
        y = v / sqrt(length2);
    }}
    let x = normalize(cross(y, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, -1.0, 0.0), abs(y.z) > 0.99)));
    return mat3x3<f32>(x, y, cross(x, y));
}}
"#,
        first + 1,
        first + 2,
        first + 3,
    )
}

/// Moves the vertex `p` (normal `normal`, color `vc`) of the mesh onto the particle of the
/// instance.
pub(super) const MESH_PLACE_WGSL: &str = r#"
    let projekt_copy = projekt_copies[instance % projekt_swarm.counts.x];
    let projekt_p = projekt_particles[(instance / projekt_swarm.counts.x) * projekt_swarm.counts.y];
    let projekt_t = clamp(projekt_p.age / max(projekt_p.life, 1e-6), 0.0, 1.0);
    {
        var turn = mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
        if projekt_swarm.options.y > 0.5 {
            turn = projekt_heading(projekt_p.velocity);
        }
        let size = projekt_p.size * mix(projekt_swarm.age.x, projekt_swarm.age.y, projekt_t);
        let a = projekt_copy.m[0].xyz;
        let b = projekt_copy.m[1].xyz;
        let c = projekt_copy.m[2].xyz;
        normal = turn * (normal.x * cross(b, c) + normal.y * cross(c, a) + normal.z * cross(a, b));
        p = projekt_p.position + turn * ((projekt_copy.m * vec4<f32>(p, 1.0)).xyz * size);
        var tint = projekt_swarm.tint_start + (projekt_swarm.tint_end - projekt_swarm.tint_start) * projekt_t;
        if projekt_swarm.options.z > 0.5 {
            tint = tint * projekt_gradient(projekt_gradient_tex, smp, projekt_t);
        }
        var fade = clamp((1.0 - projekt_t) / max(projekt_swarm.age.w, 1e-4), 0.0, 1.0);
        if projekt_swarm.age.z > 0.0 {
            fade = fade * clamp(projekt_t / projekt_swarm.age.z, 0.0, 1.0);
        }
        // The alpha of the color of the particle is meant for blended quads: not used here.
        let own = particle_color(projekt_p).rgb * tint.rgb * projekt_copy.color.rgb * projekt_swarm.options.x;
        vc = vec4<f32>(vc.rgb * own, fade * tint.a * projekt_copy.color.a);
    }
"#;

/// The material shaders see the particle: `instance_index` is its birth number, `instance_time`
/// its age in seconds and `instance_value` the share of its life. Dead ones are not drawn.
pub(super) const MESH_VS_POST: &str = r#"
    o.instance = projekt_p.id;
    o.instance_data = vec2<f32>(projekt_p.age, projekt_t);
    if projekt_p.age >= projekt_p.life {
        o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
"#;

/// Fading by dithering, as the opaque points.
pub(super) const MESH_FS_PRE: &str = r#"
    let dither = fract(52.9829189 * fract(dot(i.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    if i.c.a < 0.999 && i.c.a <= dither { discard; }
"#;

/// The mesh of the particles of `g`, if it has one and living particles to put it on.
pub(super) fn mesh_of(g: &Rc<Geometry>) -> Option<&Rc<Geometry>> {
    let cloud = g.particles.as_ref().filter(|p| p.count > 0)?;
    cloud.maps.mesh.as_ref().map(|m| &m.geometry)
}

/// The mesh variant of an object pipeline configuration: the matrices of the object come with a
/// zero stride, so that all the particles of a draw share one of them.
pub(super) fn mesh_config(base: &Render3dConfig) -> Render3dConfig {
    let mut config = base.clone();
    config.layouts[1].stride = 0;
    config.bindings.extend(MESH_BINDINGS);
    config
}

/// The particles that carry the mesh of one object draw.
pub(super) struct Swarm {
    /// The geometry drawn for each particle.
    pub mesh: Rc<Geometry>,
    /// Instances of one draw call: drawn particles times instances of the mesh.
    pub instance_count: u32,
    /// One particle drawn every `step` slots.
    pub step: u32,
    /// Most particles this draw can show.
    pub capacity: usize,
    /// How far the mesh reaches from the particle, in world units.
    pub reach: f32,
    uniforms: [u32; 20],
    particles: wgpu::Buffer,
    copies: wgpu::Buffer,
    gradient: wgpu::TextureView,
}

/// The swarm of the particles of `object`; `mesh` is their mesh as drawn (deformers applied).
pub(super) fn swarm(ctx: &Context<'_>, object: &Geometry, mesh: &Rc<Geometry>) -> Option<Swarm> {
    let cloud = object.particles.as_ref()?;
    let source = cloud.maps.mesh.as_ref()?;
    let s = &cloud.style;
    let inner = mesh.instances.len() as u64;
    let outer = object.instances.len() as u64;
    let triangles = mesh.mesh.triangle_count() as u64 * inner * outer;
    let step = (u64::from(cloud.capacity) * triangles).div_ceil(MAX_MESH_TRIANGLES).clamp(1, u64::from(u32::MAX)) as u32;
    let scale = object
        .instances
        .iter()
        .take(4096)
        .flat_map(|i| i.matrix[..3].iter())
        .fold(0.0f32, |a, c| a.max((c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()));
    let [a, b] = [s.color_start, s.color_end];
    let floats = [
        a[0], a[1], a[2], a[3],
        b[0], b[1], b[2], b[3],
        s.size_start, s.size_end, s.fade_in, s.fade_out,
        s.intensity, f32::from(s.oriented), f32::from(cloud.maps.gradient.is_some()), 0.0,
    ];
    let mut uniforms = [0u32; 20];
    for (u, v) in uniforms.iter_mut().zip(floats) {
        *u = v.to_bits();
    }
    uniforms[16] = inner as u32;
    uniforms[17] = step;
    Some(Swarm {
        mesh: mesh.clone(),
        instance_count: cloud.count.div_ceil(step) * inner as u32,
        step,
        capacity: cloud.capacity.div_ceil(step) as usize * outer as usize,
        reach: source.radius * cloud.size * s.size_start.max(s.size_end) * scale,
        uniforms,
        particles: cloud.buffer.clone(),
        copies: source.copies.clone(),
        gradient: cloud.maps.gradient.clone().unwrap_or_else(|| ctx.view_or_empty("")),
    })
}

impl Swarm {
    /// In the order of [`MESH_BINDINGS`].
    pub(super) fn bindings(&self) -> [Binding<'_>; 4] {
        [
            Binding::Uniform(bytemuck::cast_slice(&self.uniforms)),
            Binding::Storage(&self.particles),
            Binding::Storage(&self.copies),
            Binding::Texture(&self.gradient),
        ]
    }
}
