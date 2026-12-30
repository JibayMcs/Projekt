//! Deformer stack: point edits that are recorded on a [`Geometry`] instead of being applied.
//!
//! `geometry.points_noise`, `geometry.points_scatter`, `geometry.points_color` (except its texture
//! mode) and the wave mode of `geometry.deform` do not rewrite the points: their output shares the
//! mesh and the splats of their input and appends a [`Deformer`] to [`Geometry::deformers`], which
//! costs O(1) per frame whatever the number of points. The deformers hold fully resolved values (time captured at
//! evaluation, automatic gradient ranges already measured) so that applying them needs nothing
//! but the points.
//!
//! [`Geometry::baked`] applies the stack on the CPU, once per geometry, with the algorithms
//! below ([`motion::Mover`] for noise and scatter, [`crate::points::recolor`] for the color).
//! `Context::geometry` returns that baked geometry: every node that reads the points sees them
//! deformed. The GPU path ([`crate::deform_gpu`]) applies the same stack in a shader: [`Deformer::apply_point`]
//! is the per-point reference it must match.
//!
//! Point identity: a deformer only sees a point through its index among all the points of the
//! geometry (mesh vertices first, then splats, as in [`crate::points`]), its position and its
//! color. The random numbers come from [`point_hash`] of that index.
//!
//! # Hashes: the single source of truth for the GPU port
//!
//! Every random number of the deformers (per point randomness of the scatter, lattice of the
//! value noise) comes from [`pcg_hash`], which only uses 32-bit wrapping multiplications,
//! additions, xors and shifts, so that the WGSL port gives bit-identical values:
//!
//! ```wgsl
//! fn pcg_hash(x: u32) -> u32 {
//!     let state = x * 747796405u + 2891336453u;
//!     let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
//!     return (word >> 22u) ^ word;
//! }
//! fn point_hash(seed: u32, index: u32) -> u32 { return pcg_hash(index ^ pcg_hash(seed)); }
//! fn lattice_hash(x: u32, y: u32, z: u32, seed: u32) -> u32 { return pcg_hash(seed ^ x ^ y ^ z); }
//! ```
//!
//! WGSL integer arithmetic wraps like Rust's `wrapping_*`. The value noise
//! ([`motion::value_noise`]) builds its lattice coordinates with the same wrapping u32
//! operations; the float parts (interpolation, trigonometry) may differ by rounding only.

use std::f32::consts::TAU;
use std::rc::Rc;

use crate::geometry::{Geometry, Mesh};
use crate::points;

pub(crate) mod motion;

use motion::{BLOCK, Block, Lanes, Mover, columns, pass_through, value_noise};

// ---------------------------------------------------------------------------------------------
// Hashes

/// PCG hash (Jarzynski and Olano, "Hash Functions for GPU Rendering", 2020): a bijection of
/// the 32-bit integers with a good avalanche. See the module documentation for the WGSL port.
#[inline(always)]
pub fn pcg_hash(x: u32) -> u32 {
    let state = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// Hash of the point `index` for a `seed`: the same `(seed, index)` always gives the same value,
/// whatever the thread, the order or the device (CPU or GPU).
#[inline(always)]
pub fn point_hash(seed: u32, index: u32) -> u32 {
    pcg_hash(index ^ pcg_hash(seed))
}

/// Hash of a lattice point of the value noise, from its coordinates already multiplied by
/// their primes (see [`motion::value_noise`]) and a seed.
#[inline(always)]
pub fn lattice_hash(x: u32, y: u32, z: u32, seed: u32) -> u32 {
    pcg_hash(seed ^ x ^ y ^ z)
}

/// The `slot`-th (0 or 1) 16-bit number of a hash, in `[0, 1)`.
#[inline(always)]
pub fn unit_random(h: u32, slot: u32) -> f32 {
    ((h >> (16 * slot)) & 0xFFFF) as f32 / 65536.0
}

// ---------------------------------------------------------------------------------------------
// Noise

pub const NOISE_MAX_OCTAVES: usize = 4;

/// Brings the curl to about the range of the value noise.
const CURL_GAIN: f32 = 0.5;

/// Direction in which each octave slides with time (unit vectors).
const DRIFT: [[f32; 3]; NOISE_MAX_OCTAVES] =
    [[0.267, 0.535, 0.802], [-0.802, 0.267, 0.535], [0.535, -0.802, 0.267], [-0.577, -0.577, -0.577]];

/// Animated 3D displacement of `geometry.points_noise`: a curl noise (divergence-free, the
/// points swirl without clumping) or a plain value noise (one channel per axis), summed over a
/// few octaves. Time slides the sampled domain, along another direction for each octave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointsNoise {
    pub curl: bool,
    pub amplitude: f32,
    pub frequency: f32,
    /// Noise cells per second.
    pub speed: f32,
    pub seed: u32,
    /// Share of the displacement kept on each axis.
    pub axis_amount: [f32; 3],
    /// 1 to [`NOISE_MAX_OCTAVES`].
    pub octaves: usize,
}

impl PointsNoise {
    /// True if no point moves.
    pub fn is_identity(&self) -> bool {
        self.amplitude == 0.0 || self.axis_amount == [0.0; 3]
    }

    /// True if the result changes with time.
    pub fn is_animated(&self) -> bool {
        !self.is_identity() && self.speed != 0.0
    }

    /// New positions of a block of points, the domain slid by `travel` (time times speed).
    /// Each octave doubles the frequency and halves the weight; the weights add up to 1.
    #[inline]
    pub(crate) fn moved(&self, block: &Block, travel: f32) -> Block {
        let p = columns(block);
        let k = Lanes::splat;
        let mut sum = [k(0.0); 3];
        let (mut frequency, mut weight, mut total) = (self.frequency, 1.0f32, 0.0f32);
        for (octave, drift) in DRIFT.iter().enumerate().take(self.octaves.clamp(1, NOISE_MAX_OCTAVES)) {
            let q = std::array::from_fn(|a| p[a] * k(frequency) + k(drift[a] * travel));
            let noise = value_noise(&q, self.seed.wrapping_add(octave as u32 * 7919));
            let v = if self.curl { noise.curl().map(|c| c * k(CURL_GAIN)) } else { noise.value };
            for a in 0..3 {
                sum[a] = sum[a] + v[a] * k(weight);
            }
            total += weight;
            frequency *= 2.0;
            weight *= 0.5;
        }
        let gain = self.amplitude / total;
        let moved: [Lanes; 3] = std::array::from_fn(|a| p[a] + sum[a] * k(gain * self.axis_amount[a]));
        std::array::from_fn(|i| std::array::from_fn(|a| moved[a].0[i]))
    }
}

/// Applies a noise at `time` to all the points of `g` (a mesh comes out as a point cloud; the
/// input itself without displacement).
pub(crate) fn displace(mover: &mut Mover, g: &Geometry, n: &PointsNoise, time: f32) -> Geometry {
    if n.is_identity() {
        return pass_through(g);
    }
    let travel = time * n.speed;
    mover.move_points(g, 0.0, 0.0, |_, block| n.moved(block, travel), |_| 0.0)
}

// ---------------------------------------------------------------------------------------------
// Scatter

/// Values of [`Scatter::mode`] (0 is radial from the center).
pub const SCATTER_AXIS: i32 = 1;
pub const SCATTER_RANDOM: i32 = 2;

/// Noise cells travelled by the turbulence from amount 0 to amount 1.
const TURBULENCE_TRAVEL: f32 = 1.5;

/// Explosion (or implosion) of `geometry.points_scatter`. Each point has its own progress,
/// delayed by a seeded random share of the amount, and its own reach; on the way it can wander
/// (turbulence), fall, and a splat can shrink and fade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scatter {
    /// 0 intact, 1 fully dispersed.
    pub amount: f32,
    /// Distance travelled at amount 1; negative: toward the center.
    pub distance: f32,
    pub mode: i32,
    pub center: [f32; 3],
    /// Unit direction of the axis mode: each point leaves on its side of the plane through the
    /// center.
    pub axis: [f32; 3],
    /// Strength of the wandering, relative to the distance.
    pub turbulence: f32,
    pub turbulence_scale: f32,
    /// Spread of the start of the points over the amount, in `[0, 1]`.
    pub delay: f32,
    /// Spread of the reach of the points, in `[0, 1]`.
    pub spread: f32,
    pub seed: u32,
    /// Distance fallen along -Y at amount 1.
    pub gravity: f32,
    /// Loss of splat scale and of alpha at amount 1, in `[0, 1]`.
    pub shrink: f32,
    pub fade: f32,
}

impl Scatter {
    /// The two hashes of a point: delay and reach in the first, direction in the second.
    #[inline]
    fn hashes(&self, index: u32) -> [u32; 2] {
        let a = point_hash(self.seed, index);
        [a, pcg_hash(a)]
    }

    /// Progress of the point `index`: 0 until its start, 1 at amount 1.
    #[inline]
    pub fn progress_of(&self, index: u32) -> f32 {
        self.progress(&self.hashes(index))
    }

    #[inline]
    fn progress(&self, h: &[u32; 2]) -> f32 {
        let start = self.delay * unit_random(h[0], 0);
        ((self.amount - start) / (1.0 - start)).clamp(0.0, 1.0)
    }

    /// New positions of the block of points that starts at point `first`.
    #[inline]
    pub(crate) fn moved(&self, first: usize, block: &Block) -> Block {
        self.moved_at(&std::array::from_fn(|i| (first + i) as u32), block)
    }

    /// New positions of a block of points of any indices.
    #[inline]
    fn moved_at(&self, indices: &[u32; BLOCK], block: &Block) -> Block {
        let progress: [([u32; 2], f32); BLOCK] = std::array::from_fn(|i| {
            let h = self.hashes(indices[i]);
            (h, self.progress(&h))
        });
        // The noise of the turbulence is sampled for the whole block at once, along the
        // progress of each point.
        let turbulence = (self.turbulence != 0.0).then(|| {
            let p = columns(block);
            let travel = Lanes(progress.map(|(_, t)| t * TURBULENCE_TRAVEL));
            let at = std::array::from_fn(|a| p[a] * Lanes::splat(self.turbulence_scale) + travel);
            value_noise(&at, self.seed).value
        });
        std::array::from_fn(|i| {
            let (h, t) = progress[i];
            if t <= 0.0 {
                return block[i];
            }
            let mut q = self.thrown(block[i], &h, t);
            if let Some(noise) = &turbulence {
                let strength = t * self.distance.abs() * self.turbulence;
                for a in 0..3 {
                    q[a] += noise[a].0[i] * strength;
                }
            }
            q
        })
    }

    /// Position of the point at `p`, of hashes `h` and progress `t`, without the turbulence.
    #[inline]
    fn thrown(&self, p: [f32; 3], h: &[u32; 2], t: f32) -> [f32; 3] {
        let from_center: [f32; 3] = std::array::from_fn(|k| p[k] - self.center[k]);
        let direction = match self.mode {
            SCATTER_AXIS => {
                let side: f32 = (0..3).map(|k| from_center[k] * self.axis[k]).sum();
                if side < 0.0 { self.axis.map(|a| -a) } else { self.axis }
            }
            SCATTER_RANDOM => random_direction(h[1]),
            // A point on the center has no radial direction: it gets a random one.
            _ => unit(from_center).unwrap_or_else(|| random_direction(h[1])),
        };
        let reach = t * self.distance * (1.0 - self.spread * unit_random(h[0], 1));
        let mut q: [f32; 3] = std::array::from_fn(|k| p[k] + direction[k] * reach);
        // Constant acceleration.
        q[1] -= self.gravity * t * t;
        q
    }
}

/// Uniform direction on the sphere from the two random numbers of a hash.
#[inline]
fn random_direction(h: u32) -> [f32; 3] {
    let y = 2.0 * unit_random(h, 0) - 1.0;
    let r = (1.0 - y * y).max(0.0).sqrt();
    let (sin, cos) = (TAU * unit_random(h, 1)).sin_cos();
    [r * cos, y, r * sin]
}

/// Unit vector along `v`, `None` for a (nearly) zero vector.
#[inline]
pub(crate) fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (n > 1e-9).then(|| v.map(|x| x / n))
}

/// Applies a scatter to all the points of `g` (a mesh comes out as a point cloud; the input
/// itself at amount 0).
pub(crate) fn scatter(mover: &mut Mover, g: &Geometry, s: &Scatter) -> Geometry {
    if s.amount <= 0.0 {
        return pass_through(g);
    }
    mover.move_points(g, s.shrink, s.fade, |first, block| s.moved(first, block), |i| s.progress_of(i as u32))
}

// ---------------------------------------------------------------------------------------------
// Color

/// Most stops of a gradient.
pub const MAX_GRADIENT_STOPS: usize = 8;

/// What a gradient is applied to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measure {
    Height,
    Distance([f32; 3]),
    /// Signed position along a unit direction.
    Along([f32; 3]),
}

impl Measure {
    pub fn of(&self, p: [f32; 3]) -> f32 {
        match *self {
            Measure::Height => p[1],
            Measure::Distance(c) => {
                let d: [f32; 3] = std::array::from_fn(|k| p[k] - c[k]);
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            }
            Measure::Along(d) => p[0] * d[0] + p[1] * d[1] + p[2] * d[2],
        }
    }
}

/// How the source color is combined with the original one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Replace,
    Multiply,
    Add,
}

/// Blend of a source color into the color of a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorBlend {
    pub mode: BlendMode,
    /// Share of the blended color, in `[0, 1]`, weighed by the alpha of the source color.
    pub mix: f32,
    /// Multiplies the alpha of the points (the opacity of the splats), in `[0, 1]`.
    pub alpha: f32,
}

impl ColorBlend {
    /// New `(rgb, alpha)` of a point of color `original` whose source color is `source`; `rgb`
    /// is `None` when the color is left alone.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn apply(&self, original: [f32; 4], source: Option<[f32; 4]>) -> (Option<[f32; 3]>, f32) {
        let alpha = original[3] * self.alpha;
        let Some(s) = source else { return (None, alpha) };
        let t = self.mix * s[3].clamp(0.0, 1.0);
        // Not `<= 0.0`: a NaN must not repaint either.
        if !(t > 0.0) {
            return (None, alpha);
        }
        let rgb = std::array::from_fn(|k| {
            let o = original[k];
            let blended = match self.mode {
                BlendMode::Multiply => o * s[k],
                BlendMode::Add => o + s[k],
                BlendMode::Replace => s[k],
            };
            (o + (blended - o) * t).clamp(0.0, 1.0)
        });
        (Some(rgb), alpha)
    }
}

/// Where the source color of a point comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColorSource {
    Gradient {
        measure: Measure,
        /// `(position, color)`, sorted by position; the first `stop_count` are used.
        stops: [(f32, [f32; 4]); MAX_GRADIENT_STOPS],
        stop_count: usize,
        /// `(min, max)` of the measure mapped to the gradient (always resolved: an automatic
        /// range is measured by the node).
        range: (f32, f32),
    },
    Solid([f32; 4]),
}

impl ColorSource {
    /// Gradient over `measure` from sorted `stops` (at most [`MAX_GRADIENT_STOPS`] are kept, at
    /// least one is needed).
    pub fn gradient(measure: Measure, stops: &[(f32, [f32; 4])], range: (f32, f32)) -> Self {
        let mut fixed = [(0.0, [0.0; 4]); MAX_GRADIENT_STOPS];
        let stop_count = stops.len().min(MAX_GRADIENT_STOPS);
        fixed[..stop_count].copy_from_slice(&stops[..stop_count]);
        ColorSource::Gradient { measure, stops: fixed, stop_count, range }
    }

    /// Source color at the position `p`.
    pub fn color_at(&self, p: [f32; 3]) -> [f32; 4] {
        match self {
            ColorSource::Solid(c) => *c,
            ColorSource::Gradient { measure, stops, stop_count, range } => {
                gradient(&stops[..(*stop_count).clamp(1, MAX_GRADIENT_STOPS)], normalized(measure.of(p), range.0, range.1))
            }
        }
    }
}

/// Recoloring of `geometry.points_color` (gradient or solid color).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorDeform {
    pub source: ColorSource,
    pub blend: ColorBlend,
    /// A repainted splat loses its view-dependent terms.
    pub clear_view_dependent: bool,
}

impl ColorDeform {
    /// New `(rgb, alpha)` of a point at `position` of color `original` (see [`ColorBlend::apply`]).
    pub fn paint(&self, position: [f32; 3], original: [f32; 4]) -> (Option<[f32; 3]>, f32) {
        self.blend.apply(original, Some(self.source.color_at(position)))
    }

    /// Recolors all the points of `g` (the triangles are kept, see [`points::recolor`]).
    pub fn apply(&self, g: &Geometry) -> Geometry {
        points::recolor(g, self.clear_view_dependent, |p| self.paint(p.position, p.color))
    }
}

/// Smallest and largest finite value of `f` over the positions of the points of `g` (its mesh
/// vertices and splats as they are, deformers NOT applied); `(0, 0)` without any.
pub fn extent(g: &Geometry, f: impl Fn([f32; 3]) -> f32) -> (f32, f32) {
    let splats = g.splats.as_deref().map_or(&[][..], |s| &s.positions);
    let values = g.mesh.vertices.iter().map(|v| v.position).chain(splats.iter().copied()).map(f);
    let (lo, hi) = values.filter(|v| v.is_finite()).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if lo <= hi { (lo, hi) } else { (0.0, 0.0) }
}

/// Most points that [`sampled_extent`] deforms.
pub const RANGE_SAMPLE_POINTS: usize = 4_096;

/// [`extent`] of `f` over the points of `g` once its deformers are applied, measured on a fixed
/// sample rather than on every point: at most [`RANGE_SAMPLE_POINTS`] points, evenly spread over
/// the vertices then the splats of `g`, each keeping its index so that the random numbers of its
/// deformers are those of the whole cloud. Its cost does not grow with the number of points, so
/// it can be measured every frame. `(0, 0)` without any finite value.
pub fn sampled_extent(g: &Geometry, f: impl Fn([f32; 3]) -> f32) -> (f32, f32) {
    let n = g.vertex_count() + g.splats.as_ref().map_or(0, |s| s.len());
    let count = n.min(RANGE_SAMPLE_POINTS);
    let mut sample: Vec<DeformedPoint> = (0..count).filter_map(|k| raw_point(g, k * n / count)).collect();
    deform_points(&g.deformers, &mut sample);
    let values = sample.iter().map(|p| f(p.position)).filter(|v| v.is_finite());
    let (lo, hi) = values.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if lo <= hi { (lo, hi) } else { (0.0, 0.0) }
}

/// Position of `v` between `lo` (0) and `hi` (1), clamped; a step at `lo` if they are equal.
/// `lo > hi` reverses the direction.
pub fn normalized(v: f32, lo: f32, hi: f32) -> f32 {
    if (hi - lo).abs() <= f32::EPSILON * lo.abs().max(1.0) {
        return if v > lo { 1.0 } else { 0.0 };
    }
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// Color of the gradient at `t`; the end colors extend beyond the end stops.
pub fn gradient(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    let next = stops.partition_point(|s| s.0 <= t);
    if next == 0 {
        return stops[0].1;
    }
    let Some(&(end, b)) = stops.get(next) else { return stops[next - 1].1 };
    let (start, a) = stops[next - 1];
    // `start <= t < end`, so the span is positive.
    let k = (t - start) / (end - start);
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k)
}

// ---------------------------------------------------------------------------------------------
// Wave

/// Smallest wavelength and ring width of a wave: avoids a division by zero, on the CPU and on the
/// GPU.
pub const WAVE_MIN_LENGTH: f32 = 1e-6;

/// Shape of a wave: rings around a center, or a sine along an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveShape {
    Radial,
    Plane,
}

/// Wave of `geometry.deform` (its mode "Onde"): each point moves along a direction by the
/// amplitude times the profile of the wave at its place, at the time of the evaluation. The
/// profile is a train of sine waves, or a single ring when `impulse` is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    pub shape: WaveShape,
    /// Center of the rings (radial shape). For the plane shape, the wave is measured from the
    /// plane through this point, orthogonal to `axis`.
    pub center: [f32; 3],
    /// Unit propagation axis of the plane shape (not used by the radial shape).
    pub axis: [f32; 3],
    /// Unit displacement direction. The zero vector means: radial from the center (radial
    /// shape), or along `axis` (plane shape).
    pub direction: [f32; 3],
    /// Distance between two crests of a train, or the period of the sine.
    pub wavelength: f32,
    /// Phase in radians (a phase of `2 pi` is one wavelength).
    pub phase: f32,
    /// Propagation speed, in units per second.
    pub speed: f32,
    /// Displacement at the crests, before attenuation.
    pub amplitude: f32,
    /// Loss of amplitude per unit of distance from the center (0: no attenuation).
    pub attenuation: f32,
    /// True: a single ring of total width `ring_width` (a raised cosine) instead of a train.
    pub impulse: bool,
    pub ring_width: f32,
    /// Time in seconds, used by the speed.
    pub time: f32,
}

impl Wave {
    /// True if no point moves.
    pub fn is_identity(&self) -> bool {
        self.amplitude == 0.0
    }

    /// True if the result changes with time.
    pub fn is_animated(&self) -> bool {
        !self.is_identity() && self.speed != 0.0
    }

    /// Displacement of the point at `p` (local space of the mesh). The reference of the GPU
    /// port (see [`crate::deform_gpu`]).
    pub fn displacement(&self, p: [f32; 3]) -> [f32; 3] {
        let rel: [f32; 3] = std::array::from_fn(|k| p[k] - self.center[k]);
        let distance = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
        // Coordinate of the point along the propagation: its distance, or its position on the axis.
        let along = match self.shape {
            WaveShape::Radial => distance,
            WaveShape::Plane => rel[0] * self.axis[0] + rel[1] * self.axis[1] + rel[2] * self.axis[2],
        };
        let front = along - self.speed * self.time;
        let wavelength = self.wavelength.max(WAVE_MIN_LENGTH);
        let profile = if self.impulse {
            let u = (front + self.phase * wavelength / TAU) / self.ring_width.max(WAVE_MIN_LENGTH);
            if u.abs() < 0.5 { 0.5 + 0.5 * (TAU * u).cos() } else { 0.0 }
        } else {
            (TAU * front / wavelength + self.phase).sin()
        };
        let attenuation = (-self.attenuation * distance).exp();
        let direction = if self.direction == [0.0; 3] {
            match self.shape {
                WaveShape::Radial if distance > 1e-9 => rel.map(|x| x / distance),
                WaveShape::Radial => [0.0; 3],
                WaveShape::Plane => self.axis,
            }
        } else {
            self.direction
        };
        let amount = self.amplitude * profile * attenuation;
        direction.map(|d| d * amount)
    }

    /// New positions of a block of points (see [`Wave::displacement`]).
    #[inline]
    pub(crate) fn moved(&self, block: &Block) -> Block {
        block.map(|p| {
            let d = self.displacement(p);
            std::array::from_fn(|k| p[k] + d[k])
        })
    }
}

/// Applies a wave to all the points of `g` (a mesh comes out as a point cloud; the input itself
/// without displacement).
pub(crate) fn wave(mover: &mut Mover, g: &Geometry, w: &Wave) -> Geometry {
    if w.is_identity() {
        return pass_through(g);
    }
    mover.move_points(g, 0.0, 0.0, |_, block| w.moved(block), |_| 0.0)
}

// ---------------------------------------------------------------------------------------------
// Deformers

/// One recorded point edit, with fully resolved values.
#[derive(Debug, Clone, PartialEq)]
pub enum Deformer {
    /// Noise at the time of the evaluation of the node.
    Noise { noise: PointsNoise, time: f32 },
    Scatter(Scatter),
    Color(ColorDeform),
    /// Wave of `geometry.deform` (its time is in the wave itself).
    Wave(Wave),
}

/// A point as a deformer sees it (see [`Deformer::apply_point`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeformedPoint {
    /// Index among all the points of the geometry (vertices first, then splats).
    pub index: u32,
    /// Local space of the mesh.
    pub position: [f32; 3],
    /// Linear RGBA (for a splat: view-independent color and opacity).
    pub color: [f32; 4],
    /// Factor of the scale of a splat (1 for a vertex, unused).
    pub scale: f32,
    /// A color deformer with `clear_view_dependent` repainted the point: its view-dependent
    /// terms are gone (see [`points::recolor`]).
    pub cleared: bool,
}

impl Deformer {
    /// Applies the deformer to all the points of `g` on the CPU, with the algorithms of the
    /// nodes: noise and scatter turn a mesh into a point cloud, the color keeps its triangles.
    /// The deformers of `g` itself are ignored (and carried over by some paths): see [`bake`].
    pub fn apply(&self, g: &Geometry) -> Geometry {
        match self {
            Deformer::Noise { noise, time } => displace(&mut Mover::default(), g, noise, *time),
            Deformer::Scatter(s) => scatter(&mut Mover::default(), g, s),
            Deformer::Color(c) => c.apply(g),
            Deformer::Wave(w) => wave(&mut Mover::default(), g, w),
        }
    }

    /// Applies the deformer to one point: the per-point reference of [`Deformer::apply`] (same
    /// result up to the float rounding), for the GPU port.
    pub fn apply_point(&self, p: &mut DeformedPoint) {
        self.apply_block(std::slice::from_mut(p));
    }

    /// Applies the deformer to at most [`BLOCK`] points of any indices, computed together.
    #[inline]
    fn apply_block(&self, points: &mut [DeformedPoint]) {
        debug_assert!(points.len() <= BLOCK);
        // A short block is padded: the lanes do not depend on each other.
        let positions = |points: &[DeformedPoint]| -> Block { std::array::from_fn(|i| points.get(i).map_or([0.0; 3], |p| p.position)) };
        match self {
            Deformer::Noise { noise, time } => {
                if !noise.is_identity() {
                    let moved = noise.moved(&positions(points), time * noise.speed);
                    for (p, q) in points.iter_mut().zip(moved) {
                        p.position = q;
                    }
                }
            }
            Deformer::Scatter(s) => {
                if s.amount > 0.0 {
                    let indices = std::array::from_fn(|i| points.get(i).map_or(0, |p| p.index));
                    let moved = s.moved_at(&indices, &positions(points));
                    for (p, q) in points.iter_mut().zip(moved) {
                        p.position = q;
                        let t = s.progress_of(p.index);
                        p.scale *= (1.0 - s.shrink * t).clamp(0.0, 1.0);
                        p.color[3] *= (1.0 - s.fade * t).clamp(0.0, 1.0);
                    }
                }
            }
            Deformer::Color(c) => {
                for p in points {
                    let (rgb, alpha) = c.paint(p.position, p.color);
                    if let Some(rgb) = rgb {
                        p.color[..3].copy_from_slice(&rgb);
                        p.cleared |= c.clear_view_dependent;
                    }
                    p.color[3] = alpha;
                }
            }
            Deformer::Wave(w) => {
                if !w.is_identity() {
                    let moved = w.moved(&positions(points));
                    for (p, q) in points.iter_mut().zip(moved) {
                        p.position = q;
                    }
                }
            }
        }
    }
}

/// Applies a whole stack to one point, in order (see [`Deformer::apply_point`]).
pub fn deform_point(stack: &[Deformer], p: &mut DeformedPoint) {
    deform_block(stack, std::slice::from_mut(p));
}

fn deform_block(stack: &[Deformer], points: &mut [DeformedPoint]) {
    for d in stack {
        d.apply_block(points);
    }
}

/// Points per thread under which [`deform_points`] does not use one more thread.
const POINTS_PER_THREAD: usize = 8_192;

/// [`deform_point`] on each of `points` (copied by blocks: the slice itself is not changed),
/// on the calling thread, handing each result to `emit` in order. For the previews, which redo
/// a small sample every frame: neither a copy of the sample nor a thread per frame.
pub fn for_each_deformed(stack: &[Deformer], points: &[DeformedPoint], mut emit: impl FnMut(&DeformedPoint)) {
    let mut block = [DeformedPoint { index: 0, position: [0.0; 3], color: [0.0; 4], scale: 1.0, cleared: false }; BLOCK];
    for part in points.chunks(BLOCK) {
        let lanes = &mut block[..part.len()];
        lanes.copy_from_slice(part);
        deform_block(stack, lanes);
        lanes.iter().for_each(&mut emit);
    }
}

/// [`deform_point`] on many points of any indices (a sample of a geometry): computed by blocks,
/// on a few threads for large samples.
pub fn deform_points(stack: &[Deformer], points: &mut [DeformedPoint]) {
    if stack.is_empty() {
        return;
    }
    let run = |part: &mut [DeformedPoint]| part.chunks_mut(BLOCK).for_each(|block| deform_block(stack, block));
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
    let threads = cores.min(points.len() / POINTS_PER_THREAD).max(1);
    if threads == 1 {
        return run(points);
    }
    let size = points.len().div_ceil(threads).next_multiple_of(BLOCK);
    std::thread::scope(|scope| {
        let mut parts = points.chunks_mut(size);
        // The calling thread takes the first part.
        let own = parts.next();
        for part in parts {
            scope.spawn(move || run(part));
        }
        if let Some(part) = own {
            run(part);
        }
    });
}

/// The point `index` of `g` before its deformers (`None` if out of range).
pub fn raw_point(g: &Geometry, index: usize) -> Option<DeformedPoint> {
    let p = points::point(g, index)?;
    Some(DeformedPoint { index: index as u32, position: p.position, color: p.color, scale: 1.0, cleared: false })
}

/// The stack of `g` applied on the CPU: a geometry without deformers (see [`Geometry::baked`],
/// which caches it). When `g` was derived from a source geometry whose stack is a prefix of
/// its own, the baked source is reused and only the remaining deformers are applied.
pub(crate) fn bake(g: &Geometry) -> Geometry {
    let (done, mut current) = match g.bake_source() {
        Some(source) if is_prefix(&source.deformers, &g.deformers) => {
            let baked = source.baked_ref();
            (source.deformers.len(), restyled(g, baked.mesh.clone(), baked.splats.clone()))
        }
        _ => (0, restyled(g, g.mesh.clone(), g.splats.clone())),
    };
    for d in &g.deformers[done..] {
        current = d.apply(&current);
    }
    current
}

fn is_prefix(a: &Rc<[Deformer]>, b: &Rc<[Deformer]>) -> bool {
    Rc::ptr_eq(a, b) || (a.len() <= b.len() && a.iter().zip(b.iter()).all(|(x, y)| x == y))
}

/// `g` without deformers, with other points.
fn restyled(g: &Geometry, mesh: Rc<Mesh>, splats: Option<Rc<crate::splats::SplatCloud>>) -> Geometry {
    let mut out = Geometry::with_instances(mesh, g.instances.clone());
    out.share_instance_buffer(g);
    out.material = g.material.clone();
    out.light = g.light;
    out.shape = g.shape.clone();
    out.splats = splats;
    out.particles = g.particles.clone();
    out
}

/// Point cloud version of the meshes received by a noise or scatter node, converted once and
/// reused while the input mesh stays the same (those nodes output a point cloud, like the
/// baked result).
#[derive(Default)]
pub(crate) struct PointCloudCache {
    last: Option<(Rc<Mesh>, Rc<Mesh>)>,
}

impl PointCloudCache {
    /// `mesh` itself if it has no triangles, its vertices as a point cloud otherwise.
    pub(crate) fn of(&mut self, mesh: &Rc<Mesh>) -> Rc<Mesh> {
        if mesh.indices.is_empty() {
            self.last = None;
            return mesh.clone();
        }
        if let Some((source, points)) = &self.last
            && Rc::ptr_eq(source, mesh)
        {
            return points.clone();
        }
        let colors = mesh.vertex_colors().map(<[_]>::to_vec);
        let points = Rc::new(Mesh::points(mesh.vertices.clone(), colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()));
        self.last = Some((mesh.clone(), points.clone()));
        points
    }
}

#[cfg(test)]
mod tests {
    use super::motion::fixtures::{cloud, splats};
    use super::*;
    use crate::geometry::{Instance, Vertex, cube, translation};

    fn noise() -> Deformer {
        Deformer::Noise {
            noise: PointsNoise { curl: true, amplitude: 0.5, frequency: 1.3, speed: 1.0, seed: 4, axis_amount: [1.0; 3], octaves: 2 },
            time: 0.7,
        }
    }

    fn scattered() -> Deformer {
        Deformer::Scatter(Scatter {
            amount: 0.6,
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
            fade: 0.5,
        })
    }

    fn colored() -> Deformer {
        let stops = [(0.0, [0.0, 0.0, 1.0, 1.0]), (1.0, [1.0, 0.0, 0.0, 1.0])];
        Deformer::Color(ColorDeform {
            source: ColorSource::gradient(Measure::Height, &stops, (-1.0, 1.0)),
            blend: ColorBlend { mode: BlendMode::Replace, mix: 0.8, alpha: 0.5 },
            clear_view_dependent: true,
        })
    }

    /// 300 points and 200 splats of degree 1, two instances.
    fn mixed() -> Rc<Geometry> {
        let mut g = splats(200, 1);
        g.mesh = cloud(300).mesh;
        Rc::new(g.with_other_instances(vec![Instance::identity(), Instance { matrix: translation([3.0, 0.0, 0.0]), color: [1.0; 4], ..Instance::identity() }]))
    }

    #[test]
    fn pcg_hash_matches_reference_values() {
        // Reference values of the published PCG hash: the WGSL port must give the same ones.
        assert_eq!(pcg_hash(0), 129_708_002);
        assert_eq!(pcg_hash(1), 2_831_084_092);
        assert_eq!(pcg_hash(123_456_789), 4_272_394_698);
        assert_ne!(point_hash(7, 42), point_hash(8, 42));
        assert_ne!(point_hash(7, 42), point_hash(7, 43));
        let n = 20_000u32;
        let mean = (0..n).map(|i| unit_random(point_hash(3, i), 0) as f64).sum::<f64>() / n as f64;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
        let high = (0..n).map(|i| unit_random(point_hash(3, i), 1) as f64).sum::<f64>() / n as f64;
        assert!((high - 0.5).abs() < 0.02, "{high}");
    }

    #[test]
    fn a_geometry_without_deformers_bakes_to_itself() {
        let g = Rc::new(Geometry::from_mesh(cube([1.0; 3], 1)));
        assert!(Rc::ptr_eq(&g.baked(), &g));
    }

    #[test]
    fn the_bake_applies_the_stack_once_and_in_order() {
        let g = mixed();
        let stack = [noise(), scattered(), colored()];
        let deformed = Rc::new(stack.iter().fold(g.passed_through(), |acc, d| {
            let acc = Rc::new(acc);
            acc.with_deformer(acc.mesh.clone(), d.clone())
        }));
        assert_eq!(deformed.deformers.len(), 3);
        assert!(Rc::ptr_eq(&deformed.mesh, &g.mesh), "the points are shared, not rewritten");
        let baked = deformed.baked();
        assert!(Rc::ptr_eq(&baked, &deformed.baked()), "computed once");
        assert!(baked.deformers.is_empty());
        assert_eq!(baked.instances, g.instances);
        // Same as applying the deformers one after the other.
        let mut expected = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).with_splats(g.splats.clone());
        for d in &stack {
            expected = d.apply(&expected);
        }
        assert_eq!(points::positions(&baked), points::positions(&expected));
        assert_eq!(points::colors(&baked), points::colors(&expected));
        assert_eq!(baked.splats.as_ref().unwrap().scales, expected.splats.as_ref().unwrap().scales);
        // Without the chain of sources, the bake gives the same result from scratch.
        let mut lone = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).with_splats(g.splats.clone());
        lone.deformers = deformed.deformers.clone();
        let lone = Rc::new(lone);
        assert_eq!(points::positions(&lone.baked()), points::positions(&baked));
    }

    #[test]
    fn the_per_point_reference_matches_the_bake() {
        let g = mixed();
        let stack = [noise(), scattered(), colored()];
        let mut lone = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).with_splats(g.splats.clone());
        lone.deformers = stack.to_vec().into();
        let lone = Rc::new(lone);
        let baked = lone.baked();
        let vertices = g.vertex_count();
        for i in 0..points::count(&g) {
            let mut p = raw_point(&g, i).unwrap();
            deform_point(&stack, &mut p);
            let b = points::point(&baked, i).unwrap();
            for k in 0..3 {
                assert!((p.position[k] - b.position[k]).abs() < 1e-5, "point {i}: {:?} != {:?}", p.position, b.position);
            }
            for k in 0..4 {
                assert!((p.color[k] - b.color[k]).abs() < 2e-3, "point {i}: {:?} != {:?}", p.color, b.color);
            }
            if i >= vertices {
                let (before, after) = (g.splats.as_ref().unwrap(), baked.splats.as_ref().unwrap());
                let j = i - vertices;
                assert!((before.scales[j][0] * p.scale - after.scales[j][0]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn a_color_deformer_keeps_the_triangles() {
        let g = Rc::new(Geometry::from_mesh(cube([1.0; 3], 1)));
        let out = Rc::new(g.with_deformer(g.mesh.clone(), colored()));
        let baked = out.baked();
        assert_eq!(baked.mesh.indices, g.mesh.indices);
        assert_eq!(baked.mesh.vertex_colors().unwrap().len(), 24);
        assert!(baked.mesh.vertex_colors().unwrap().iter().all(|c| c[3] == 0.5));
    }

    #[test]
    fn the_point_cloud_cache_converts_a_mesh_once() {
        let mut cache = PointCloudCache::default();
        let mesh = Rc::new(cube([1.0; 3], 2));
        let a = cache.of(&mesh);
        assert!(a.is_point_cloud());
        assert_eq!(a.vertices, mesh.vertices);
        assert!(Rc::ptr_eq(&a, &cache.of(&mesh)));
        let points = Rc::new(Mesh::points(vec![Vertex::default(); 3], None));
        assert!(Rc::ptr_eq(&points, &cache.of(&points)));
    }

    #[test]
    fn the_gradient_has_up_to_eight_stops() {
        let stops: Vec<(f32, [f32; 4])> = (0..10).map(|k| (k as f32 / 9.0, [k as f32 / 9.0, 0.0, 0.0, 1.0])).collect();
        let source = ColorSource::gradient(Measure::Height, &stops, (0.0, 1.0));
        let ColorSource::Gradient { stop_count, .. } = source else { unreachable!() };
        assert_eq!(stop_count, MAX_GRADIENT_STOPS);
        // Beyond the last kept stop, its color.
        assert_eq!(source.color_at([0.0, 1.0, 0.0])[0], 7.0 / 9.0);
        assert!((source.color_at([0.0, 0.5, 0.0])[0] - 0.5).abs() < 1e-6);
    }
}
