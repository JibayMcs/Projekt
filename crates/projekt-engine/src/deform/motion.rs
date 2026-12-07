//! Building blocks of the point motion deformers ([`super::PointsNoise`] and [`super::Scatter`],
//! produced by `geometry.points_noise` and `geometry.points_scatter`):
//!
//! - [`Mover`]: new positions for all the points (mesh vertices and splats, with the
//!   conventions of [`crate::points`]), with an optional shrink and fade. These nodes are
//!   recomputed on every frame, so all the output arrays, copies included, are filled on
//!   several threads, and the splat arrays of past frames are reused.
//! - [`value_noise`]: a seeded 3D value noise with three channels and its analytic gradient,
//!   computed on blocks of points, cheap enough to be sampled several times per point on a
//!   million points.

use std::mem::MaybeUninit;
use std::rc::{Rc, Weak};

use super::lattice_hash;
use crate::geometry::{Geometry, Mesh, Vertex};
use crate::points::{PARALLEL_THRESHOLD, parallel_map};
use crate::splats::SplatCloud;

/// A past output of splats, kept to be written over once nobody else reads it.
struct Spare {
    /// The input it was computed from. Weak: an upstream node can still recycle it.
    source: Weak<SplatCloud>,
    output: Rc<SplatCloud>,
    scaled: bool,
    faded: bool,
}

/// Moves the points of the successive frames of one node.
///
/// A moving cloud of splats of degree 3 weighs about 240 bytes per splat, of which only the
/// positions change: allocating and copying all of it on every frame is too slow. The last two
/// outputs are therefore kept. When a new frame is computed, the engine and the nodes
/// downstream still read the last one, but the one before is free again: its arrays are
/// overwritten, and those that still hold the right values (same input) are left alone.
#[derive(Default)]
pub(crate) struct Mover {
    /// Oldest first.
    spares: Vec<Spare>,
}

impl Mover {
    /// Moves every point: `position(first, block)` gives the new positions (local space) of
    /// the points `first..first + BLOCK` (the last block may be padded with zeros). The progress
    /// `progress(index)` of a point, in `[0, 1]`, multiplies the scale of a splat by
    /// `1 - shrink * progress` and the alpha of a point (the opacity of a splat) by
    /// `1 - fade * progress`. A mesh comes out as a point cloud.
    pub(crate) fn move_points(
        &mut self,
        g: &Geometry,
        shrink: f32,
        fade: f32,
        position: impl Fn(usize, &Block) -> Block + Sync,
        progress: impl Fn(usize) -> f32 + Sync,
    ) -> Geometry {
        let mesh = &g.mesh;
        let factor = |k: f32, i: usize| (1.0 - k * progress(i)).clamp(0.0, 1.0);
        let vertices = collect_moved(&mesh.vertices, |v| v.position, 0, &position, |v, p| Vertex { position: p, ..*v });
        let colors = match mesh.vertex_colors() {
            Some(c) if fade > 0.0 => Some(parallel_map(c, |i, c| [c[0], c[1], c[2], c[3] * factor(fade, i)])),
            Some(c) => Some(copy(c)),
            None if fade > 0.0 => Some(parallel_map(&mesh.vertices, |i, _| [1.0, 1.0, 1.0, factor(fade, i)])),
            None => None,
        };
        let splats = g.splats.as_ref().map(|source| {
            let s: &SplatCloud = source;
            let base = mesh.vertices.len();
            let scale = |i: usize| {
                let k = factor(shrink, base + i);
                s.scales[i].map(|x| x * k)
            };
            let opacity = |i: usize| s.opacities[i] * factor(fade, base + i);
            let (scaled, faded) = (shrink > 0.0, fade > 0.0);
            let output = match self.recycle(s) {
                Some((mut out, spare)) => {
                    let same = std::ptr::eq(spare.source.as_ptr(), s) && spare.source.strong_count() > 0;
                    parallel_parts(&mut out.positions, |first, part| {
                        move_part(&s.positions, |p| *p, first, base, &position, part, |_, p| p);
                    });
                    if scaled {
                        parallel_fill(&mut out.scales, scale);
                    } else if spare.scaled || !same {
                        parallel_fill(&mut out.scales, |i| s.scales[i]);
                    }
                    if faded {
                        parallel_fill(&mut out.opacities, opacity);
                    } else if spare.faded || !same {
                        parallel_fill(&mut out.opacities, |i| s.opacities[i]);
                    }
                    if !same {
                        parallel_fill(&mut out.rotations, |i| s.rotations[i]);
                        parallel_fill(&mut out.dc, |i| s.dc[i]);
                        match s.rest_len() {
                            0 => {}
                            9 => copy_rows_into::<9>(&mut out.rest, &s.rest),
                            24 => copy_rows_into::<24>(&mut out.rest, &s.rest),
                            _ => copy_rows_into::<45>(&mut out.rest, &s.rest),
                        }
                    }
                    out
                }
                None => SplatCloud {
                    sh_degree: s.sh_degree,
                    positions: collect_moved(&s.positions, |p| *p, base, &position, |_, p| p),
                    scales: if scaled { parallel_map(&s.scales, |i, _| scale(i)) } else { copy(&s.scales) },
                    rotations: copy(&s.rotations),
                    opacities: if faded { parallel_map(&s.opacities, |i, _| opacity(i)) } else { copy(&s.opacities) },
                    dc: copy(&s.dc),
                    rest: match s.rest_len() {
                        0 => Vec::new(),
                        9 => copy_rows::<9>(&s.rest),
                        24 => copy_rows::<24>(&s.rest),
                        _ => copy_rows::<45>(&s.rest),
                    },
                },
            };
            let output = Rc::new(output);
            self.spares.push(Spare { source: Rc::downgrade(source), output: output.clone(), scaled, faded });
            output
        });
        let mesh = Mesh::points(vertices, colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone());
        let mut out = Geometry::with_instances(Rc::new(mesh), g.instances.clone()).inheriting_from(g);
        out.splats = splats;
        out
    }

    /// Takes back the arrays of a past output shaped like `s` that only this node still holds,
    /// and leaves room for the output to come.
    fn recycle(&mut self, s: &SplatCloud) -> Option<(SplatCloud, Spare)> {
        self.spares.retain(|p| p.output.len() == s.len() && p.output.sh_degree == s.sh_degree);
        let free = self.spares.iter().position(|p| Rc::strong_count(&p.output) == 1);
        if let Some(i) = free {
            let mut spare = self.spares.remove(i);
            // Unlike `get_mut`, works while a node downstream holds a weak reference.
            let output = Rc::try_unwrap(std::mem::take(&mut spare.output)).ok()?;
            return Some((output, spare));
        }
        if self.spares.len() >= 2 {
            self.spares.remove(0);
        }
        None
    }
}

/// The input as it is (a `Geometry` is not `Clone`): the mesh, with its triangles and its GPU
/// buffers, and the splats are shared.
pub(crate) fn pass_through(g: &Geometry) -> Geometry {
    let mut out = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).inheriting_from(g);
    out.shape = g.shape.clone();
    out
}

fn copy<T: Copy + Send + Sync>(src: &[T]) -> Vec<T> {
    parallel_map(src, |_, x| *x)
}

/// `f(first, part)` on consecutive parts of `dst` that cover it, `first` being the index of the
/// first item of the part. The parts start on a multiple of [`BLOCK`] and, from
/// [`PARALLEL_THRESHOLD`] items on, run on several threads.
fn parallel_parts<T: Send>(dst: &mut [T], f: impl Fn(usize, &mut [T]) + Sync) {
    let n = dst.len();
    let threads = if n < PARALLEL_THRESHOLD { 1 } else { std::thread::available_parallelism().map_or(1, |c| c.get()) };
    if threads <= 1 {
        return f(0, dst);
    }
    let chunk = n.div_ceil(threads).next_multiple_of(BLOCK);
    let f = &f;
    std::thread::scope(|scope| {
        for (k, part) in dst.chunks_mut(chunk).enumerate() {
            scope.spawn(move || f(k * chunk, part));
        }
    });
}

/// `dst[i] = f(i)`, on several threads for large arrays (like [`parallel_map`], in place).
fn parallel_fill<T: Send>(dst: &mut [T], f: impl Fn(usize) -> T + Sync) {
    parallel_parts(dst, |first, part| {
        for (j, d) in part.iter_mut().enumerate() {
            *d = f(first + j);
        }
    });
}

/// Writes the part of the moved `items` that starts at `first` into `dst`: the positions are
/// read with `read`, moved block by block (`base` is the point index of `items[0]`) and turned
/// into outputs with `write`.
fn move_part<T, D>(
    items: &[T],
    read: impl Fn(&T) -> [f32; 3],
    first: usize,
    base: usize,
    position: &impl Fn(usize, &Block) -> Block,
    dst: &mut [D],
    write: impl Fn(&T, [f32; 3]) -> D,
) {
    let items = &items[first..first + dst.len()];
    for (k, (src, out)) in items.chunks(BLOCK).zip(dst.chunks_mut(BLOCK)).enumerate() {
        let mut block = [[0.0; 3]; BLOCK];
        for (p, item) in block.iter_mut().zip(src) {
            *p = read(item);
        }
        let moved = position(base + first + k * BLOCK, &block);
        for ((d, item), p) in out.iter_mut().zip(src).zip(moved) {
            *d = write(item, p);
        }
    }
}

/// New array of the moved `items` (see [`move_part`]).
fn collect_moved<T: Sync, D: Send + Copy>(
    items: &[T],
    read: impl Fn(&T) -> [f32; 3] + Sync,
    base: usize,
    position: &(impl Fn(usize, &Block) -> Block + Sync),
    write: impl Fn(&T, [f32; 3]) -> D + Sync,
) -> Vec<D> {
    let n = items.len();
    let mut out: Vec<D> = Vec::with_capacity(n);
    parallel_parts(&mut out.spare_capacity_mut()[..n], |first, part| {
        move_part(items, &read, first, base, position, part, |item, p| MaybeUninit::new(write(item, p)));
    });
    // SAFETY: the parts cover the `n` first slots and `move_part` writes every slot of its part
    // (it checks that `items` is long enough); `parallel_parts` joined all the threads.
    unsafe { out.set_len(n) };
    out
}

fn copy_rows_into<const N: usize>(dst: &mut [f32], src: &[f32]) {
    let src = src.as_chunks::<N>().0;
    parallel_fill(dst.as_chunks_mut::<N>().0, |i| src[i]);
}

/// Copy of rows of `N` floats.
fn copy_rows<const N: usize>(src: &[f32]) -> Vec<f32> {
    copy(src.as_chunks::<N>().0).into_flattened()
}

// ---------------------------------------------------------------------------------------------
// Noise

/// Number of points whose noise is computed at once.
pub(crate) const BLOCK: usize = 8;

/// The positions of [`BLOCK`] consecutive points.
pub(crate) type Block = [[f32; 3]; BLOCK];

/// One number per point of a block, written so that it compiles to vector instructions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lanes(pub [f32; BLOCK]);

macro_rules! lanes_operator {
    ($operation:ident, $method:ident, $symbol:tt) => {
        impl std::ops::$operation for Lanes {
            type Output = Self;
            #[inline(always)]
            fn $method(self, o: Self) -> Self {
                Self(std::array::from_fn(|i| self.0[i] $symbol o.0[i]))
            }
        }
    };
}

lanes_operator!(Add, add, +);
lanes_operator!(Sub, sub, -);
lanes_operator!(Mul, mul, *);

impl Lanes {
    #[inline(always)]
    pub(crate) fn splat(x: f32) -> Self {
        Self([x; BLOCK])
    }
}

/// The coordinates of a block, one axis after the other.
#[inline(always)]
pub(crate) fn columns(block: &Block) -> [Lanes; 3] {
    std::array::from_fn(|axis| Lanes(std::array::from_fn(|i| block[i][axis])))
}

/// Three independent noise channels at the places of a block.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Noise {
    /// Value of each channel, in `[-1, 1]`.
    pub value: [Lanes; 3],
    /// `gradient[axis][channel]`: derivative of a channel along an axis.
    pub gradient: [[Lanes; 3]; 3],
}

impl Noise {
    /// Curl of the three channels seen as a vector potential: a divergence-free field.
    #[inline]
    pub(crate) fn curl(&self) -> [Lanes; 3] {
        let [dx, dy, dz] = self.gradient;
        [dy[2] - dz[1], dz[0] - dx[2], dx[1] - dy[0]]
    }
}

/// Integer and fractional parts. `f32::floor` is a library call on the baseline x86-64.
#[inline(always)]
fn split(x: Lanes) -> ([u32; BLOCK], Lanes) {
    // `as` saturates: far out of range (and for NaN) the noise is meaningless but defined.
    let cell: [i32; BLOCK] = std::array::from_fn(|i| {
        let t = x.0[i] as i32;
        t.wrapping_sub(i32::from(x.0[i] < t as f32))
    });
    (cell.map(|c| c as u32), Lanes(std::array::from_fn(|i| x.0[i] - cell[i] as f32)))
}

/// The three values of the lattice points of a block, from a single hash each (see
/// [`lattice_hash`]).
#[inline(always)]
fn lattice(x: &[u32; BLOCK], y: &[u32; BLOCK], z: &[u32; BLOCK], seed: u32) -> [Lanes; 3] {
    let mut out = [Lanes::splat(0.0); 3];
    for i in 0..BLOCK {
        let h = lattice_hash(x[i], y[i], z[i], seed);
        // 10, 11 and 11 bits of the hash, as signed numbers to convert them quickly.
        out[0].0[i] = (h & 0x3FF) as i32 as f32 * (2.0 / 1023.0) - 1.0;
        out[1].0[i] = ((h >> 10) & 0x7FF) as i32 as f32 * (2.0 / 2047.0) - 1.0;
        out[2].0[i] = (h >> 21) as i32 as f32 * (2.0 / 2047.0) - 1.0;
    }
    out
}

/// Value noise at the places `p` (see [`columns`]): the random values of the corners of each
/// cell, interpolated with the quintic curve `6t^5 - 15t^4 + 10t^3` (continuous second
/// derivative). Uses AVX2 when the processor has it, with the same results.
///
/// Only 32-bit integer operations and plain float arithmetic: the WGSL port gives the same
/// lattice values (see [`super::pcg_hash`]). The cell coordinates are multiplied by the
/// constants `X`, `Y`, `Z` below and the seed by `0x9E3779B9`, all wrapping.
pub(crate) fn value_noise(p: &[Lanes; 3], seed: u32) -> Noise {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2.
        return unsafe { value_noise_avx2(p, seed) };
    }
    value_noise_portable(p, seed)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn value_noise_avx2(p: &[Lanes; 3], seed: u32) -> Noise {
    value_noise_portable(p, seed)
}

#[inline(always)]
fn value_noise_portable(p: &[Lanes; 3], seed: u32) -> Noise {
    const X: u32 = 0x85EB_CA6B;
    const Y: u32 = 0xC2B2_AE35;
    const Z: u32 = 0x27D4_EB2F;
    let ((cx, fx), (cy, fy), (cz, fz)) = (split(p[0]), split(p[1]), split(p[2]));
    let k = Lanes::splat;
    let curve = |t: Lanes| t * t * t * (t * (t * k(6.0) - k(15.0)) + k(10.0));
    let slope = |t: Lanes| k(30.0) * t * t * (t * (t - k(2.0)) + k(1.0));
    let (u, v, w) = (curve(fx), curve(fy), curve(fz));
    let (du, dv, dw) = (slope(fx), slope(fy), slope(fz));
    let seed = seed.wrapping_mul(0x9E37_79B9);
    let x0 = cx.map(|c| c.wrapping_mul(X));
    let y0 = cy.map(|c| c.wrapping_mul(Y));
    let z0 = cz.map(|c| c.wrapping_mul(Z));
    let x1 = x0.map(|h| h.wrapping_add(X));
    let y1 = y0.map(|h| h.wrapping_add(Y));
    let z1 = z0.map(|h| h.wrapping_add(Z));
    let c000 = lattice(&x0, &y0, &z0, seed);
    let c100 = lattice(&x1, &y0, &z0, seed);
    let c010 = lattice(&x0, &y1, &z0, seed);
    let c110 = lattice(&x1, &y1, &z0, seed);
    let c001 = lattice(&x0, &y0, &z1, seed);
    let c101 = lattice(&x1, &y0, &z1, seed);
    let c011 = lattice(&x0, &y1, &z1, seed);
    let c111 = lattice(&x1, &y1, &z1, seed);
    let mut out = Noise { value: [k(0.0); 3], gradient: [[k(0.0); 3]; 3] };
    for n in 0..3 {
        // Polynomial form of the trilinear interpolation, differentiated term by term.
        let kx = c100[n] - c000[n];
        let ky = c010[n] - c000[n];
        let kz = c001[n] - c000[n];
        let kxy = c110[n] - c010[n] - kx;
        let kyz = c011[n] - c001[n] - ky;
        let kzx = c101[n] - c100[n] - kz;
        let kxyz = (c111[n] - c011[n]) - (c101[n] - c001[n]) - kxy;
        out.value[n] = c000[n] + u * (kx + v * kxy) + v * (ky + w * kyz) + w * (kz + u * kzx) + u * v * w * kxyz;
        out.gradient[0][n] = du * (kx + v * kxy + w * (kzx + v * kxyz));
        out.gradient[1][n] = dv * (ky + w * kyz + u * (kxy + w * kxyz));
        out.gradient[2][n] = dw * (kz + u * kzx + v * (kyz + u * kxyz));
    }
    out
}

/// Geometries shared by the tests of the point motion nodes.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    /// `n` points on a spiral around the origin.
    fn spiral(i: usize) -> [f32; 3] {
        let t = i as f32 * 0.37;
        let r = 0.2 + (i % 97) as f32 * 0.01;
        [r * t.cos(), (i % 31) as f32 * 0.07 - 1.0, r * t.sin()]
    }

    pub(crate) fn cloud(n: usize) -> Geometry {
        let vertices = (0..n).map(|i| Vertex { position: spiral(i), ..Default::default() }).collect();
        Geometry::from_mesh(Mesh::points(vertices, None))
    }

    pub(crate) fn splats(n: usize, degree: u8) -> Geometry {
        let mut s = SplatCloud::with_capacity(n, degree);
        for i in 0..n {
            s.push(spiral(i), [0.1, 0.2, 0.3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.1; 3], &[0.25; 45]);
        }
        Geometry::from_splats(s)
    }

    /// Prints the mean time of `f` on 1M points, on 1M splats without and with degree 3.
    /// The last output is kept alive while the next one is computed, as the engine does.
    pub(crate) fn time_one_million(name: &str, f: impl Fn(&mut Mover, &Geometry) -> Geometry) {
        let n = 1_000_000;
        for (kind, g) in [("points", cloud(n)), ("splats (degree 0)", splats(n, 0)), ("splats (degree 3)", splats(n, 3))] {
            let mut mover = Mover::default();
            let mut last = f(&mut mover, &g);
            let mut next = || drop(std::mem::replace(&mut last, std::hint::black_box(f(&mut mover, &g))));
            for _ in 0..3 {
                next();
            }
            let start = std::time::Instant::now();
            for _ in 0..20 {
                next();
            }
            println!("{name}, 1M {kind}: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn per_point(f: impl Fn(usize, [f32; 3]) -> [f32; 3] + Sync) -> impl Fn(usize, &Block) -> Block + Sync {
        move |first, block| std::array::from_fn(|i| f(first + i, block[i]))
    }

    /// Value, gradient and curl at one place, read from the lane `i` of a block.
    fn noise_at(p: [f32; 3], seed: u32) -> ([f32; 3], [[f32; 3]; 3], [f32; 3]) {
        let i = 5;
        let mut block = [[0.7; 3]; BLOCK];
        block[i] = p;
        let n = value_noise(&columns(&block), seed);
        (n.value.map(|l| l.0[i]), n.gradient.map(|g| g.map(|l| l.0[i])), n.curl().map(|l| l.0[i]))
    }

    #[test]
    fn the_gradient_of_the_noise_matches_finite_differences() {
        let h = 1e-3;
        for p in [[0.3, 1.7, -2.4], [-5.2, 0.45, 3.8], [10.6, -7.3, 0.2]] {
            let (value, gradient, _) = noise_at(p, 3);
            assert!(value.iter().all(|v| v.abs() <= 1.0001), "{value:?}");
            for axis in 0..3 {
                let (mut a, mut b) = (p, p);
                a[axis] -= h;
                b[axis] += h;
                let (a, b) = (noise_at(a, 3).0, noise_at(b, 3).0);
                for c in 0..3 {
                    let numeric = (b[c] - a[c]) / (2.0 * h);
                    assert!((numeric - gradient[axis][c]).abs() < 2e-2, "{numeric} != {}", gradient[axis][c]);
                }
            }
        }
    }

    #[test]
    fn the_curl_has_no_divergence() {
        let h = 2e-3;
        for p in [[0.3, 1.7, -2.4], [-5.2, 0.45, 3.8], [2.6, -1.3, 0.7]] {
            let divergence: f32 = (0..3)
                .map(|axis| {
                    let (mut a, mut b) = (p, p);
                    a[axis] -= h;
                    b[axis] += h;
                    (noise_at(b, 1).2[axis] - noise_at(a, 1).2[axis]) / (2.0 * h)
                })
                .sum();
            assert!(divergence.abs() < 0.1, "{divergence}");
        }
    }

    #[test]
    fn the_portable_noise_gives_the_same_values() {
        let block: Block = std::array::from_fn(|i| [i as f32 * 1.37 - 4.0, i as f32 * -0.61, 12.5 - i as f32]);
        let p = columns(&block);
        let (a, b) = (value_noise(&p, 9), value_noise_portable(&p, 9));
        assert_eq!((a.value, a.gradient), (b.value, b.gradient));
    }

    #[test]
    fn every_point_is_moved_once_whatever_the_size() {
        for n in [0, 1, BLOCK + 3, PARALLEL_THRESHOLD + 5] {
            let g = fixtures::splats(n, 0);
            let mut mover = Mover::default();
            let shift = |first: usize, block: &Block| std::array::from_fn(|i| [(first + i) as f32, block[i][1], block[i][2]]);
            for _ in 0..3 {
                let out = mover.move_points(&g, 0.0, 0.0, shift, |_| 0.0);
                let positions = &out.splats.as_ref().unwrap().positions;
                assert_eq!(positions.len(), n);
                assert!(positions.iter().enumerate().all(|(i, p)| p[0] == i as f32));
            }
        }
    }

    #[test]
    fn move_points_keeps_the_attributes_and_applies_shrink_and_fade() {
        let mut g = fixtures::splats(3, 1);
        g.mesh = fixtures::cloud(2).mesh;
        let out = Mover::default().move_points(&g, 0.5, 1.0, per_point(|i, p| [p[0] + i as f32, p[1], p[2]]), |i| if i % 2 == 0 { 0.5 } else { 0.0 });
        let (before, after) = (g.splats.as_ref().unwrap(), out.splats.as_ref().unwrap());
        assert!(after.is_consistent());
        assert_eq!((&after.rest, &after.rotations, &after.dc), (&before.rest, &before.rotations, &before.dc));
        assert_eq!(after.positions[0][0], before.positions[0][0] + 2.0);
        assert_eq!(after.scales[0], before.scales[0].map(|x| x * 0.75));
        assert_eq!(after.scales[1], before.scales[1]);
        assert!((after.opacities[0] - 0.4).abs() < 1e-6);
        assert_eq!(out.mesh.vertex_colors().unwrap(), [[1.0, 1.0, 1.0, 0.5], [1.0; 4]]);
    }

    #[test]
    fn recycled_outputs_equal_fresh_ones_and_the_held_ones_are_untouched() {
        let run = |mover: &mut Mover, g: &Geometry, k: f32, shrink: f32| {
            mover.move_points(g, shrink, shrink, per_point(move |_, p| [p[0] + k, p[1], p[2]]), |_| 0.5)
        };
        let (a, b) = (fixtures::splats(60_000, 3), fixtures::splats(60_000, 3));
        let mut b = b;
        Rc::get_mut(b.splats.as_mut().unwrap()).unwrap().rest.fill(0.5);
        let mut mover = Mover::default();
        let mut last = run(&mut mover, &a, 0.0, 1.0);
        let (mut buffers, mut watchers) = (Vec::new(), Vec::new());
        // Same input with and without shrink and fade, then another input.
        for (k, (g, shrink)) in [(&a, 1.0), (&a, 0.0), (&a, 0.0), (&b, 0.0), (&b, 1.0)].into_iter().enumerate() {
            let held = last.splats.as_deref().unwrap().clone();
            let next = run(&mut mover, g, k as f32, shrink);
            assert_eq!(next.splats, run(&mut Mover::default(), g, k as f32, shrink).splats, "frame {k}");
            assert_eq!(*last.splats.as_deref().unwrap(), held);
            buffers.push(next.splats.as_ref().unwrap().rest.as_ptr());
            // As a node downstream does with its source: it must not prevent the reuse.
            watchers.push(Rc::downgrade(next.splats.as_ref().unwrap()));
            last = next;
        }
        assert_eq!(buffers[1], buffers[3], "the arrays are reused every other frame");
        assert!(mover.spares.len() <= 2);
    }
}
