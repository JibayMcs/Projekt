//! GPU side of the deformer stack ([`crate::deform`]): the WGSL port of
//! [`Deformer::apply_point`] and the packing of a stack into a storage buffer.
//!
//! # Binding contract
//!
//! [`DEFORM_WGSL`] is a WGSL snippet to paste into a shader (vertex or compute). It declares
//! the stack buffer with placeholders for its group and binding:
//!
//! ```wgsl
//! @group(DEFORM_GROUP) @binding(DEFORM_BINDING) var<storage, read> deformers: array<u32>;
//! ```
//!
//! The renderer substitutes them with [`deform_wgsl`] (or replaces [`GROUP_PLACEHOLDER`] and
//! [`BINDING_PLACEHOLDER`] itself), binds a read-only storage buffer filled with [`pack`] there,
//! and calls, for each point:
//!
//! ```wgsl
//! let d = deform_point(index, position, color);
//! // d.position, d.color, d.scale (splat scale factor), d.opacity (alpha factor)
//! ```
//!
//! `index` is the index of the point among all the points of the geometry (mesh vertices first,
//! then splats, see [`crate::points`]), `position` is in the local space of the mesh and `color`
//! is the linear RGBA color of the point (for a splat: its view-independent color and its
//! opacity). The result:
//!
//! - `position`, `color`: as [`Deformer::apply_point`] leaves them. `color.a` already holds
//!   every alpha change (scatter fade, color alpha).
//! - `scale`: factor of the scale of a splat (scatter shrink), 1 when nothing shrinks it.
//! - `opacity`: product of the factors applied to the alpha (`color.a == input alpha * opacity`
//!   up to the rounding), for a renderer that keeps the splat opacity apart from the color.
//!
//! All the names of the snippet start with `deform` (`deformers`, `deform_point`,
//! `DeformedPoint`, `deform_*` helpers) so as not to clash with the host shader.
//!
//! # Buffer layout
//!
//! `[count, record 0, record 1, ...]`: one header word with the number of records, then
//! `count` records of [`RECORD_WORDS`] words each. Floats are stored with `f32::to_bits`, signed
//! integers with `i32 as u32`. The first word of a record is its kind ([`KIND_NOISE`],
//! [`KIND_SCATTER`], [`KIND_COLOR`], [`KIND_WAVE`]); the offsets of the fields are the `*_` constants below,
//! mirrored in the WGSL. Deformers that change nothing (zero amplitude, zero amount) are left
//! out. At most [`MAX_GPU_DEFORMERS`] records: a deeper stack gives [`StackTooDeep`] and the
//! renderer falls back on the CPU bake ([`crate::geometry::Geometry::baked`]).
//!
//! # Parity
//!
//! The hashes and the lattice of the value noise use only wrapping 32-bit integer operations,
//! exactly as on the CPU (see [`crate::deform`]): the random numbers are bit-identical. The
//! float parts (interpolation, trigonometry, square roots) may differ by rounding only. The
//! tests of this module run the snippet in a compute shader and compare it with the CPU bake.
//!
//! Splats: the color deformers repaint the linear degree 0 color, as [`crate::points::recolor`]
//! does. The `cleared` field tells whether a deformer that clears the view-dependent terms
//! repainted the point: then those terms are dropped, as on the CPU. Otherwise the renderer
//! adds the change of the color to the shaded color (`shaded + (deformed - original)`, in linear
//! space), while the bake shifts the sRGB coded degree 0 term. The two differ by the sRGB curve
//! on the view-dependent part: a known gap, a few percent of the pixels at most in the tests of
//! `texture_render3d`. Points that the deformers do not repaint keep their terms on both sides.

use crate::deform::{BlendMode, ColorSource, Deformer, MAX_GRADIENT_STOPS, Measure, NOISE_MAX_OCTAVES, WAVE_MIN_LENGTH, WaveShape};

/// Most records of a packed stack (deeper stacks are baked on the CPU).
pub const MAX_GPU_DEFORMERS: usize = 16;

/// Words of the header (the record count).
pub const HEADER_WORDS: usize = 1;

/// Words of one record, whatever its kind.
pub const RECORD_WORDS: usize = 57;

/// Words of the largest packed stack.
pub const MAX_PACKED_WORDS: usize = HEADER_WORDS + MAX_GPU_DEFORMERS * RECORD_WORDS;

/// Placeholders of [`DEFORM_WGSL`] for the group and the binding of the stack buffer.
pub const GROUP_PLACEHOLDER: &str = "DEFORM_GROUP";
pub const BINDING_PLACEHOLDER: &str = "DEFORM_BINDING";

/// Kinds of records (first word).
pub const KIND_NOISE: u32 = 0;
pub const KIND_SCATTER: u32 = 1;
pub const KIND_COLOR: u32 = 2;
pub const KIND_WAVE: u32 = 3;

// Noise record.
const NOISE_CURL: usize = 1;
const NOISE_AMPLITUDE: usize = 2;
const NOISE_FREQUENCY: usize = 3;
/// Time times speed.
const NOISE_TRAVEL: usize = 4;
const NOISE_SEED: usize = 5;
const NOISE_AXIS_AMOUNT: usize = 6;
const NOISE_OCTAVES: usize = 9;

// Scatter record.
const SCATTER_AMOUNT: usize = 1;
const SCATTER_DISTANCE: usize = 2;
const SCATTER_MODE: usize = 3;
const SCATTER_CENTER: usize = 4;
const SCATTER_AXIS: usize = 7;
const SCATTER_TURBULENCE: usize = 10;
const SCATTER_TURBULENCE_SCALE: usize = 11;
const SCATTER_DELAY: usize = 12;
const SCATTER_SPREAD: usize = 13;
const SCATTER_SEED: usize = 14;
const SCATTER_GRAVITY: usize = 15;
const SCATTER_SHRINK: usize = 16;
const SCATTER_FADE: usize = 17;

// Wave record.
/// 0 radial, 1 plane.
const WAVE_SHAPE: usize = 1;
/// 1 for a single ring.
const WAVE_IMPULSE: usize = 2;
const WAVE_CENTER: usize = 3;
const WAVE_AXIS: usize = 6;
/// Zero vector: automatic direction.
const WAVE_DIRECTION: usize = 9;
const WAVE_WAVELENGTH: usize = 12;
/// Phase in radians.
const WAVE_PHASE: usize = 13;
/// Speed times time.
const WAVE_TRAVEL: usize = 14;
const WAVE_AMPLITUDE: usize = 15;
const WAVE_ATTENUATION: usize = 16;
const WAVE_RING_WIDTH: usize = 17;

const _: () = assert!(WAVE_RING_WIDTH < RECORD_WORDS);

// Color record.
/// 0 solid, 1 gradient.
const COLOR_SOURCE: usize = 1;
/// 0 replace, 1 multiply, 2 add.
const COLOR_BLEND: usize = 2;
const COLOR_MIX: usize = 3;
const COLOR_ALPHA: usize = 4;
/// 0 height, 1 distance, 2 along.
const COLOR_MEASURE: usize = 5;
const COLOR_MEASURE_VECTOR: usize = 6;
const COLOR_STOP_COUNT: usize = 9;
const COLOR_RANGE: usize = 10;
const COLOR_SOLID: usize = 12;
/// `MAX_GRADIENT_STOPS` stops of 5 words: position, then RGBA.
const COLOR_STOPS: usize = 16;
/// 1 if the deformer clears the view-dependent terms of the points it repaints.
const COLOR_CLEAR: usize = 56;

const _: () = assert!(COLOR_STOPS + MAX_GRADIENT_STOPS * 5 <= COLOR_CLEAR);
const _: () = assert!(COLOR_CLEAR < RECORD_WORDS);
const _: () = assert!(SCATTER_FADE < RECORD_WORDS && NOISE_OCTAVES < RECORD_WORDS);

/// The stack has more effective deformers than [`MAX_GPU_DEFORMERS`]: the renderer must use
/// the CPU bake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackTooDeep {
    /// Effective deformers of the stack.
    pub depth: usize,
}

impl std::fmt::Display for StackTooDeep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} deformers, the GPU takes at most {MAX_GPU_DEFORMERS}", self.depth)
    }
}

impl std::error::Error for StackTooDeep {}

/// Packs a stack for the storage buffer of [`DEFORM_WGSL`] (see the module documentation for
/// the layout). Never empty (the header is always there), so it can be bound as it is.
pub fn pack(stack: &[Deformer]) -> Result<Vec<u32>, StackTooDeep> {
    let effective: Vec<&Deformer> = stack.iter().filter(|d| !is_identity(d)).collect();
    if effective.len() > MAX_GPU_DEFORMERS {
        return Err(StackTooDeep { depth: effective.len() });
    }
    let mut out = vec![0u32; HEADER_WORDS + effective.len() * RECORD_WORDS];
    out[0] = effective.len() as u32;
    for (d, record) in effective.into_iter().zip(out[HEADER_WORDS..].as_chunks_mut::<RECORD_WORDS>().0) {
        pack_record(d, record);
    }
    Ok(out)
}

/// True for a deformer that changes no point (the same tests as [`Deformer::apply_point`]).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn is_identity(d: &Deformer) -> bool {
    match d {
        Deformer::Noise { noise, .. } => noise.is_identity(),
        Deformer::Scatter(s) => !(s.amount > 0.0),
        Deformer::Color(_) => false,
        Deformer::Wave(w) => w.is_identity(),
    }
}

fn pack_record(d: &Deformer, r: &mut [u32]) {
    let mut float = |at: usize, v: f32| r[at] = v.to_bits();
    match d {
        Deformer::Noise { noise, time } => {
            float(NOISE_AMPLITUDE, noise.amplitude);
            float(NOISE_FREQUENCY, noise.frequency);
            float(NOISE_TRAVEL, time * noise.speed);
            for (a, v) in noise.axis_amount.iter().enumerate() {
                float(NOISE_AXIS_AMOUNT + a, *v);
            }
            r[0] = KIND_NOISE;
            r[NOISE_CURL] = u32::from(noise.curl);
            r[NOISE_SEED] = noise.seed;
            r[NOISE_OCTAVES] = noise.octaves.clamp(1, NOISE_MAX_OCTAVES) as u32;
        }
        Deformer::Scatter(s) => {
            float(SCATTER_AMOUNT, s.amount);
            float(SCATTER_DISTANCE, s.distance);
            for a in 0..3 {
                float(SCATTER_CENTER + a, s.center[a]);
                float(SCATTER_AXIS + a, s.axis[a]);
            }
            float(SCATTER_TURBULENCE, s.turbulence);
            float(SCATTER_TURBULENCE_SCALE, s.turbulence_scale);
            float(SCATTER_DELAY, s.delay);
            float(SCATTER_SPREAD, s.spread);
            float(SCATTER_GRAVITY, s.gravity);
            float(SCATTER_SHRINK, s.shrink);
            float(SCATTER_FADE, s.fade);
            r[0] = KIND_SCATTER;
            r[SCATTER_MODE] = s.mode as u32;
            r[SCATTER_SEED] = s.seed;
        }
        Deformer::Wave(w) => {
            for a in 0..3 {
                float(WAVE_CENTER + a, w.center[a]);
                float(WAVE_AXIS + a, w.axis[a]);
                float(WAVE_DIRECTION + a, w.direction[a]);
            }
            float(WAVE_WAVELENGTH, w.wavelength.max(WAVE_MIN_LENGTH));
            float(WAVE_PHASE, w.phase);
            float(WAVE_TRAVEL, w.speed * w.time);
            float(WAVE_AMPLITUDE, w.amplitude);
            float(WAVE_ATTENUATION, w.attenuation);
            float(WAVE_RING_WIDTH, w.ring_width.max(WAVE_MIN_LENGTH));
            r[0] = KIND_WAVE;
            r[WAVE_SHAPE] = match w.shape {
                WaveShape::Radial => 0,
                WaveShape::Plane => 1,
            };
            r[WAVE_IMPULSE] = u32::from(w.impulse);
        }
        Deformer::Color(c) => {
            float(COLOR_MIX, c.blend.mix);
            float(COLOR_ALPHA, c.blend.alpha);
            let (source, measure, vector, stop_count) = match &c.source {
                ColorSource::Solid(color) => {
                    for (k, v) in color.iter().enumerate() {
                        float(COLOR_SOLID + k, *v);
                    }
                    (0, 0, [0.0; 3], 0)
                }
                ColorSource::Gradient { measure, stops, stop_count, range } => {
                    float(COLOR_RANGE, range.0);
                    float(COLOR_RANGE + 1, range.1);
                    for (k, (position, color)) in stops.iter().enumerate() {
                        float(COLOR_STOPS + k * 5, *position);
                        for (j, v) in color.iter().enumerate() {
                            float(COLOR_STOPS + k * 5 + 1 + j, *v);
                        }
                    }
                    let (kind, vector) = match *measure {
                        Measure::Height => (0, [0.0; 3]),
                        Measure::Distance(center) => (1, center),
                        Measure::Along(direction) => (2, direction),
                    };
                    (1, kind, vector, (*stop_count).clamp(1, MAX_GRADIENT_STOPS) as u32)
                }
            };
            for (a, v) in vector.iter().enumerate() {
                float(COLOR_MEASURE_VECTOR + a, *v);
            }
            r[0] = KIND_COLOR;
            r[COLOR_SOURCE] = source;
            r[COLOR_MEASURE] = measure;
            r[COLOR_STOP_COUNT] = stop_count;
            r[COLOR_BLEND] = match c.blend.mode {
                BlendMode::Replace => 0,
                BlendMode::Multiply => 1,
                BlendMode::Add => 2,
            };
            r[COLOR_CLEAR] = u32::from(c.clear_view_dependent);
        }
    }
}

/// [`DEFORM_WGSL`] with the stack buffer at `@group(group) @binding(binding)`.
pub fn deform_wgsl(group: u32, binding: u32) -> String {
    DEFORM_WGSL.replace(GROUP_PLACEHOLDER, &group.to_string()).replace(BINDING_PLACEHOLDER, &binding.to_string())
}

/// WGSL port of [`crate::deform::deform_point`] (see the module documentation for the binding
/// contract). The constants (drift directions, curl gain, turbulence travel, lattice primes)
/// are those of [`crate::deform`] and [`crate::deform::motion`]; the record offsets those of
/// [`pack`].
pub const DEFORM_WGSL: &str = r#"
@group(DEFORM_GROUP) @binding(DEFORM_BINDING) var<storage, read> deformers: array<u32>;

struct DeformedPoint {
    position: vec3<f32>,
    color: vec4<f32>,
    // Factor of the scale of a splat.
    scale: f32,
    // Product of the factors applied to the alpha.
    opacity: f32,
    // 1 if a color deformer that clears the view-dependent terms repainted the point.
    cleared: u32,
}

const DEFORM_RECORD_WORDS: u32 = 57u;
const DEFORM_TAU: f32 = 6.2831855;
const DEFORM_PI: f32 = 3.1415927;

fn deform_u(at: u32) -> u32 {
    return deformers[at];
}

fn deform_f(at: u32) -> f32 {
    return bitcast<f32>(deformers[at]);
}

fn deform_v3(at: u32) -> vec3<f32> {
    return vec3<f32>(deform_f(at), deform_f(at + 1u), deform_f(at + 2u));
}

fn deform_v4(at: u32) -> vec4<f32> {
    return vec4<f32>(deform_f(at), deform_f(at + 1u), deform_f(at + 2u), deform_f(at + 3u));
}

// ----- Hashes (bit-identical to the CPU)

fn deform_pcg_hash(x: u32) -> u32 {
    let state = x * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn deform_point_hash(seed: u32, index: u32) -> u32 {
    return deform_pcg_hash(index ^ deform_pcg_hash(seed));
}

fn deform_unit_random(h: u32, slot: u32) -> f32 {
    return f32((h >> (16u * slot)) & 0xFFFFu) / 65536.0;
}

// ----- Value noise

struct DeformNoise {
    value: vec3<f32>,
    // Derivatives of the three channels along x, y and z.
    dx: vec3<f32>,
    dy: vec3<f32>,
    dz: vec3<f32>,
}

// Integer cell of a coordinate, as the CPU computes it (truncation, then one down below zero).
fn deform_cell(x: f32) -> i32 {
    let t = i32(x);
    return t - select(0, 1, x < f32(t));
}

// Three channels of a lattice point, in [-1, 1], from 10, 11 and 11 bits of one hash.
fn deform_lattice(x: u32, y: u32, z: u32, seed: u32) -> vec3<f32> {
    let h = deform_pcg_hash(seed ^ x ^ y ^ z);
    return vec3<f32>(
        f32(h & 0x3FFu) * (2.0 / 1023.0) - 1.0,
        f32((h >> 10u) & 0x7FFu) * (2.0 / 2047.0) - 1.0,
        f32(h >> 21u) * (2.0 / 2047.0) - 1.0,
    );
}

fn deform_value_noise(p: vec3<f32>, seed_in: u32) -> DeformNoise {
    let X = 0x85EBCA6Bu;
    let Y = 0xC2B2AE35u;
    let Z = 0x27D4EB2Fu;
    let cx = deform_cell(p.x);
    let cy = deform_cell(p.y);
    let cz = deform_cell(p.z);
    let f = vec3<f32>(p.x - f32(cx), p.y - f32(cy), p.z - f32(cz));
    let curve = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let slope = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let u = curve.x;
    let v = curve.y;
    let w = curve.z;
    let seed = seed_in * 0x9E3779B9u;
    let x0 = bitcast<u32>(cx) * X;
    let y0 = bitcast<u32>(cy) * Y;
    let z0 = bitcast<u32>(cz) * Z;
    let x1 = x0 + X;
    let y1 = y0 + Y;
    let z1 = z0 + Z;
    let c000 = deform_lattice(x0, y0, z0, seed);
    let c100 = deform_lattice(x1, y0, z0, seed);
    let c010 = deform_lattice(x0, y1, z0, seed);
    let c110 = deform_lattice(x1, y1, z0, seed);
    let c001 = deform_lattice(x0, y0, z1, seed);
    let c101 = deform_lattice(x1, y0, z1, seed);
    let c011 = deform_lattice(x0, y1, z1, seed);
    let c111 = deform_lattice(x1, y1, z1, seed);
    let kx = c100 - c000;
    let ky = c010 - c000;
    let kz = c001 - c000;
    let kxy = c110 - c010 - kx;
    let kyz = c011 - c001 - ky;
    let kzx = c101 - c100 - kz;
    let kxyz = (c111 - c011) - (c101 - c001) - kxy;
    var out: DeformNoise;
    out.value = c000 + u * (kx + v * kxy) + v * (ky + w * kyz) + w * (kz + u * kzx) + u * v * w * kxyz;
    out.dx = slope.x * (kx + v * kxy + w * (kzx + v * kxyz));
    out.dy = slope.y * (ky + w * kyz + u * (kxy + w * kxyz));
    out.dz = slope.z * (kz + u * kzx + v * (kyz + u * kxyz));
    return out;
}

fn deform_curl(n: DeformNoise) -> vec3<f32> {
    return vec3<f32>(n.dy.z - n.dz.y, n.dz.x - n.dx.z, n.dx.y - n.dy.x);
}

// ----- Noise deformer

fn deform_drift(octave: u32) -> vec3<f32> {
    switch octave {
        case 0u: { return vec3<f32>(0.267, 0.535, 0.802); }
        case 1u: { return vec3<f32>(-0.802, 0.267, 0.535); }
        case 2u: { return vec3<f32>(0.535, -0.802, 0.267); }
        default: { return vec3<f32>(-0.577, -0.577, -0.577); }
    }
}

fn deform_noise(r: u32, p: vec3<f32>) -> vec3<f32> {
    let curl = deform_u(r + 1u) != 0u;
    let amplitude = deform_f(r + 2u);
    let travel = deform_f(r + 4u);
    let seed = deform_u(r + 5u);
    let axis_amount = deform_v3(r + 6u);
    let octaves = deform_u(r + 9u);
    var sum = vec3<f32>(0.0);
    var frequency = deform_f(r + 3u);
    var weight = 1.0;
    var total = 0.0;
    for (var octave = 0u; octave < octaves; octave++) {
        let q = p * frequency + deform_drift(octave) * travel;
        let n = deform_value_noise(q, seed + octave * 7919u);
        var v = n.value;
        if curl {
            v = deform_curl(n) * 0.5;
        }
        sum = sum + v * weight;
        total = total + weight;
        frequency = frequency * 2.0;
        weight = weight * 0.5;
    }
    let gain = amplitude / total;
    return p + sum * (gain * axis_amount);
}

// ----- Scatter deformer

fn deform_random_direction(h: u32) -> vec3<f32> {
    let y = 2.0 * deform_unit_random(h, 0u) - 1.0;
    let r = sqrt(max(1.0 - y * y, 0.0));
    // Same angle as the CPU, brought into [-pi, pi] (exact subtraction) where the GPU sine
    // and cosine are the most accurate.
    var angle = DEFORM_TAU * deform_unit_random(h, 1u);
    if angle > DEFORM_PI {
        angle = angle - DEFORM_TAU;
    }
    return vec3<f32>(r * cos(angle), y, r * sin(angle));
}

// Progress of the point of hash `h0`: 0 until its start, 1 at amount 1.
fn deform_scatter_progress(r: u32, h0: u32) -> f32 {
    let start = deform_f(r + 12u) * deform_unit_random(h0, 0u);
    return clamp((deform_f(r + 1u) - start) / (1.0 - start), 0.0, 1.0);
}

fn deform_scatter(r: u32, index: u32, p_in: DeformedPoint) -> DeformedPoint {
    var p = p_in;
    let seed = deform_u(r + 14u);
    let h0 = deform_point_hash(seed, index);
    let h1 = deform_pcg_hash(h0);
    let t = deform_scatter_progress(r, h0);
    if t <= 0.0 {
        return p;
    }
    let distance = deform_f(r + 2u);
    let mode = bitcast<i32>(deform_u(r + 3u));
    let center = deform_v3(r + 4u);
    let axis = deform_v3(r + 7u);
    let from_center = p.position - center;
    var direction: vec3<f32>;
    if mode == 1 {
        let side = from_center.x * axis.x + from_center.y * axis.y + from_center.z * axis.z;
        direction = select(axis, -axis, side < 0.0);
    } else if mode == 2 {
        direction = deform_random_direction(h1);
    } else {
        let n = sqrt(from_center.x * from_center.x + from_center.y * from_center.y + from_center.z * from_center.z);
        if n > 1e-9 {
            direction = from_center / n;
        } else {
            direction = deform_random_direction(h1);
        }
    }
    let reach = t * distance * (1.0 - deform_f(r + 13u) * deform_unit_random(h0, 1u));
    var q = p.position + direction * reach;
    q.y = q.y - deform_f(r + 15u) * t * t;
    let turbulence = deform_f(r + 10u);
    if turbulence != 0.0 {
        let at = p.position * deform_f(r + 11u) + vec3<f32>(t * 1.5);
        let noise = deform_value_noise(at, seed).value;
        q = q + noise * (t * abs(distance) * turbulence);
    }
    p.position = q;
    p.scale = p.scale * clamp(1.0 - deform_f(r + 16u) * t, 0.0, 1.0);
    let fade = clamp(1.0 - deform_f(r + 17u) * t, 0.0, 1.0);
    p.color.a = p.color.a * fade;
    p.opacity = p.opacity * fade;
    return p;
}

// ----- Color deformer

fn deform_normalized(v: f32, lo: f32, hi: f32) -> f32 {
    if abs(hi - lo) <= 1.1920929e-7 * max(abs(lo), 1.0) {
        return select(0.0, 1.0, v > lo);
    }
    return clamp((v - lo) / (hi - lo), 0.0, 1.0);
}

fn deform_measure(r: u32, p: vec3<f32>) -> f32 {
    let kind = deform_u(r + 5u);
    let v = deform_v3(r + 6u);
    if kind == 1u {
        let d = p - v;
        return sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    }
    if kind == 2u {
        return p.x * v.x + p.y * v.y + p.z * v.z;
    }
    return p.y;
}

// Color of the gradient at `t` (stops sorted); the end colors extend beyond the end stops.
fn deform_gradient(r: u32, t: f32) -> vec4<f32> {
    let count = deform_u(r + 9u);
    let stops = r + 16u;
    var next = 0u;
    for (; next < count; next++) {
        if !(deform_f(stops + next * 5u) <= t) {
            break;
        }
    }
    if next == 0u {
        return deform_v4(stops + 1u);
    }
    if next == count {
        return deform_v4(stops + (next - 1u) * 5u + 1u);
    }
    let start = deform_f(stops + (next - 1u) * 5u);
    let end = deform_f(stops + next * 5u);
    let a = deform_v4(stops + (next - 1u) * 5u + 1u);
    let b = deform_v4(stops + next * 5u + 1u);
    let k = (t - start) / (end - start);
    return a + (b - a) * k;
}

fn deform_color(r: u32, p_in: DeformedPoint) -> DeformedPoint {
    var p = p_in;
    var source: vec4<f32>;
    if deform_u(r + 1u) == 1u {
        let t = deform_normalized(deform_measure(r, p.position), deform_f(r + 10u), deform_f(r + 11u));
        source = deform_gradient(r, t);
    } else {
        source = deform_v4(r + 12u);
    }
    let blend_alpha = deform_f(r + 4u);
    let alpha = p.color.a * blend_alpha;
    let t = deform_f(r + 3u) * clamp(source.a, 0.0, 1.0);
    if t > 0.0 {
        let o = p.color.rgb;
        let mode = deform_u(r + 2u);
        var blended = source.rgb;
        if mode == 1u {
            blended = o * source.rgb;
        } else if mode == 2u {
            blended = o + source.rgb;
        }
        p.color = vec4<f32>(clamp(o + (blended - o) * t, vec3<f32>(0.0), vec3<f32>(1.0)), p.color.a);
        if deform_u(r + 56u) == 1u {
            p.cleared = 1u;
        }
    }
    p.color.a = alpha;
    p.opacity = p.opacity * blend_alpha;
    return p;
}

// ----- Wave deformer

// Displacement of a wave: the same operations as Wave::displacement, in the same order.
fn deform_wave(r: u32, p_in: DeformedPoint) -> DeformedPoint {
    var p = p_in;
    let rel = p.position - deform_v3(r + 3u);
    let distance = sqrt(dot(rel, rel));
    let axis = deform_v3(r + 6u);
    var along = distance;
    if deform_u(r + 1u) == 1u {
        along = dot(rel, axis);
    }
    let front = along - deform_f(r + 14u);
    let wavelength = deform_f(r + 12u);
    let phase = deform_f(r + 13u);
    var profile = 0.0;
    if deform_u(r + 2u) == 1u {
        let u = (front + phase * wavelength / DEFORM_TAU) / deform_f(r + 17u);
        if abs(u) < 0.5 {
            profile = 0.5 + 0.5 * cos(DEFORM_TAU * u);
        }
    } else {
        profile = sin(DEFORM_TAU * front / wavelength + phase);
    }
    let attenuation = exp(-deform_f(r + 16u) * distance);
    var direction = deform_v3(r + 9u);
    if dot(direction, direction) == 0.0 {
        if deform_u(r + 1u) == 1u {
            direction = axis;
        } else if distance > 1e-9 {
            direction = rel / distance;
        } else {
            direction = vec3<f32>(0.0);
        }
    }
    let amount = deform_f(r + 15u) * profile * attenuation;
    p.position = p.position + direction * amount;
    return p;
}

// ----- Stack

fn deform_point(index: u32, position: vec3<f32>, color: vec4<f32>) -> DeformedPoint {
    var p = DeformedPoint(position, color, 1.0, 1.0, 0u);
    let count = deform_u(0u);
    for (var k = 0u; k < count; k++) {
        let r = 1u + k * DEFORM_RECORD_WORDS;
        switch deform_u(r) {
            case 0u: { p.position = deform_noise(r, p.position); }
            case 1u: { p = deform_scatter(r, index, p); }
            case 2u: { p = deform_color(r, p); }
            case 3u: { p = deform_wave(r, p); }
            default: {}
        }
    }
    return p;
}
"#;

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use wgpu::util::DeviceExt;

    use super::*;
    use crate::ComputePipeline;
    use crate::bindings::{Binding, BindingKind};
    use crate::deform::motion::fixtures::{cloud, splats};
    use crate::deform::{ColorBlend, ColorDeform, PointsNoise, SCATTER_AXIS, SCATTER_RANDOM, Scatter, Wave, raw_point};
    use crate::geometry::Geometry;
    use crate::points;
    use crate::tests::engine;

    /// One point as the GPU leaves it.
    #[derive(Debug, Clone, Copy)]
    struct GpuPoint {
        position: [f32; 3],
        color: [f32; 4],
        scale: f32,
        opacity: f32,
    }

    const HARNESS: &str = r#"
@group(0) @binding(1) var<storage, read> inputs: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> outputs: array<vec4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&inputs) / 2u {
        return;
    }
    let d = deform_point(i, inputs[2u * i].xyz, inputs[2u * i + 1u]);
    outputs[3u * i] = vec4<f32>(d.position, 0.0);
    outputs[3u * i + 1u] = d.color;
    outputs[3u * i + 2u] = vec4<f32>(d.scale, d.opacity, 0.0, 0.0);
}
"#;

    /// Headless device with the compiled parity harness.
    struct Harness {
        engine: crate::tests::TestEngine,
        pipeline: ComputePipeline,
    }

    /// `None` without a GPU adapter.
    fn harness() -> Option<Harness> {
        let engine = engine()?;
        let source = format!("{}\n{HARNESS}", deform_wgsl(0, 0));
        let pipeline = ComputePipeline::compile(
            engine.device(),
            "test.deform",
            &source,
            "main",
            &[BindingKind::Storage { read_only: true }, BindingKind::Storage { read_only: true }, BindingKind::Storage { read_only: false }],
        )
        .expect("compiling the deform shader");
        Some(Harness { engine, pipeline })
    }

    /// Runs [`DEFORM_WGSL`] on all the points of `g` (before their deformers) with `stack`.
    fn run_on_gpu(h: &Harness, g: &Geometry, stack: &[Deformer]) -> Vec<GpuPoint> {
        let (device, queue, pipeline) = (h.engine.device(), h.engine.queue(), &h.pipeline);
        let n = points::count(g);
        let inputs: Vec<f32> = (0..n)
            .flat_map(|i| {
                let p = raw_point(g, i).unwrap();
                [p.position[0], p.position[1], p.position[2], 0.0, p.color[0], p.color[1], p.color[2], p.color[3]]
            })
            .collect();
        let packed = pack(stack).unwrap();
        let storage = |label: &str, bytes: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytes, usage: wgpu::BufferUsages::STORAGE })
        };
        let stack_buffer = storage("test.deformers", bytemuck::cast_slice(&packed));
        let input_buffer = storage("test.inputs", bytemuck::cast_slice(&inputs));
        let size = (n * 12 * 4) as u64;
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.outputs"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        let bindings = [Binding::Storage(&stack_buffer), Binding::Storage(&input_buffer), Binding::Storage(&output)];
        pipeline.execute(device, &mut enc, &bindings, [(n as u32).div_ceil(64), 1, 1]);
        enc.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let data = readback.slice(..).get_mapped_range().unwrap();
        let v: &[f32] = bytemuck::cast_slice(&data);
        v.as_chunks::<12>().0.iter()
            .map(|c| GpuPoint { position: [c[0], c[1], c[2]], color: [c[4], c[5], c[6], c[7]], scale: c[8], opacity: c[9] })
            .collect()
    }

    /// 300 points and 200 splats of degree 1, some of the vertices colored.
    fn mixed() -> Geometry {
        let mut g = splats(200, 1);
        let c = cloud(300);
        let colors = (0..300).map(|i| [(i % 7) as f32 / 7.0, (i % 5) as f32 / 5.0, (i % 3) as f32 / 3.0, 0.5 + (i % 2) as f32 * 0.5]).collect();
        g.mesh = Rc::new(crate::geometry::Mesh::points(c.mesh.vertices.clone(), Some(colors)));
        g
    }

    /// Compares the GPU with the CPU bake of `stack` on `g`.
    fn check(h: &Harness, name: &str, g: &Geometry, stack: &[Deformer]) {
        let gpu = run_on_gpu(h, g, stack);
        let mut lone = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).with_splats(g.splats.clone());
        lone.deformers = stack.to_vec().into();
        let baked = Rc::new(lone).baked();
        let vertices = g.vertex_count();
        assert_eq!(gpu.len(), points::count(&baked));
        let mut worst = (0.0f32, 0.0f32);
        for (i, d) in gpu.iter().enumerate() {
            let b = points::point(&baked, i).unwrap();
            let before = raw_point(g, i).unwrap();
            for k in 0..3 {
                let error = (d.position[k] - b.position[k]).abs() / b.position[k].abs().max(1.0);
                worst.0 = worst.0.max(error);
                assert!(error <= 1e-4, "{name}, point {i}: GPU {:?}, CPU {:?}", d.position, b.position);
            }
            // The splat opacity is stored clamped to [0, 1].
            let alpha = if i >= vertices { d.color[3].clamp(0.0, 1.0) } else { d.color[3] };
            for (k, gpu) in [d.color[0], d.color[1], d.color[2], alpha].into_iter().enumerate() {
                let error = (gpu - b.color[k]).abs();
                worst.1 = worst.1.max(error);
                assert!(error <= 1e-3, "{name}, point {i}: GPU {:?}, CPU {:?}", d.color, b.color);
            }
            assert!((before.color[3] * d.opacity - d.color[3]).abs() <= 1e-5, "{name}, point {i}: opacity factor {}", d.opacity);
            if i >= vertices {
                let j = i - vertices;
                let (s0, s1) = (g.splats.as_ref().unwrap().scales[j][0], baked.splats.as_ref().unwrap().scales[j][0]);
                assert!((s0 * d.scale - s1).abs() <= 1e-6, "{name}, splat {j}: scale {} * {} != {s1}", s0, d.scale);
            } else {
                assert!(d.scale >= 0.0 && d.scale <= 1.0);
            }
        }
        eprintln!("{name}: worst relative position error {:e}, worst color error {:e}", worst.0, worst.1);
    }

    fn noise(curl: bool, octaves: usize) -> Deformer {
        Deformer::Noise {
            noise: PointsNoise { curl, amplitude: 0.5, frequency: 1.3, speed: 0.8, seed: 4, axis_amount: [1.0, 0.7, 1.2], octaves },
            time: 2.3,
        }
    }

    fn scatter() -> Scatter {
        Scatter {
            amount: 0.6,
            distance: 2.0,
            mode: 0,
            center: [0.1, -0.2, 0.05],
            axis: [0.0, 1.0, 0.0],
            turbulence: 0.0,
            turbulence_scale: 1.0,
            delay: 0.5,
            spread: 0.5,
            seed: 3,
            gravity: 0.0,
            shrink: 0.0,
            fade: 0.0,
        }
    }

    fn wave(shape: WaveShape, impulse: bool, direction: [f32; 3]) -> Deformer {
        Deformer::Wave(Wave {
            shape,
            center: [0.1, -0.2, 0.05],
            axis: [0.6, 0.0, 0.8],
            direction,
            wavelength: 0.7,
            phase: 0.9,
            speed: 0.8,
            amplitude: 0.3,
            attenuation: 0.4,
            impulse,
            ring_width: 0.5,
            time: 2.3,
        })
    }

    fn color(source: ColorSource, mode: BlendMode, mix: f32, alpha: f32) -> Deformer {
        Deformer::Color(ColorDeform { source, blend: ColorBlend { mode, mix, alpha }, clear_view_dependent: true })
    }

    fn stops() -> Vec<(f32, [f32; 4])> {
        vec![(0.0, [0.0, 0.0, 1.0, 1.0]), (0.3, [0.2, 0.9, 0.1, 0.8]), (0.7, [0.9, 0.4, 0.0, 1.0]), (1.0, [1.0, 0.0, 0.0, 0.6])]
    }

    #[test]
    fn pack_lays_out_the_records_and_limits_the_depth() {
        assert_eq!(pack(&[]).unwrap(), vec![0]);
        let identity = Deformer::Noise { noise: PointsNoise { amplitude: 0.0, ..PointsNoise { curl: true, amplitude: 1.0, frequency: 1.0, speed: 1.0, seed: 0, axis_amount: [1.0; 3], octaves: 9 } }, time: 0.0 };
        let packed = pack(&[noise(true, 9), identity.clone(), Deformer::Scatter(Scatter { amount: 0.0, ..scatter() }), Deformer::Scatter(scatter())]).unwrap();
        assert_eq!(packed.len(), HEADER_WORDS + 2 * RECORD_WORDS);
        assert_eq!(packed[0], 2, "identity deformers are left out");
        assert_eq!(packed[1], KIND_NOISE);
        assert_eq!(packed[1 + NOISE_OCTAVES], NOISE_MAX_OCTAVES as u32, "octaves clamped");
        assert_eq!(f32::from_bits(packed[1 + NOISE_TRAVEL]), 2.3 * 0.8);
        assert_eq!(packed[1 + RECORD_WORDS], KIND_SCATTER);
        assert_eq!(f32::from_bits(packed[1 + RECORD_WORDS + SCATTER_AMOUNT]), 0.6);
        let deep = vec![Deformer::Scatter(scatter()); MAX_GPU_DEFORMERS + 1];
        assert_eq!(pack(&deep), Err(StackTooDeep { depth: MAX_GPU_DEFORMERS + 1 }));
        assert_eq!(pack(&deep[1..]).unwrap().len(), MAX_PACKED_WORDS);
        let mut with_identities = deep[1..].to_vec();
        with_identities.push(identity);
        assert!(pack(&with_identities).is_ok());
    }

    #[test]
    fn deform_wgsl_substitutes_the_binding() {
        let s = deform_wgsl(2, 5);
        assert!(s.contains("@group(2) @binding(5) var<storage, read> deformers"));
        assert!(!s.contains(GROUP_PLACEHOLDER) && !s.contains(BINDING_PLACEHOLDER));
        assert!(DEFORM_WGSL.contains(&format!("DEFORM_RECORD_WORDS: u32 = {RECORD_WORDS}u")));
    }

    #[test]
    fn deform_gpu_noise_matches_the_bake() {
        let Some(h) = harness() else { return };
        let g = mixed();
        for curl in [true, false] {
            for octaves in [1, 4] {
                check(&h, &format!("noise curl {curl}, {octaves} octave(s)"), &g, &[noise(curl, octaves)]);
            }
        }
        // Far from the origin and with negative cells.
        let far = Deformer::Noise {
            noise: PointsNoise { curl: true, amplitude: 1.5, frequency: 7.0, speed: -3.0, seed: 99, axis_amount: [1.0; 3], octaves: 3 },
            time: 40.0,
        };
        check(&h, "noise far", &g, &[far]);
    }

    #[test]
    fn deform_gpu_scatter_matches_the_bake() {
        let Some(h) = harness() else { return };
        let g = mixed();
        let s = scatter();
        let cases = [
            ("radial", s),
            ("radial from a point of the cloud", Scatter { center: points::point(&g, 0).unwrap().position, delay: 0.0, ..s }),
            ("axis", Scatter { mode: SCATTER_AXIS, axis: [0.6, 0.0, 0.8], ..s }),
            ("random", Scatter { mode: SCATTER_RANDOM, ..s }),
            ("implosion", Scatter { distance: -1.0, ..s }),
            ("turbulence", Scatter { turbulence: 0.4, turbulence_scale: 2.5, ..s }),
            ("gravity", Scatter { gravity: 1.5, ..s }),
            ("shrink", Scatter { shrink: 0.7, ..s }),
            ("fade", Scatter { fade: 0.8, ..s }),
            ("everything at amount 1", Scatter { amount: 1.0, turbulence: 0.3, gravity: 0.5, shrink: 0.5, fade: 0.5, mode: SCATTER_RANDOM, ..s }),
        ];
        for (name, s) in cases {
            check(&h, &format!("scatter {name}"), &g, &[Deformer::Scatter(s)]);
        }
    }

    #[test]
    fn deform_gpu_color_matches_the_bake() {
        let Some(h) = harness() else { return };
        let g = mixed();
        let range = (-1.0, 1.0);
        let measures = [
            ("height", Measure::Height, range),
            ("distance", Measure::Distance([0.1, 0.2, -0.1]), (0.0, 1.2)),
            ("along", Measure::Along([0.6, 0.0, -0.8]), (-0.8, 0.8)),
            ("reversed range", Measure::Height, (1.0, -1.0)),
            ("empty range", Measure::Height, (-0.3, -0.3)),
        ];
        for (name, measure, range) in measures {
            check(&h, &format!("gradient {name}"), &g, &[color(ColorSource::gradient(measure, &stops(), range), BlendMode::Replace, 1.0, 1.0)]);
        }
        check(&h, "one stop", &g, &[color(ColorSource::gradient(Measure::Height, &stops()[1..2], range), BlendMode::Replace, 1.0, 1.0)]);
        let eight: Vec<(f32, [f32; 4])> = (0..10).map(|k| (k as f32 / 9.0, [k as f32 / 9.0, 1.0 - k as f32 / 9.0, 0.5, 1.0])).collect();
        check(&h, "eight stops", &g, &[color(ColorSource::gradient(Measure::Height, &eight, (-1.0, 0.0)), BlendMode::Replace, 1.0, 1.0)]);
        let solid = ColorSource::Solid([0.9, 0.3, 0.6, 0.75]);
        for mode in [BlendMode::Replace, BlendMode::Multiply, BlendMode::Add] {
            for (mix, alpha) in [(1.0, 1.0), (0.4, 0.6), (0.0, 0.3)] {
                check(&h, &format!("solid {mode:?}, mix {mix}, alpha {alpha}"), &g, &[color(solid, mode, mix, alpha)]);
            }
            check(&h, &format!("gradient {mode:?}"), &g, &[color(ColorSource::gradient(Measure::Height, &stops(), range), mode, 0.7, 0.9)]);
        }
        check(&h, "transparent source", &g, &[color(ColorSource::Solid([1.0, 0.0, 0.0, 0.0]), BlendMode::Replace, 1.0, 0.5)]);
    }

    #[test]
    fn deform_gpu_wave_matches_the_bake() {
        let Some(h) = harness() else { return };
        let g = mixed();
        let cases = [
            ("radial train", wave(WaveShape::Radial, false, [0.0; 3])),
            ("radial impulse", wave(WaveShape::Radial, true, [0.0; 3])),
            ("plane train", wave(WaveShape::Plane, false, [0.0; 3])),
            ("plane impulse, fixed direction", wave(WaveShape::Plane, true, [0.0, 1.0, 0.0])),
            ("radial train, fixed direction", wave(WaveShape::Radial, false, [1.0, 0.5, 0.0])),
        ];
        for (name, d) in cases {
            check(&h, name, &g, &[d]);
        }
        let stack = [wave(WaveShape::Radial, false, [0.0; 3]), noise(true, 2), Deformer::Scatter(scatter())];
        check(&h, "wave, noise, scatter", &g, &stack);
    }

    #[test]
    fn pack_lays_out_a_wave_record() {
        let packed = pack(&[wave(WaveShape::Plane, true, [0.0, 1.0, 0.0])]).unwrap();
        let r = &packed[HEADER_WORDS..HEADER_WORDS + RECORD_WORDS];
        assert_eq!(r[0], KIND_WAVE);
        assert_eq!(r[WAVE_SHAPE], 1);
        assert_eq!(r[WAVE_IMPULSE], 1);
        assert_eq!(f32::from_bits(r[WAVE_DIRECTION + 1]), 1.0);
        assert_eq!(f32::from_bits(r[WAVE_WAVELENGTH]), 0.7);
        assert_eq!(f32::from_bits(r[WAVE_TRAVEL]), 0.8 * 2.3);
        assert_eq!(f32::from_bits(r[WAVE_RING_WIDTH]), 0.5);
        let null = pack(&[wave(WaveShape::Radial, false, [0.0; 3])]).unwrap();
        assert_eq!(f32::from_bits(null[HEADER_WORDS + WAVE_DIRECTION]), 0.0);
        assert_eq!(pack(&[Deformer::Wave(Wave { amplitude: 0.0, ..wave_of(WaveShape::Radial) })]).unwrap(), vec![0]);
    }

    fn wave_of(shape: WaveShape) -> Wave {
        let Deformer::Wave(w) = wave(shape, false, [0.0; 3]) else { unreachable!() };
        w
    }

    #[test]
    fn deform_gpu_stacks_match_the_bake() {
        let Some(h) = harness() else { return };
        let g = mixed();
        let s = Scatter { turbulence: 0.3, gravity: 1.0, shrink: 0.5, fade: 0.5, ..scatter() };
        let gradient = color(ColorSource::gradient(Measure::Distance([0.0; 3]), &stops(), (0.0, 2.0)), BlendMode::Multiply, 0.8, 0.5);
        let stacks = [
            ("noise, scatter, color", vec![noise(true, 2), Deformer::Scatter(s), gradient.clone()]),
            ("color, noise, scatter", vec![color(ColorSource::Solid([0.2, 0.8, 0.4, 1.0]), BlendMode::Add, 0.5, 0.9), noise(false, 4), Deformer::Scatter(Scatter { mode: SCATTER_AXIS, ..s })]),
            ("scatter, color, noise", vec![Deformer::Scatter(Scatter { mode: SCATTER_RANDOM, ..s }), gradient, noise(true, 1)]),
        ];
        for (name, stack) in stacks {
            check(&h, name, &g, &stack);
        }
    }
}
