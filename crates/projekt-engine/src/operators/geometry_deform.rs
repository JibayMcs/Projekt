//! `geometry.deform`: moves the vertices of a geometry. Two modes:
//!
//! - "Bruit, torsion, flexion, gonflement" (mode 0): 3D noise (along the normal or free), twist
//!   and bend around an axis, inflation along the normals. The normals are recomputed.
//! - "Onde" (mode 1): a wave, radial (rings from a center) or plane (a sine along an axis),
//!   recorded as a [`Deformer::Wave`] and applied on the GPU like `geometry.points_noise`. The
//!   mesh comes out as a point cloud of its vertices, and the CPU parameters are not used.
//!
//! The deformation works in the local space of the mesh (the origin of the geometry is the
//! center of the twist, the bend and the noise): the instances keep their matrices, so a
//! Transform placed before or after this node moves the result as a whole. In mode 0 the
//! computation is on the CPU: a deformed mesh gets new vertices, and its GPU buffers are created
//! on demand.

use std::collections::HashMap;
use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::deform::{Deformer, PointCloudCache, WAVE_MIN_LENGTH, Wave, WaveShape, unit};
use crate::geometry::{Geometry, Mesh, Vertex};
use crate::{Context, Params, operator};

/// Value of the `mode` parameter for the wave (0 is the CPU deformation of the mesh).
const MODE_WAVE: i32 = 1;

/// Value of the `wave_shape` parameter for the plane wave (0 is the radial wave).
const SHAPE_PLANE: i32 = 1;

impl Wave {
    /// The wave of the parameters of the node at `time`.
    fn from_params(p: &Params<'_>, time: f32) -> Self {
        Self {
            shape: if p.int("wave_shape") == SHAPE_PLANE { WaveShape::Plane } else { WaveShape::Radial },
            center: p.vec3("center"),
            axis: unit(p.vec3("axis")).unwrap_or([0.0, 1.0, 0.0]),
            direction: unit(p.vec3("direction")).unwrap_or([0.0; 3]),
            wavelength: p.float("wavelength").max(WAVE_MIN_LENGTH),
            phase: p.float("phase").to_radians(),
            speed: p.float("speed"),
            amplitude: p.float("amplitude"),
            attenuation: p.float("attenuation").max(0.0),
            impulse: p.bool("impulse"),
            ring_width: p.float("ring_width").max(WAVE_MIN_LENGTH),
            time,
        }
    }
}

/// Output of the wave mode for `input`: the input itself without wave, else the input with one
/// more deformer. The mesh comes out as a point cloud, converted once while the input stays the
/// same (as with `geometry.points_noise`).
fn wave_output(cache: &mut PointCloudCache, input: &Rc<Geometry>, w: &Wave) -> Geometry {
    if w.is_identity() {
        return input.passed_through();
    }
    input.with_deformer(cache.of(&input.mesh), Deformer::Wave(*w))
}

/// The deformation applied to a mesh, read from the parameters of the node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Deformation {
    /// Maximal displacement of the noise (the Perlin value is in about [-1, 1]).
    pub noise_amplitude: f32,
    /// Frequency of the noise: the positions are multiplied by it before sampling.
    pub noise_scale: f32,
    /// Speed of the noise in noise units per second (the sampling moves along Z).
    pub noise_speed: f32,
    pub noise_seed: u32,
    /// True: the noise displaces along the normal; false: a free 3D vector.
    pub along_normal: bool,
    /// Twist in degrees per unit along `twist_axis`.
    pub twist_angle: f32,
    /// 0 = X, 1 = Y, 2 = Z.
    pub twist_axis: usize,
    /// Bend in degrees per unit along `bend_axis`.
    pub bend_angle: f32,
    /// 0 = X, 1 = Y, 2 = Z: the axis that is curved; the bend plane is spanned by this axis and
    /// the next one (cyclically).
    pub bend_axis: usize,
    /// Distance added along the normal (negative: deflation).
    pub inflate: f32,
    /// Time in seconds, used by the noise speed.
    pub time: f32,
}

impl Deformation {
    pub(crate) fn from_params(p: &Params<'_>, time: f32) -> Self {
        Self {
            noise_amplitude: p.float("noise_amplitude"),
            noise_scale: p.float("noise_scale"),
            noise_speed: p.float("noise_speed"),
            noise_seed: p.int("noise_seed").max(0) as u32,
            along_normal: p.int("noise_mode") == 0,
            twist_angle: p.float("twist_angle"),
            twist_axis: axis_of(p.int("twist_axis")),
            bend_angle: p.float("bend_angle"),
            bend_axis: axis_of(p.int("bend_axis")),
            inflate: p.float("inflate"),
            time,
        }
    }

    /// True if no vertex moves.
    fn is_identity(&self) -> bool {
        self.noise_amplitude == 0.0 && self.twist_angle == 0.0 && self.bend_angle == 0.0 && self.inflate == 0.0
    }
}

fn axis_of(value: i32) -> usize {
    value.clamp(0, 2) as usize
}

/// Deforms a mesh. Without any effect, the vertices and the indices are copied as they are.
/// Otherwise the normals are recomputed from the deformed triangles.
pub(crate) fn deform(mesh: &Mesh, d: &Deformation) -> Mesh {
    if d.is_identity() {
        return Mesh::new(mesh.vertices.clone(), mesh.indices.clone()).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone());
    }
    let source_normals: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.normal).collect();

    // Stage 1: twist, then bend (both depend on the position only).
    let twist = d.twist_angle.to_radians();
    let kappa = d.bend_angle.to_radians();
    let moved = twist != 0.0 || kappa != 0.0;
    let positions: Vec<[f32; 3]> = mesh
        .vertices
        .iter()
        .map(|v| {
            let mut p = v.position;
            if twist != 0.0 {
                p = rotate_about(d.twist_axis, twist * p[d.twist_axis], p);
            }
            if kappa != 0.0 {
                p = bend(d.bend_axis, kappa, p);
            }
            p
        })
        .collect();

    // Stage 2: noise and inflation. They need normals of the deformed surface.
    let needs_normals = d.inflate != 0.0 || (d.noise_amplitude != 0.0 && d.along_normal);
    let normals: Vec<[f32; 3]> = if needs_normals && moved {
        recompute_normals(&positions, &source_normals, &mesh.indices)
    } else {
        source_normals.clone()
    };
    let sample_z = d.time * d.noise_speed;
    let displaced: Vec<[f32; 3]> = positions
        .iter()
        .zip(&normals)
        .map(|(p, n)| {
            let mut q = *p;
            if d.noise_amplitude != 0.0 {
                let s = [p[0] * d.noise_scale, p[1] * d.noise_scale, p[2] * d.noise_scale + sample_z];
                if d.along_normal {
                    let k = d.noise_amplitude * perlin(s, d.noise_seed);
                    q = add(q, scale(*n, k));
                } else {
                    let v = [
                        perlin(s, d.noise_seed),
                        perlin(s, d.noise_seed.wrapping_add(1)),
                        perlin(s, d.noise_seed.wrapping_add(2)),
                    ];
                    q = add(q, scale(v, d.noise_amplitude));
                }
            }
            if d.inflate != 0.0 {
                q = add(q, scale(*n, d.inflate));
            }
            q
        })
        .collect();

    let normals = recompute_normals(&displaced, &source_normals, &mesh.indices);
    let vertices = displaced
        .iter()
        .zip(&normals)
        .zip(&mesh.vertices)
        .map(|((p, n), v)| Vertex { position: *p, normal: *n, uv: v.uv })
        .collect();
    Mesh::new(vertices, mesh.indices.clone()).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone())
}

/// Rotates `p` around the axis `axis` (0 = X, 1 = Y, 2 = Z) by `angle` radians, right-handed.
fn rotate_about(axis: usize, angle: f32, p: [f32; 3]) -> [f32; 3] {
    let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
    let (s, k) = angle.sin_cos();
    let mut q = p;
    q[b] = k * p[b] - s * p[c];
    q[c] = s * p[b] + k * p[c];
    q
}

/// Bends the axis `axis` into an arc of curvature `kappa` (radians per unit), in the plane
/// spanned by `axis` and the next axis (cyclically). The point at coordinate `t` along the axis
/// is on the arc of radius `1 / kappa`; the offset `s` of the point along the next axis is kept
/// along the normal of the arc, so the length of the arc is preserved. The third coordinate is
/// unchanged.
fn bend(axis: usize, kappa: f32, p: [f32; 3]) -> [f32; 3] {
    let (a, h, w) = (axis, (axis + 1) % 3, (axis + 2) % 3);
    let (t, s) = (p[a], p[h]);
    let phi = kappa * t;
    let (sin, cos) = phi.sin_cos();
    let mut q = p;
    q[a] = sin / kappa - s * sin;
    // (1 - cos phi) / kappa, written so that it stays accurate for small angles.
    q[h] = 2.0 * (0.5 * phi).sin().powi(2) / kappa + s * cos;
    q[w] = p[w];
    q
}

/// Smoothed normals of a deformed mesh: the sum of the face normals (weighted by area) of the
/// triangles around each vertex. Vertices duplicated on a seam or at a pole are welded when they
/// have the same position and the same reference normal (the normal before the deformation), so
/// that a seam has no shading line; vertices of a hard edge keep their own normal.
fn recompute_normals(positions: &[[f32; 3]], reference: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut groups: HashMap<[u32; 6], usize> = HashMap::with_capacity(positions.len());
    let group: Vec<usize> = positions
        .iter()
        .zip(reference)
        .map(|(p, n)| {
            let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits(), n[0].to_bits(), n[1].to_bits(), n[2].to_bits()];
            let next = groups.len();
            *groups.entry(key).or_insert(next)
        })
        .collect();
    let mut sums = vec![[0.0f32; 3]; groups.len()];
    for t in indices.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let n = cross(sub(positions[b], positions[a]), sub(positions[c], positions[a]));
        for i in [a, b, c] {
            let s = &mut sums[group[i]];
            *s = add(*s, n);
        }
    }
    group.iter().map(|&g| normalize(sums[g])).collect()
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { scale(v, 1.0 / n) } else { [0.0, 1.0, 0.0] }
}

// ---------------------------------------------------------------------------------------------
// Perlin noise (gradient noise, 3D), with a seed that selects another permutation.

const GRADIENTS: [[f32; 3]; 12] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
];

/// Integer hash of a lattice point and of the seed.
fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9)
        ^ (x as u32).wrapping_mul(0x85EB_CA6B)
        ^ (y as u32).wrapping_mul(0xC2B2_AE35)
        ^ (z as u32).wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// Dot product of the gradient of a lattice point with the offset `d` from that point.
fn corner(lattice: [i32; 3], offset: [f32; 3], seed: u32) -> f32 {
    let g = GRADIENTS[(hash(lattice[0], lattice[1], lattice[2], seed) % 12) as usize];
    g[0] * offset[0] + g[1] * offset[1] + g[2] * offset[2]
}

/// Perlin noise at `p`, in about [-1, 1], zero on the lattice points.
pub(crate) fn perlin(p: [f32; 3], seed: u32) -> f32 {
    let cell = [p[0].floor(), p[1].floor(), p[2].floor()];
    let f = [p[0] - cell[0], p[1] - cell[1], p[2] - cell[2]];
    let base = [cell[0] as i32, cell[1] as i32, cell[2] as i32];
    let u = f.map(fade);
    // Dot products of the gradients of the eight corners of the cell, indexed by bits (x, y, z).
    let corners: Vec<f32> = (0..8)
        .map(|k| {
            let (dx, dy, dz) = ((k & 1) as i32, ((k >> 1) & 1) as i32, ((k >> 2) & 1) as i32);
            corner([base[0] + dx, base[1] + dy, base[2] + dz], [f[0] - dx as f32, f[1] - dy as f32, f[2] - dz as f32], seed)
        })
        .collect();
    // Trilinear interpolation, along X then Y then Z.
    let x00 = lerp(u[0], corners[0], corners[1]);
    let x10 = lerp(u[0], corners[2], corners[3]);
    let x01 = lerp(u[0], corners[4], corners[5]);
    let x11 = lerp(u[0], corners[6], corners[7]);
    let y0 = lerp(u[1], x00, x10);
    let y1 = lerp(u[1], x01, x11);
    lerp(u[2], y0, y1)
}

/// Smoothstep-like fade curve of Perlin noise: 6t^5 - 15t^4 + 10t^3.
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

// ---------------------------------------------------------------------------------------------
// Node

#[derive(Default)]
struct Deform {
    points: PointCloudCache,
}

impl Producer for Deform {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        if ctx.params.int("mode") == MODE_WAVE {
            // Deferred: the wave is recorded on the input's stack, not applied to its points.
            let input = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
            return Ok(wave_output(&mut self.points, input, &Wave::from_params(&ctx.params, ctx.time)));
        }
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let d = Deformation::from_params(&ctx.params, ctx.time);
        let mesh = deform(&input.mesh, &d);
        Ok(Geometry::with_instances(Rc::new(mesh), input.instances.clone()).inheriting_from(&input))
    }

    /// An animated noise or wave changes with time (the time, not the frame count, drives it).
    fn key(&self, ctx: &Context<'_>) -> u64 {
        if self.time_dependent(&ctx.params) { u64::from(ctx.time.to_bits()) } else { 0 }
    }

    /// A moving wave, or a noise with a speed.
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        if params.int("mode") == MODE_WAVE {
            return Wave::from_params(params, 0.0).is_animated();
        }
        params.float("noise_amplitude") != 0.0 && params.float("noise_speed") != 0.0
    }
}

operator!("geometry.deform", GeometryNode<Deform>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry;
    use std::f32::consts::FRAC_PI_2;

    fn identity() -> Deformation {
        Deformation {
            noise_amplitude: 0.0,
            noise_scale: 1.0,
            noise_speed: 0.0,
            noise_seed: 0,
            along_normal: true,
            twist_angle: 0.0,
            twist_axis: 1,
            bend_angle: 0.0,
            bend_axis: 1,
            inflate: 0.0,
            time: 0.0,
        }
    }

    fn assert_close(a: [f32; 3], b: [f32; 3]) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-5, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn zero_amplitude_moves_nothing() {
        let sphere = geometry::sphere(1.0, 12, 6);
        let d = Deformation { noise_amplitude: 0.0, noise_speed: 2.0, time: 3.0, ..identity() };
        let out = deform(&sphere, &d);
        assert_eq!(out.vertices.len(), sphere.vertices.len());
        for (a, b) in out.vertices.iter().zip(&sphere.vertices) {
            assert_eq!(a.position, b.position);
            assert_eq!(a.normal, b.normal);
        }
        assert_eq!(out.indices, sphere.indices);
    }

    #[test]
    fn the_twist_of_a_cube_is_the_known_rotation_of_each_vertex() {
        // Cube of side 1 (vertices at +-0.5). A twist of 90 degrees per unit around Y turns each
        // vertex by 90 * y degrees: the vertex (0.5, 0.5, 0.5) turns by 45 degrees around Y.
        let cube = geometry::cube([1.0, 1.0, 1.0], 1);
        let d = Deformation { twist_angle: 90.0, twist_axis: 1, ..identity() };
        let out = deform(&cube, &d);
        let s = std::f32::consts::FRAC_1_SQRT_2;
        for (v, o) in cube.vertices.iter().zip(&out.vertices) {
            let (x, y, z) = (v.position[0], v.position[1], v.position[2]);
            let angle = FRAC_PI_2 * y;
            let expected = [x * angle.cos() + z * angle.sin(), y, -x * angle.sin() + z * angle.cos()];
            assert_close(o.position, expected);
        }
        let corner = cube.vertices.iter().position(|v| v.position == [0.5, 0.5, 0.5]).expect("corner");
        assert_close(out.vertices[corner].position, [s, 0.5, 0.0]);
        // A rotation keeps the length of the vertices, and the normals stay unit length.
        for o in &out.vertices {
            let n = (o.normal[0].powi(2) + o.normal[1].powi(2) + o.normal[2].powi(2)).sqrt();
            assert!((n - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn the_bend_puts_the_axis_on_an_arc_of_radius_one_over_kappa() {
        // kappa = 1 radian per unit: the centerline is a circle of radius 1 centered on the bend
        // hinge. The point (0, 1, 0) (on the centerline, along Y) must stay on that circle.
        let kappa_deg = 1.0f32.to_degrees();
        let d = Deformation { bend_angle: kappa_deg, bend_axis: 1, ..identity() };
        let mesh = Mesh::new(vec![Vertex { position: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], uv: [0.0, 0.0] }], vec![]);
        let p = deform(&mesh, &d).vertices[0].position;
        // Hinge along Z (the axis after Y), so the centerline center is at z = 1 / kappa.
        let distance = (p[1] * p[1] + (p[2] - 1.0).powi(2)).sqrt();
        assert!((distance - 1.0).abs() < 1e-5, "distance {distance}");
        assert!(p[0].abs() < 1e-6);
    }

    #[test]
    fn noise_along_the_normal_moves_each_vertex_along_its_normal() {
        let sphere = geometry::sphere(1.0, 16, 8);
        let d = Deformation { noise_amplitude: 0.3, noise_scale: 2.0, noise_seed: 7, ..identity() };
        let out = deform(&sphere, &d);
        let mut moved = 0;
        for (o, v) in out.vertices.iter().zip(&sphere.vertices) {
            let delta = sub(o.position, v.position);
            // The displacement is parallel to the normal of the input (the sphere normals are radial).
            assert!(cross(delta, v.normal).iter().all(|c| c.abs() < 1e-5), "{delta:?}");
            if delta.iter().any(|c| c.abs() > 1e-6) {
                moved += 1;
            }
        }
        assert!(moved > sphere.vertices.len() / 2, "the noise must move the vertices");
        let again = deform(&sphere, &d);
        assert!(again.vertices.iter().zip(&out.vertices).all(|(a, b)| a.position == b.position), "same seed, same result");
        // The noise is zero on the lattice: compare the whole mesh, not one vertex.
        let other = deform(&sphere, &Deformation { noise_seed: 8, ..d });
        assert!(other.vertices.iter().zip(&out.vertices).any(|(a, b)| a.position != b.position), "another seed, another noise");
    }

    #[test]
    fn inflation_moves_each_vertex_by_its_distance_along_its_normal() {
        let cube = geometry::cube([1.0, 1.0, 1.0], 2);
        let out = deform(&cube, &Deformation { inflate: 0.5, ..identity() });
        for (o, v) in out.vertices.iter().zip(&cube.vertices) {
            let delta = sub(o.position, v.position);
            assert_close(delta, scale(v.normal, 0.5));
            let n = (o.normal[0].powi(2) + o.normal[1].powi(2) + o.normal[2].powi(2)).sqrt();
            assert!((n - 1.0).abs() < 1e-5, "the normals are recomputed");
        }
    }

    #[test]
    fn perlin_is_zero_on_the_lattice_and_bounded() {
        assert_eq!(perlin([0.0, 0.0, 0.0], 3), 0.0);
        assert_eq!(perlin([2.0, -4.0, 1.0], 9), 0.0);
        for i in 0..200 {
            let t = i as f32 * 0.37;
            let v = perlin([t, t * 0.7, -t * 1.3], 1);
            assert!(v.abs() <= 1.5, "{v}");
        }
    }

    fn wave(shape: WaveShape) -> Wave {
        Wave {
            shape,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            direction: [0.0; 3],
            wavelength: 1.0,
            phase: 0.0,
            speed: 0.0,
            amplitude: 0.2,
            attenuation: 0.0,
            impulse: false,
            ring_width: 1.0,
            time: 0.0,
        }
    }

    /// Positions of `points` (as vertices of a point cloud) once the wave is applied and baked.
    fn moved_points(points: &[[f32; 3]], w: Wave) -> Vec<[f32; 3]> {
        let vertices = points.iter().map(|&position| Vertex { position, ..Vertex::default() }).collect();
        let input = Rc::new(Geometry::from_mesh(Mesh::points(vertices, None)));
        let out = Rc::new(wave_output(&mut PointCloudCache::default(), &input, &w));
        out.baked().mesh.vertices.iter().map(|v| v.position).collect()
    }

    #[test]
    fn a_plane_wave_moves_each_vertex_of_a_subdivided_plane_by_the_sine_at_its_place() {
        // A plane of 4 x 4 quads, displaced along Y by a sine of X: each vertex moves by
        // amplitude * sin(2 pi x / wavelength + phase), whatever the orientation of the plane.
        let w = Wave { axis: [1.0, 0.0, 0.0], direction: [0.0, 1.0, 0.0], wavelength: 1.0, phase: 0.5, ..wave(WaveShape::Plane) };
        let input = Rc::new(Geometry::from_mesh(geometry::plane(2.0, 2.0, 4, 4)));
        let baked = Rc::new(wave_output(&mut PointCloudCache::default(), &input, &w)).baked();
        assert_eq!(baked.mesh.vertices.len(), input.mesh.vertices.len());
        let mut moved = 0;
        for (out, v) in baked.mesh.vertices.iter().zip(&input.mesh.vertices) {
            let [x, y, z] = v.position;
            let dy = 0.2 * (std::f32::consts::TAU * x + 0.5).sin();
            assert_close(out.position, [x, y + dy, z]);
            moved += usize::from(dy.abs() > 1e-6);
        }
        assert!(moved > input.mesh.vertices.len() / 2, "the wave must move the plane");
    }

    #[test]
    fn a_radial_wave_pushes_each_point_along_its_radius_by_the_profile_at_its_distance() {
        // Wavelength 1: a crest at distance 0.25, a zero at distance 0.5.
        let out = moved_points(&[[0.25, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.0]], wave(WaveShape::Radial));
        assert_close(out[0], [0.45, 0.0, 0.0]);
        assert_close(out[1], [0.0, 0.5, 0.0]);
        assert_close(out[2], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn an_impulse_is_a_single_raised_cosine_ring_that_leaves_the_center() {
        // Speed 1 and time 0.5: the ring is centered on radius 0.5, of total width 0.5.
        let w = Wave { impulse: true, ring_width: 0.5, speed: 1.0, time: 0.5, amplitude: 1.0, ..wave(WaveShape::Radial) };
        let out = moved_points(&[[0.5, 0.0, 0.0], [0.2, 0.0, 0.0], [0.7, 0.0, 0.0]], w);
        assert_close(out[0], [1.5, 0.0, 0.0]);
        assert_close(out[1], [0.2, 0.0, 0.0]);
        let profile = 0.5 + 0.5 * (std::f32::consts::TAU * 0.4).cos();
        assert_close(out[2], [0.7 + profile, 0.0, 0.0]);
    }

    #[test]
    fn the_attenuation_scales_the_amplitude_with_the_distance_from_the_center() {
        let w = Wave { amplitude: 1.0, attenuation: 1.0, ..wave(WaveShape::Radial) };
        let out = moved_points(&[[0.25, 0.0, 0.0]], w);
        assert_close(out[0], [0.25 + (-0.25f32).exp(), 0.0, 0.0]);
    }

    #[test]
    fn a_zero_amplitude_is_the_input_itself() {
        let input = Rc::new(Geometry::from_mesh(geometry::cube([1.0; 3], 1)));
        let out = wave_output(&mut PointCloudCache::default(), &input, &Wave { amplitude: 0.0, ..wave(WaveShape::Plane) });
        assert!(Rc::ptr_eq(&out.mesh, &input.mesh), "the triangles are kept");
        assert!(out.deformers.is_empty());
    }

    /// Cost of the deformation of a sphere of about 100 000 vertices (the measure is printed).
    /// Ignored by default: run it alone with `cargo test -p projekt-engine geometry_deform -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cost_on_a_sphere_of_100000_vertices() {
        let sphere = geometry::sphere(1.0, 316, 316);
        assert!(sphere.vertices.len() >= 100_000);
        let d = Deformation {
            noise_amplitude: 0.1,
            noise_scale: 3.0,
            noise_seed: 1,
            twist_angle: 30.0,
            bend_angle: 20.0,
            inflate: 0.05,
            ..identity()
        };
        let start = std::time::Instant::now();
        let out = deform(&sphere, &d);
        let elapsed = start.elapsed();
        println!("geometry.deform: {} vertices, {:.2} ms per deformation", out.vertices.len(), elapsed.as_secs_f64() * 1e3);
        assert_eq!(out.vertices.len(), sphere.vertices.len());
    }
}
