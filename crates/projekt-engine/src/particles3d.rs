//! 3D particles simulated on the GPU, carried by a [`Geometry`] (see [`Geometry::particles`]).
//!
//! **Data.** A [`ParticleCloud`] is a storage buffer of `Particle` records ([`PARTICLE_WGSL`]) that
//! never comes back to the CPU. The simulation writes it in place on every frame: the cloud value
//! (an `Rc`) is new for each state, the buffer is the same, always in its last state.
//!
//! **Births.** The buffer is a ring: the CPU counts the births (`rate` times the elapsed time, in
//! `f64`, plus the bursts) and gives each step the range of slots to fill. Every particle is thus
//! known by its birth number, from which its random numbers are drawn: the count and the draws are
//! the same at any frame rate and from one run to the next, without any counter on the GPU. A
//! full ring recycles its oldest particles.
//!
//! **Steps.** The elapsed time is cut into steps of at most [`MAX_STEP`] seconds, [`MAX_STEPS`] at
//! most: a very long frame gets longer steps rather than losing time. Drag and constant
//! accelerations are integrated exactly, so their trajectories do not depend on the cut, and a
//! particle born inside a step is moved by the part of the step it has lived.
//!
//! **Extension.** Forces and collisions plug in through [`Extension`]; those of the nodes are in
//! [`forces`]. See docs/dev/td/particules-3d.md, which also describes the seams of the rendering.

use std::rc::Rc;

use crate::bindings::{Binding, BindingKind};
use crate::geometry::{Geometry, Mesh};
use crate::points;
use crate::render3d::Mat4;
use crate::splats::SplatCloud;
use crate::{ComputePipeline, Context};

pub(crate) mod forces;

/// Largest capacity of a cloud.
pub const MAX_PARTICLES: u32 = 1_000_000;
/// Most particles (capacity times copies) that `geometry.instances` accepts to repeat.
pub const MAX_COPIED_PARTICLES: usize = 8_000_000;
/// Size of a `Particle` record.
pub const PARTICLE_BYTES: u64 = 48;
/// Size of the birth position of a particle, kept in a buffer of its own.
const ORIGIN_BYTES: u64 = 16;
/// Usual length of a step, in seconds.
const MAX_STEP: f64 = 1.0 / 60.0;
/// Steps of one evaluation at most.
const MAX_STEPS: u32 = 8;
/// Workgroup size of the simulation.
const GROUP: u32 = 256;
/// Largest birth rate, in particles per second (the maximum of the `rate` parameter).
const MAX_RATE: f32 = 2_000_000.0;

/// Birth rate usable by the simulation: finite and within `0..=MAX_RATE`. A NaN gives no births,
/// an infinite rate the largest one, so that no value stops the births for good.
pub(crate) fn birth_rate(rate: f32) -> f32 {
    if rate.is_nan() { 0.0 } else { rate.clamp(0.0, MAX_RATE) }
}

/// Continuous births of a step of `dt` seconds at `rate` per second. `pending` is the part of a
/// birth not yet due, kept from step to step. The tolerance absorbs the rounding of the times
/// (`f32` seconds). The count saturates instead of overflowing.
fn due_births(pending: &mut f64, rate: f64, dt: f64) -> u32 {
    *pending += rate * dt;
    let due = (*pending + 1e-3).floor();
    *pending -= due;
    due as u32
}

/// Copies of an emitter at most.
const MAX_EMITTER_INSTANCES: usize = 65_536;

/// The record of a particle, shared by the simulation and the renderers.
pub(crate) const PARTICLE_WGSL: &str = r#"
struct Particle {
    // In the local space of the geometry (its instances place the cloud).
    position: vec3<f32>,
    age: f32,
    velocity: vec3<f32>,
    // Lifetime in seconds. The particle is dead when `age >= life` (a zeroed slot is dead).
    life: f32,
    // Linear RGBA in half floats, see `particle_color`.
    color: vec2<u32>,
    // Diameter at birth.
    size: f32,
    // Birth number.
    id: u32,
};
fn particle_color(p: Particle) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(p.color.x), unpack2x16float(p.color.y));
}
"#;

/// Random numbers and noise, shared by the simulation and the custom forces.
pub(crate) const NOISE_WGSL: &str = r#"
fn pcg(x: u32) -> u32 {
    let state = x * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// Curl of a noise vector potential: the sum over the lattice corners of `gradient of the weight x
// random vector`, exact and free of divergence.
fn curl(q: vec3<f32>, seed: u32) -> vec3<f32> {
    let cell = floor(q);
    let f = q - cell;
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let dw = 30.0 * f * f * (f - 1.0) * (f - 1.0);
    let base = vec3<i32>(cell);
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 8; k = k + 1) {
        let c = vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
        let n = bitcast<vec3<u32>>(base + c);
        let h = pcg(n.x ^ pcg(n.y ^ pcg(n.z ^ seed)));
        let v = vec3<f32>(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 511.5 - 1.0;
        let t = vec3<f32>(c);
        let s = mix(1.0 - w, w, t);
        let ds = mix(-dw, dw, t);
        sum = sum + cross(vec3<f32>(ds.x * s.y * s.z, s.x * ds.y * s.z, s.x * s.y * ds.z), v);
    }
    return sum;
}
"#;

/// How the particles of a cloud are drawn (see `texture.render3d`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleStyle {
    /// Soft round sprites, blended; otherwise hard discs.
    pub sprite: bool,
    /// Additive blending; otherwise alpha (opaque dithered discs for the points).
    pub additive: bool,
    /// Multiplies the color.
    pub intensity: f32,
    /// Diameter at the end of the life, relative to the one at birth.
    pub size_end: f32,
    /// Shares of the life spent appearing and disappearing.
    pub fade_in: f32,
    pub fade_out: f32,
    /// Share of the radius of a sprite over which it fades to transparent.
    pub softness: f32,
    /// Tints at birth and at the end of the life, on top of the color of the particle.
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    /// Diameter at birth, relative to the one of the particle.
    pub size_start: f32,
    /// Length of the trail behind a quad, in seconds of travel; zero for none.
    pub stretch: f32,
    /// The mesh of a particle turns its +Y axis to the velocity.
    pub oriented: bool,
    /// Alpha blended quads drawn back to front.
    pub sorted: bool,
}

/// The connected inputs that change how the particles are drawn.
#[derive(Default, Clone)]
pub struct ParticleMaps {
    /// Read from left (birth) to right (end of life), multiplies the color.
    pub gradient: Option<wgpu::TextureView>,
    /// Texture of the quads, in place of the soft disc.
    pub sprite: Option<wgpu::TextureView>,
    /// Draws a mesh per particle instead of a quad.
    pub mesh: Option<ParticleMesh>,
}

/// The mesh of each particle.
#[derive(Clone)]
pub struct ParticleMesh {
    pub geometry: Rc<Geometry>,
    /// Matrix and color of each instance of the geometry (storage).
    pub(crate) copies: wgpu::Buffer,
    /// Distance from the origin to the farthest point of the geometry.
    pub(crate) radius: f32,
}

/// Contents of the `copies` buffer of [`ParticleMesh`] and of the sorted quads: matrix and
/// color of each instance.
pub(crate) fn copy_records(instances: &[crate::geometry::Instance]) -> Vec<f32> {
    let mut data: Vec<f32> = Vec::with_capacity(instances.len().max(1) * 20);
    for i in instances {
        data.extend(i.matrix.iter().flatten());
        data.extend(i.color);
    }
    // A binding cannot be empty.
    data.resize(data.len().max(20), 0.0);
    data
}

/// Particles of a [`Geometry`]: a GPU buffer that is never read back.
pub struct ParticleCloud {
    /// `Particle` records (storage), rewritten in place by the simulation.
    pub buffer: wgpu::Buffer,
    /// Most particles alive at once.
    pub capacity: u32,
    /// The living particles are all in the slots `0..count` (dead ones too).
    pub count: u32,
    pub style: ParticleStyle,
    pub maps: ParticleMaps,
    /// Largest diameter of a particle at its birth.
    pub(crate) size: f32,
    /// Estimate of the box the particles stay in, for the framing: their positions are only
    /// known by the GPU.
    pub bounds: ([f32; 3], [f32; 3]),
}

impl std::fmt::Debug for ParticleCloud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ParticleCloud({} of {})", self.count, self.capacity)
    }
}

/// Code added to a simulation step: the seam of the forces and of the collisions.
pub(crate) struct Extension<'a> {
    /// Identifies `wgsl` in the pipeline cache.
    pub key: &'a str,
    /// Must define `external_acceleration` and `resolve_collisions` (see [`NO_EXTENSION`]).
    pub wgsl: &'a str,
    /// User code, which defines `custom_force`; empty without any. Its loops are bounded, and it
    /// has a pipeline of its own.
    pub custom: &'a str,
    /// Read only storage buffers, bound from [`EXTENSION_BINDING`] in this order (3 at most).
    pub buffers: &'a [&'a wgpu::Buffer],
    /// Textures, bound after the buffers.
    pub textures: &'a [wgpu::TextureView],
}

/// First binding (group 0) of the resources of an [`Extension`].
pub(crate) const EXTENSION_BINDING: u32 = 7;

/// No force nor collision beyond those of the node.
pub(crate) const NO_EXTENSION: Extension<'static> = Extension {
    key: "",
    wgsl: r#"
// Acceleration of the step, constant over it: `base` (gravity and noise) and the added forces.
// The step moves the particle by `velocity * c1 + acceleration * c2`, and adds
// `acceleration * c1` to its velocity.
fn external_acceleration(p: Particle, birth: vec3<f32>, base: vec3<f32>, now: f32, step: f32, c1: f32, c2: f32) -> vec3<f32> { return base; }
// Called once the particle has moved from `before`: may change its position and velocity.
fn resolve_collisions(p: ptr<function, Particle>, before: Particle, step: f32) {}
"#,
    custom: "",
    buffers: &[],
    textures: &[],
};

const SIMULATION_WGSL: &str = r#"
struct Step {
    dt: f32,
    time: f32,
    capacity: u32,
    seed: u32,
    // Slots `cursor..cursor + births` (modulo the capacity) are born in this step.
    cursor: u32,
    births: u32,
    first_id: u32,
    // Births left out because the step has more of them than the capacity.
    skipped: u32,
    // The first `continuous` births are spread over the step, the others happen at its end.
    continuous: u32,
    // Births due since the last one (0 to 1), and seconds between two births.
    lead: f32,
    interval: f32,
    // Part of the frame before this step, and part of the frame per second.
    frame_start: f32,
    frame_rate: f32,
    // 0 point, 1 sphere, 2 box, 3 disc, 4 triangles, 5 points.
    emitter: u32,
    emitter_count: u32,
    instance_count: u32,
    fill: u32,
    textured: u32,
    life: f32,
    life_random: f32,
    direction: vec3<f32>,
    speed: f32,
    speed_random: f32,
    normal_speed: f32,
    // Cosine of the half angle of the cone.
    spread: f32,
    size: f32,
    color: vec4<f32>,
    // rgb and alpha of the material of the emitter.
    tint: vec4<f32>,
    gravity: vec3<f32>,
    drag: f32,
    noise_strength: f32,
    noise_scale: f32,
    noise_speed: f32,
    size_random: f32,
    inherit: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
};
@group(0) @binding(0) var<uniform> u: Step;
@group(0) @binding(1) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(2) var<storage, read> emitter: array<vec4<u32>>;
// Eight words of four floats per copy of the emitter: rows of its matrix now, rows of its matrix
// at the previous frame, color, (cumulated weight, 0, 0, 0).
@group(0) @binding(3) var<storage, read> copies: array<vec4<f32>>;
@group(0) @binding(4) var emitter_tex: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;
// Birth position of each particle.
@group(0) @binding(6) var<storage, read_write> origins: array<vec4<f32>>;

// The `k`-th random number of a particle, in [0, 1).
fn draw(base: u32, k: u32) -> f32 {
    return f32(pcg(base + k * 2654435761u) >> 8u) / 16777216.0;
}

// Ages and moves a particle by `dt` seconds.
fn advance(p: ptr<function, Particle>, birth: vec3<f32>, dt: f32) {
    (*p).age = (*p).age + dt;
    if (*p).age >= (*p).life {
        (*p).life = 0.0;
        return;
    }
    let before = *p;
    var a = u.gravity;
    if u.noise_strength != 0.0 {
        a = a + curl(before.position * u.noise_scale + vec3<f32>(0.31, 0.77, 0.55) * (u.time * u.noise_speed), u.seed) * u.noise_strength;
    }
    // Exact solution of v' = a - drag v; the series avoid the cancellations of a weak drag.
    let x = u.drag * dt;
    var c1 = dt * (1.0 - x * (0.5 - x * (1.0 / 6.0 - x / 24.0)));
    var c2 = dt * dt * (0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0 - x / 120.0)));
    if x > 0.05 {
        c1 = (1.0 - exp(-x)) / u.drag;
        c2 = (dt - c1) / u.drag;
    }
    a = external_acceleration(before, birth, a, u.time, dt, c1, c2);
    (*p).position = before.position + before.velocity * c1 + a * c2;
    (*p).velocity = before.velocity * exp(-x) + a * c1;
    resolve_collisions(p, before, dt);
}

fn copy_weight(k: u32) -> f32 { return copies[k * 8u + 7u].x; }
fn triangle_weight(k: u32) -> f32 { return bitcast<f32>(emitter[k * 6u].w); }

struct Source { position: vec3<f32>, normal: vec3<f32>, color: vec4<f32> };

fn sphere_direction(a: f32, b: f32) -> vec3<f32> {
    let z = 1.0 - 2.0 * a;
    let r = sqrt(max(1.0 - z * z, 0.0));
    return vec3<f32>(r * cos(b * 6.2831853), z, r * sin(b * 6.2831853));
}

fn unpack_color(c: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(c.x), unpack2x16float(c.y));
}

// A random point of the emitter, `instant` being the part of the frame already elapsed.
fn emit(base: u32, instant: f32) -> Source {
    // The copy of the emitter, drawn by weight.
    var copy = 0u;
    if u.instance_count > 1u {
        let target_weight = draw(base, 0u);
        var hi = u.instance_count - 1u;
        while copy < hi {
            let mid = (copy + hi) / 2u;
            if copy_weight(mid) <= target_weight { copy = mid + 1u; } else { hi = mid; }
        }
    }
    let r0 = mix(copies[copy * 8u + 3u], copies[copy * 8u], instant);
    let r1 = mix(copies[copy * 8u + 4u], copies[copy * 8u + 1u], instant);
    let r2 = mix(copies[copy * 8u + 5u], copies[copy * 8u + 2u], instant);
    let columns = mat3x3<f32>(vec3<f32>(r0.x, r1.x, r2.x), vec3<f32>(r0.y, r1.y, r2.y), vec3<f32>(r0.z, r1.z, r2.z));

    let a = draw(base, 1u);
    let b = draw(base, 2u);
    let c = draw(base, 3u);
    var p = vec3<f32>(0.0);
    var n = sphere_direction(a, b);
    var color = vec4<f32>(1.0);
    var uv = vec2<f32>(0.0);
    switch u.emitter {
        case 0u: {}
        case 1u: {
            p = n * select(0.5, 0.5 * pow(c, 1.0 / 3.0), u.fill == 1u);
        }
        case 2u: {
            p = vec3<f32>(a, b, c) - 0.5;
            n = vec3<f32>(0.0, 1.0, 0.0);
            // The face the point belongs to (or is the closest to), drawn by area.
            let size = vec3<f32>(length(columns[0]), length(columns[1]), length(columns[2]));
            let areas = size.yzx * size.zxy;
            let pick = draw(base, 4u) * (areas.x + areas.y + areas.z);
            let axis = select(select(2, 1, pick < areas.x + areas.y), 0, pick < areas.x);
            let side = sign(p[axis] + 1e-9);
            n = vec3<f32>(0.0);
            n[axis] = side;
            if u.fill == 0u { p[axis] = 0.5 * side; }
        }
        case 3u: {
            let r = select(0.5, 0.5 * sqrt(a), u.fill == 1u);
            p = vec3<f32>(r * cos(b * 6.2831853), 0.0, r * sin(b * 6.2831853));
            n = vec3<f32>(0.0, 1.0, 0.0);
        }
        case 4u: {
            var t = 0u;
            var hi = u.emitter_count - 1u;
            while t < hi {
                let mid = (t + hi) / 2u;
                if triangle_weight(mid) <= a { t = mid + 1u; } else { hi = mid; }
            }
            let e0 = emitter[t * 6u];
            let e1 = emitter[t * 6u + 1u];
            let e2 = emitter[t * 6u + 2u];
            let e3 = emitter[t * 6u + 3u];
            let e4 = emitter[t * 6u + 4u];
            let e5 = emitter[t * 6u + 5u];
            // Uniform barycentric coordinates.
            let r = sqrt(b);
            let k = vec3<f32>(1.0 - r, r * (1.0 - c), r * c);
            let pa = bitcast<vec3<f32>>(e0.xyz);
            let pb = bitcast<vec3<f32>>(e1.xyz);
            let pc = bitcast<vec3<f32>>(e2.xyz);
            p = pa * k.x + pb * k.y + pc * k.z;
            n = cross(pb - pa, pc - pa);
            color = unpack_color(e4.xy) * k.x + unpack_color(e4.zw) * k.y + unpack_color(e5.xy) * k.z;
            uv = vec2<f32>(bitcast<f32>(e1.w), bitcast<f32>(e2.w)) * k.x + bitcast<vec2<f32>>(e3.xy) * k.y + bitcast<vec2<f32>>(e3.zw) * k.z;
        }
        default: {
            let t = min(u32(a * f32(u.emitter_count)), u.emitter_count - 1u);
            p = bitcast<vec3<f32>>(emitter[t * 3u].xyz);
            let own = bitcast<vec3<f32>>(emitter[t * 3u + 1u].xyz);
            // A point without normal goes any way.
            n = select(sphere_direction(b, c), own, dot(own, own) > 1e-12);
            let e2 = emitter[t * 3u + 2u];
            color = unpack_color(e2.xy);
            uv = bitcast<vec2<f32>>(e2.zw);
        }
    }
    if u.textured == 1u {
        color = color * textureSampleLevel(emitter_tex, smp, uv, 0.0);
    }
    var out: Source;
    out.position = vec3<f32>(dot(r0, vec4<f32>(p, 1.0)), dot(r1, vec4<f32>(p, 1.0)), dot(r2, vec4<f32>(p, 1.0)));
    // Cofactors, with the sign of the determinant: right for non uniform scales and mirrors.
    let nn = (cross(columns[1], columns[2]) * n.x + cross(columns[2], columns[0]) * n.y + cross(columns[0], columns[1]) * n.z)
        * sign(dot(columns[0], cross(columns[1], columns[2])));
    out.normal = select(n, nn / sqrt(max(dot(nn, nn), 1e-30)), dot(nn, nn) > 1e-20);
    out.color = color * u.tint * copies[copy * 8u + 6u];
    return out;
}

// The birth `k` of this step (the left out ones included), in the slot `i`.
fn spawn(k: u32, id: u32, i: u32) -> Particle {
    let base = pcg(id ^ pcg(u.seed));
    var lived = 0.0;
    if k < u.continuous {
        lived = clamp((u.lead + f32(u.continuous - 1u - k)) * u.interval, 0.0, u.dt);
    }
    let source = emit(base, clamp(u.frame_start + (u.dt - lived) * u.frame_rate, 0.0, 1.0));

    // Uniform direction in the cone.
    let z = mix(1.0, u.spread, draw(base, 5u));
    let r = sqrt(max(1.0 - z * z, 0.0));
    let angle = draw(base, 6u) * 6.2831853;
    let d = u.direction;
    let side = normalize(select(cross(d, vec3<f32>(0.0, 1.0, 0.0)), vec3<f32>(1.0, 0.0, 0.0), abs(d.y) > 0.999));
    let up = cross(side, d);
    let direction = d * z + (side * cos(angle) + up * sin(angle)) * r;

    var p: Particle;
    p.position = source.position;
    origins[i] = vec4<f32>(source.position, 0.0);
    p.velocity = (direction * u.speed + source.normal * u.normal_speed) * (1.0 - u.speed_random * draw(base, 7u));
    p.age = 0.0;
    p.life = max(u.life * (1.0 - u.life_random * draw(base, 8u)), 0.001);
    let color = clamp(u.color * mix(vec4<f32>(1.0), source.color, u.inherit), vec4<f32>(0.0), vec4<f32>(1000.0));
    p.color = vec2<u32>(pack2x16float(color.rg), pack2x16float(color.ba));
    p.size = u.size * (1.0 - u.size_random * draw(base, 9u));
    p.id = id;
    if lived > 0.0 {
        advance(&p, source.position, lived);
    }
    return p;
}

@compute @workgroup_size(256)
fn simulate(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i >= u.capacity { return; }
    let offset = (i + u.capacity - u.cursor) % u.capacity;
    if offset < u.births {
        particles[i] = spawn(offset + u.skipped, u.first_id + offset, i);
        return;
    }
    var p = particles[i];
    if p.age >= p.life { return; }
    advance(&p, origins[i].xyz, u.dt);
    particles[i] = p;
}
"#;

/// `Step` of [`SIMULATION_WGSL`].
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Step {
    dt: f32,
    time: f32,
    capacity: u32,
    seed: u32,
    cursor: u32,
    births: u32,
    first_id: u32,
    skipped: u32,
    continuous: u32,
    lead: f32,
    interval: f32,
    frame_start: f32,
    frame_rate: f32,
    emitter: u32,
    emitter_count: u32,
    instance_count: u32,
    fill: u32,
    textured: u32,
    life: f32,
    life_random: f32,
    direction: [f32; 3],
    speed: f32,
    speed_random: f32,
    normal_speed: f32,
    spread: f32,
    size: f32,
    color: [f32; 4],
    tint: [f32; 4],
    gravity: [f32; 3],
    drag: f32,
    noise_strength: f32,
    noise_scale: f32,
    noise_speed: f32,
    size_random: f32,
    inherit: f32,
    pad: [f32; 3],
}

/// Emission shapes that need no input geometry, one unit wide (their matrix gives the size).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Point,
    Sphere,
    Box,
    Disc,
}

/// Settings of a simulation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub capacity: u32,
    /// Births per second.
    pub rate: f32,
    pub life: f32,
    /// Share of the life (speed, size) drawn at random, removed from it.
    pub life_random: f32,
    pub seed: u32,
    /// Unit vector.
    pub direction: [f32; 3],
    /// Half angle of the cone around `direction`, in degrees (180: every direction).
    pub spread: f32,
    pub speed: f32,
    pub speed_random: f32,
    /// Speed along the normal of the emitter.
    pub normal_speed: f32,
    pub gravity: [f32; 3],
    pub drag: f32,
    pub noise_strength: f32,
    pub noise_scale: f32,
    pub noise_speed: f32,
    pub color: [f32; 4],
    /// Share of the color taken from the emitter.
    pub inherit: f32,
    pub size: f32,
    pub size_random: f32,
}

impl Settings {
    /// Box around the points of `emitter` once emitted: an estimate for the framing.
    fn bounds(&self, emitter: ([f32; 3], [f32; 3])) -> ([f32; 3], [f32; 3]) {
        let (mut lo, mut hi) = emitter;
        let cos = self.spread.to_radians().cos();
        let sin = if self.spread > 90.0 { 1.0 } else { self.spread.to_radians().sin() };
        for k in 0..=4 {
            let t = self.life * k as f32 / 4.0;
            let x = self.drag * t;
            let (c1, c2) = if x > 1e-3 {
                let c1 = (1.0 - (-x).exp()) / self.drag;
                (c1, (t - c1) / self.drag)
            } else {
                (t, 0.5 * t * t)
            };
            let around = self.speed.abs() * sin * c1 + self.normal_speed.abs() * c1 + self.noise_strength.abs() * 0.5 * c2 + self.size;
            for a in 0..3 {
                // Mean of the cosine over the cone.
                let center = self.direction[a] * self.speed * (1.0 + cos) / 2.0 * c1 + self.gravity[a] * c2;
                lo[a] = lo[a].min(emitter.0[a] + center - around);
                hi[a] = hi[a].max(emitter.1[a] + center + around);
            }
        }
        (lo, hi)
    }
}

// ---------------------------------------------------------------------------------------------
// Emitter

const COPY_FLOATS: usize = 32;

/// What the particles are born on, uploaded when it changes.
#[derive(Default)]
pub(crate) struct Emitter {
    /// Source of `records` (kept alive so that `Rc::ptr_eq` is reliable) and emission mode.
    #[allow(clippy::type_complexity)]
    source: Option<(Rc<Mesh>, Option<Rc<SplatCloud>>, bool)>,
    records: Option<wgpu::Buffer>,
    copies: Option<wgpu::Buffer>,
    copy_bytes: Vec<f32>,
    /// Rows of the matrices of the last simulated frame.
    previous: Vec<[f32; 12]>,
    kind: u32,
    count: u32,
    instance_count: u32,
    fill: bool,
    tint: [f32; 4],
    texture: Option<wgpu::TextureView>,
    bounds: ([f32; 3], [f32; 3]),
}

fn rows(m: &Mat4) -> [f32; 12] {
    std::array::from_fn(|i| m[i % 4][i / 4])
}

fn pack_color(c: [f32; 4]) -> [u32; 2] {
    let half = |v: f32| u32::from(crate::splat_render::f32_to_f16(if v.is_finite() { v.clamp(0.0, 1000.0) } else { 0.0 }));
    [half(c[0]) | half(c[1]) << 16, half(c[2]) | half(c[3]) << 16]
}

/// Records of the triangles of `mesh`, 24 words each: the three positions with, in the fourth
/// component, the cumulated area then the `uv` of the first corner; the `uv` of the two others;
/// the colors. `None` if the area is zero.
fn triangle_records(mesh: &Mesh) -> Option<Vec<[u32; 24]>> {
    let corners = |t: &[u32; 3]| t.map(|i| mesh.vertices[i as usize]);
    let area = |t: &[u32; 3]| {
        let [a, b, c] = corners(t).map(|v| v.position.map(f64::from));
        let (e, f): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        let area = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if area.is_finite() { area } else { 0.0 }
    };
    let triangles = mesh.indices.as_chunks::<3>().0;
    let total: f64 = triangles.iter().map(area).sum();
    if total <= 0.0 {
        return None;
    }
    let mut sum = 0.0;
    let records = triangles.iter().map(|t| {
        sum += area(t);
        let [a, b, c] = corners(t);
        let f = f32::to_bits;
        let [ca, cb, cc] = t.map(|i| pack_color(mesh.color(i as usize)));
        [
            f(a.position[0]), f(a.position[1]), f(a.position[2]), f((sum / total) as f32),
            f(b.position[0]), f(b.position[1]), f(b.position[2]), f(a.uv[0]),
            f(c.position[0]), f(c.position[1]), f(c.position[2]), f(a.uv[1]),
            f(b.uv[0]), f(b.uv[1]), f(c.uv[0]), f(c.uv[1]),
            ca[0], ca[1], cb[0], cb[1],
            cc[0], cc[1], 0, 0,
        ]
    });
    Some(records.collect())
}

/// Records of the points of `g` (vertices then splat centers), 12 words each: position, normal,
/// color and `uv`. One point every n is kept beyond `max`.
fn point_records(g: &Geometry, max: usize) -> Vec<[u32; 12]> {
    let total = g.vertex_count() + g.splat_count();
    let f = f32::to_bits;
    (0..total)
        .step_by(total.div_ceil(max.max(1)).max(1))
        .filter_map(|i| {
            let p = points::point(g, i)?;
            let v = g.mesh.vertices.get(i).copied().unwrap_or_default();
            let c = pack_color(p.color);
            let q = p.position;
            Some([f(q[0]), f(q[1]), f(q[2]), 0, f(v.normal[0]), f(v.normal[1]), f(v.normal[2]), 0, c[0], c[1], f(v.uv[0]), f(v.uv[1])])
        })
        .collect()
}

fn storage(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

impl Emitter {
    /// Emits from a simple shape placed and sized by `matrix`.
    pub(crate) fn set_shape(&mut self, ctx: &Context<'_>, shape: Shape, fill: bool, matrix: &Mat4) {
        if self.source.take().is_some() || self.records.is_none() {
            self.records = Some(storage(ctx.device, "projekt.particles.emitter", &[0; 96]));
        }
        self.kind = match shape {
            Shape::Point => 0,
            Shape::Sphere => 1,
            Shape::Box => 2,
            Shape::Disc => 3,
        };
        self.count = 1;
        self.fill = fill;
        self.tint = [1.0; 4];
        self.texture = None;
        let half: [f32; 3] = match shape {
            Shape::Point => [0.0; 3],
            Shape::Disc => [0.5, 0.0, 0.5],
            _ => [0.5; 3],
        };
        let reach: [f32; 3] = std::array::from_fn(|k| (0..3).map(|c| (matrix[c][k] * half[c]).abs()).sum());
        self.bounds = (std::array::from_fn(|k| matrix[3][k] - reach[k]), std::array::from_fn(|k| matrix[3][k] + reach[k]));
        self.set_copies(ctx, &[(rows(matrix), [1.0; 4], 1.0)]);
    }

    /// Emits from the surface of `g` (its points if it has no triangle), or from its vertices.
    pub(crate) fn set_geometry(&mut self, ctx: &Context<'_>, g: &Geometry, vertices: bool) -> Result<(), String> {
        let empty = || projekt_i18n::t!("engine.particles3d.empty_emitter");
        if g.instances.is_empty() || g.vertex_count() + g.splat_count() == 0 {
            return Err(empty());
        }
        if g.instance_count() > MAX_EMITTER_INSTANCES {
            return Err(projekt_i18n::t!("engine.particles3d.too_many_copies", count = g.instance_count(), max = MAX_EMITTER_INSTANCES));
        }
        let same = self.source.as_ref().is_some_and(|(mesh, splats, mode)| {
            let same_splats = match (splats, &g.splats) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            Rc::ptr_eq(mesh, &g.mesh) && same_splats && *mode == vertices
        });
        if !same {
            self.source = None;
            let limits = ctx.device.limits();
            let max_bytes = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) as usize;
            let upload = |bytes: &[u8]| Some(storage(ctx.device, "projekt.particles.emitter", bytes));
            if vertices || g.mesh.triangle_count() == 0 {
                let records = point_records(g, max_bytes / 48);
                self.records = upload(bytemuck::cast_slice(&records));
                (self.kind, self.count) = (5, records.len() as u32);
            } else {
                let max = max_bytes / 96;
                if g.mesh.triangle_count() > max {
                    return Err(projekt_i18n::t!("engine.particles3d.too_many_triangles", count = g.mesh.triangle_count(), max = max));
                }
                let records = triangle_records(&g.mesh).ok_or_else(empty)?;
                self.records = upload(bytemuck::cast_slice(&records));
                (self.kind, self.count) = (4, records.len() as u32);
            }
            self.source = Some((g.mesh.clone(), g.splats.clone(), vertices));
        }
        let material = g.material.as_deref();
        self.tint = material.map_or([1.0; 4], |m| m.color);
        self.texture = material.and_then(|m| m.color_texture.clone()).or_else(|| g.mesh.texture_view(ctx.device, ctx.queue).cloned());
        let (center, radius) = g.bounding_sphere().unwrap_or_default();
        self.bounds = (center.map(|c| c - radius), center.map(|c| c + radius));
        let copies: Vec<_> = g
            .instances
            .iter()
            .map(|i| {
                // Share of the births: the area for a surface (exact for uniform scales).
                let weight = if self.kind == 4 { crate::geometry::determinant3(&i.matrix).abs().powf(2.0 / 3.0) } else { 1.0 };
                (rows(&i.matrix), i.color, weight)
            })
            .collect();
        self.set_copies(ctx, &copies);
        Ok(())
    }

    /// Copies of the emitter: rows of the matrix, color and weight.
    fn set_copies(&mut self, ctx: &Context<'_>, copies: &[([f32; 12], [f32; 4], f32)]) {
        if self.previous.len() != copies.len() {
            self.previous = copies.iter().map(|c| c.0).collect();
        }
        let weight = |w: f32| if w.is_finite() { f64::from(w) } else { 0.0 };
        let total: f64 = copies.iter().map(|c| weight(c.2)).sum();
        let mut sum = 0.0;
        let mut data = Vec::with_capacity(copies.len() * COPY_FLOATS);
        for (i, ((now, color, w), before)) in copies.iter().zip(&self.previous).enumerate() {
            sum += weight(*w);
            data.extend(now);
            data.extend(before);
            data.extend(color);
            // Flat copies only: all alike.
            let share = if total > 0.0 { sum / total } else { (i + 1) as f64 / copies.len() as f64 };
            data.extend([share as f32, 0.0, 0.0, 0.0]);
        }
        self.instance_count = copies.len() as u32;
        if data == self.copy_bytes {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(&data);
        match &self.copies {
            Some(b) if b.size() == bytes.len() as u64 => ctx.queue.write_buffer(b, 0, bytes),
            _ => self.copies = Some(storage(ctx.device, "projekt.particles.copies", bytes)),
        }
        self.copy_bytes = data;
    }

    /// The frame is simulated: the next one starts from the current matrices.
    fn frame_done(&mut self) {
        self.previous = self.copy_bytes.as_chunks::<COPY_FLOATS>().0.iter().map(|c| std::array::from_fn(|k| c[k])).collect();
    }

    fn bytes(&self) -> u64 {
        [&self.records, &self.copies].into_iter().flatten().map(|b| b.size()).sum()
    }
}

// ---------------------------------------------------------------------------------------------
// Simulation

/// State of a simulation: the buffer, and what the CPU knows of it.
#[derive(Default)]
pub(crate) struct Simulation {
    /// Power of two number of slots, at least `capacity`.
    buffer: Option<wgpu::Buffer>,
    /// Birth position of each slot.
    origins: Option<wgpu::Buffer>,
    capacity: u32,
    /// Next slot to fill.
    cursor: u32,
    /// Slots filled since the start.
    used: u32,
    next_id: u32,
    /// Part of a birth due (0 to 1).
    pending: f64,
    /// Simulated seconds since the start.
    clock: f64,
    /// Instant after which every particle is dead.
    alive_until: f64,
    pub(crate) emitter: Emitter,
    /// Pipeline of the current user code ([`Extension::custom`]) and that code.
    custom: Option<(String, Result<Rc<ComputePipeline>, String>)>,
}

impl Simulation {
    /// Back to the state before the first birth.
    pub(crate) fn restart(&mut self) {
        (self.cursor, self.used, self.next_id) = (0, 0, 0);
        (self.pending, self.clock, self.alive_until) = (0.0, 0.0, 0.0);
        self.emitter.previous.clear();
    }

    /// Gives the ring `capacity` slots, keeping the particles that fit.
    fn resize(&mut self, ctx: &mut Context<'_>, capacity: u32) {
        let capacity = capacity.clamp(1, MAX_PARTICLES);
        let slots = u64::from(capacity.next_power_of_two().max(GROUP));
        if self.buffer.as_ref().is_none_or(|b| b.size() != slots * PARTICLE_BYTES) {
            let kept = u64::from(self.used.min(capacity));
            for (buffer, bytes, label) in
                [(&mut self.buffer, PARTICLE_BYTES, "projekt.particles"), (&mut self.origins, ORIGIN_BYTES, "projekt.particles.origins")]
            {
                let new = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: slots * bytes,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                if let Some(old) = buffer
                    && kept > 0
                {
                    ctx.encoder.copy_buffer_to_buffer(old, 0, &new, 0, kept * bytes);
                }
                *buffer = Some(new);
            }
        }
        if self.capacity != capacity {
            self.used = self.used.min(capacity);
            // A larger ring fills its new slots first.
            self.cursor = self.used % capacity;
            self.capacity = capacity;
        }
    }

    /// Pipeline of a step with `extension`. The one of a user code is compiled when that code
    /// changes; if it cannot be (each code was checked alone by its node), the other forces go on
    /// without it, see [`Simulation::warning`].
    fn pipeline(&mut self, ctx: &mut Context<'_>, extension: &Extension<'_>, types: &[BindingKind]) -> Result<Rc<ComputePipeline>, String> {
        let engine_code = |custom: &str| format!("{custom}{PARTICLE_WGSL}{NOISE_WGSL}{}{SIMULATION_WGSL}", extension.wgsl);
        if extension.custom.is_empty() {
            self.custom = None;
        } else {
            if self.custom.as_ref().is_none_or(|(code, _)| code != extension.custom) {
                let source = engine_code(extension.custom);
                let user = extension.custom.len();
                let built = ComputePipeline::compile_guarded_prefix(ctx.device, "particles3d.custom", &source, "simulate", types, MAX_STEPS, user);
                self.custom = Some((extension.custom.to_string(), built.map(Rc::new)));
            }
            if let Some((_, Ok(pipeline))) = &self.custom {
                return Ok(pipeline.clone());
            }
        }
        let key = format!("particles3d.simulation.{}", extension.key);
        ctx.compute_pipeline(&key, "simulate", types, || engine_code(forces::NO_CUSTOM))
    }

    /// What is wrong with the user code of the last step.
    pub(crate) fn warning(&self) -> Option<String> {
        match &self.custom.as_ref()?.1 {
            Ok(pipeline) => pipeline.loop_warning(),
            Err(e) => Some(projekt_i18n::t!("engine.particles3d.custom_ignored", e = e)),
        }
    }

    /// Simulates the time elapsed since the last evaluation, with `burst` more births at its end.
    pub(crate) fn advance(&mut self, ctx: &mut Context<'_>, s: &Settings, burst: u32, extension: &Extension<'_>) -> Result<(), String> {
        self.resize(ctx, s.capacity);
        // Finite (a `f32` at most), so that the births of the frame stay finite.
        let elapsed = f64::from(ctx.dt.max(0.0)).min(f64::from(f32::MAX));
        let steps = if elapsed > 0.0 { ((elapsed / MAX_STEP - 0.01).ceil() as u32).clamp(1, MAX_STEPS) } else { u32::from(burst > 0) };
        if steps == 0 {
            return Ok(());
        }
        let mut types = vec![
            BindingKind::Uniform,
            BindingKind::Storage { read_only: false },
            BindingKind::Storage { read_only: true },
            BindingKind::Storage { read_only: true },
            BindingKind::FilterableTexture,
            BindingKind::Sampler,
            BindingKind::Storage { read_only: false },
        ];
        debug_assert_eq!(types.len() as u32, EXTENSION_BINDING);
        types.extend(extension.buffers.iter().map(|_| BindingKind::Storage { read_only: true }));
        types.extend(extension.textures.iter().map(|_| BindingKind::FilterableTexture));
        let pipeline = self.pipeline(ctx, extension, &types)?;

        let e = &self.emitter;
        let buffer = self.buffer.as_ref().expect("particle buffer");
        let origins = self.origins.as_ref().expect("origin buffer");
        let (records, copies) = (e.records.as_ref().expect("emitter"), e.copies.as_ref().expect("emitter copies"));
        let texture = e.texture.clone().unwrap_or_else(|| ctx.view_or_empty(""));
        let sampler = ctx.sampler().clone();
        let dt = elapsed / f64::from(steps);
        let rate = f64::from(birth_rate(s.rate));
        let mut step = Step {
            dt: dt as f32,
            time: 0.0,
            capacity: self.capacity,
            seed: s.seed,
            cursor: 0,
            births: 0,
            first_id: 0,
            skipped: 0,
            continuous: 0,
            lead: 0.0,
            interval: if rate > 0.0 { (1.0 / rate) as f32 } else { 0.0 },
            frame_start: 0.0,
            frame_rate: if elapsed > 0.0 { (1.0 / elapsed) as f32 } else { 0.0 },
            emitter: e.kind,
            emitter_count: e.count,
            instance_count: e.instance_count,
            fill: u32::from(e.fill),
            textured: u32::from(e.texture.is_some()),
            life: s.life,
            life_random: s.life_random,
            direction: s.direction,
            speed: s.speed,
            speed_random: s.speed_random,
            normal_speed: s.normal_speed,
            spread: s.spread.to_radians().cos(),
            size: s.size,
            color: s.color,
            tint: e.tint,
            gravity: s.gravity,
            drag: s.drag,
            noise_strength: s.noise_strength,
            noise_scale: s.noise_scale,
            noise_speed: s.noise_speed,
            size_random: s.size_random,
            inherit: s.inherit,
            pad: [0.0; 3],
        };
        for k in 0..steps {
            let continuous = due_births(&mut self.pending, rate, dt);
            let total = continuous.saturating_add(if k + 1 == steps { burst } else { 0 });
            let start = self.clock;
            self.clock += dt;
            if total == 0 && self.used == 0 {
                continue;
            }
            step.skipped = total.saturating_sub(self.capacity);
            step.births = total - step.skipped;
            step.first_id = self.next_id.wrapping_add(step.skipped);
            step.cursor = self.cursor;
            step.continuous = continuous;
            step.lead = self.pending.max(0.0) as f32;
            step.time = start as f32;
            // An instantaneous step (burst while the time stands still) is the end of the frame.
            step.frame_start = if elapsed > 0.0 { k as f32 / steps as f32 } else { 1.0 };
            self.next_id = self.next_id.wrapping_add(total);
            self.used = self.used.max((self.cursor + step.births).min(self.capacity));
            self.cursor = (self.cursor + step.births) % self.capacity;
            if total > 0 {
                self.alive_until = self.alive_until.max(self.clock + f64::from(s.life));
            }
            let mut bindings = vec![
                Binding::Uniform(bytemuck::bytes_of(&step)),
                Binding::Storage(buffer),
                Binding::Storage(records),
                Binding::Storage(copies),
                Binding::Texture(&texture),
                Binding::Sampler(&sampler),
                Binding::Storage(origins),
            ];
            bindings.extend(extension.buffers.iter().map(|b| Binding::Storage(b)));
            bindings.extend(extension.textures.iter().map(Binding::Texture));
            ctx.compute(&pipeline, &bindings, [self.used.div_ceil(GROUP), 1, 1]);
        }
        // Everything is dead (with a margin for the rounding of the ages): nothing left to
        // simulate nor to draw.
        if self.clock > self.alive_until + 0.1 {
            (self.used, self.cursor) = (0, 0);
        }
        self.emitter.frame_done();
        Ok(())
    }

    /// The current state, as the value of a geometry.
    pub(crate) fn cloud(&self, s: &Settings, style: ParticleStyle, maps: ParticleMaps) -> Option<ParticleCloud> {
        Some(ParticleCloud {
            buffer: self.buffer.clone()?,
            capacity: self.capacity,
            count: self.used,
            style,
            maps,
            size: s.size,
            bounds: s.bounds(self.emitter.bounds),
        })
    }

    pub(crate) fn bytes(&self) -> u64 {
        [&self.buffer, &self.origins].into_iter().flatten().map(|b| b.size()).sum::<u64>() + self.emitter.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_finite_and_within_the_range_of_the_parameter() {
        assert_eq!(birth_rate(f32::NAN), 0.0);
        assert_eq!(birth_rate(f32::INFINITY), MAX_RATE);
        assert_eq!(birth_rate(f32::NEG_INFINITY), 0.0);
        assert_eq!(birth_rate(-5.0), 0.0);
        assert_eq!(birth_rate(100.0), 100.0);
    }

    /// An infinite rate, then a normal one: the births go on, and `pending` stays a finite fraction.
    #[test]
    fn an_infinite_rate_does_not_stop_the_births() {
        let dt = 1.0 / 60.0;
        let mut pending = 0.0;
        for rate in [f32::INFINITY, f32::NAN, 1e30] {
            for _ in 0..2 {
                due_births(&mut pending, f64::from(birth_rate(rate)), dt);
                assert!(pending.is_finite() && pending.abs() < 1.0, "{pending}");
            }
        }
        let births: u64 = (0..60).map(|_| u64::from(due_births(&mut pending, f64::from(birth_rate(100.0)), dt))).sum();
        assert!((99..=101).contains(&births), "{births} births in one second at 100 per second");
    }

    #[test]
    fn the_count_of_births_saturates_instead_of_overflowing() {
        let mut pending = 0.0;
        assert_eq!(due_births(&mut pending, 1e30, 1.0), u32::MAX);
        assert!(pending.is_finite());
    }
}
