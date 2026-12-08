//! Gaussian splats: the data model carried by a [`crate::Geometry`] next to its mesh.
//!
//! A [`SplatCloud`] stores one anisotropic 3D Gaussian per splat, in structure-of-arrays form
//! (one `Vec` per attribute, all of the same length), in the local space of the geometry like
//! the mesh vertices (the instances of the geometry place it in the scene).
//!
//! Conventions (those of the INRIA 3D Gaussian Splatting reference implementation and of its
//! `.ply` files, see [`crate::ply::read_gaussian_splats`]):
//!
//! - `scales`: LINEAR standard deviations along the three local axes (the file stores their
//!   logarithm, the reader applies `exp`);
//! - `rotations`: unit quaternions `[w, x, y, z]` (real part first, like `rot_0..rot_3`);
//!   the covariance is `R * S * S * R^T`;
//! - `opacities`: in `[0, 1]`, already activated (the file stores a logit, the reader applies
//!   the sigmoid);
//! - `dc`: the degree 0 spherical harmonic coefficient per channel (`f_dc_0..f_dc_2`). The
//!   view-independent color is `0.5 + SH_C0 * dc`, a DISPLAY (sRGB encoded) value like in the
//!   reference renderer: [`SplatCloud::linear_color`] and [`SplatCloud::set_linear_color`]
//!   convert from and to the linear colors used everywhere else in the engine;
//! - `rest`: the higher-order coefficients (degree 1 to 3), [`SplatCloud::rest_len`] floats
//!   per splat, CHANNEL-MAJOR exactly like `f_rest_*`: for `k = (degree + 1)^2 - 1`
//!   coefficients per channel, splat `i` holds `[R1..Rk, G1..Gk, B1..Bk]` at
//!   `rest[i * 3k .. (i + 1) * 3k]`. Degree 0 means `rest` is empty.
//!
//! Rendering: see [`crate::splat_render`] (drawn by `texture.render3d`). Import: the node
//! `geometry.import_splats` (`.ply`, `.splat`, `.spz`).

use crate::geometry::transform_point;
use crate::render3d::Mat4;

/// Maximum number of splats of a cloud (safety limit of the readers and of the merges).
pub const MAX_SPLATS: usize = 8_000_000;

/// Normalization constant of the degree 0 spherical harmonic: `1 / (2 * sqrt(pi))`.
pub const SH_C0: f32 = 0.282_094_8;

/// A cloud of 3D Gaussians (see the module documentation for the conventions).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplatCloud {
    pub positions: Vec<[f32; 3]>,
    /// Linear standard deviations along the local axes.
    pub scales: Vec<[f32; 3]>,
    /// Unit quaternions `[w, x, y, z]`.
    pub rotations: Vec<[f32; 4]>,
    /// Opacity in `[0, 1]`.
    pub opacities: Vec<f32>,
    /// Degree 0 spherical harmonic coefficient per channel (`f_dc`).
    pub dc: Vec<[f32; 3]>,
    /// Degree of the spherical harmonics, 0 to 3.
    pub sh_degree: u8,
    /// Higher-order coefficients, channel-major, [`SplatCloud::rest_len`] per splat.
    pub rest: Vec<f32>,
}

/// Number of higher-order coefficients per channel for a degree: `(degree + 1)^2 - 1`.
pub fn rest_coefficients(degree: u8) -> usize {
    let d = degree.min(3) as usize;
    (d + 1) * (d + 1) - 1
}

/// Degree whose higher-order coefficients count (all channels) is `count`: 0, 9, 24 or 45.
pub fn degree_of_rest_count(count: usize) -> Option<u8> {
    (0..=3u8).find(|&d| 3 * rest_coefficients(d) == count)
}

/// sRGB encoded value to linear (per channel, clamped to `[0, 1]`).
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear value to sRGB encoded (per channel, clamped to `[0, 1]`).
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Normalized quaternion; the identity if `q` is (almost) zero or not finite.
pub fn normalize_quaternion(q: [f32; 4]) -> [f32; 4] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n > 1e-12 && n.is_finite() { q.map(|v| v / n) } else { [1.0, 0.0, 0.0, 0.0] }
}

impl SplatCloud {
    /// Empty cloud of the given spherical harmonics degree (clamped to 3).
    pub fn new(sh_degree: u8) -> Self {
        Self { sh_degree: sh_degree.min(3), ..Self::default() }
    }

    /// Empty cloud with room for `n` splats.
    pub fn with_capacity(n: usize, sh_degree: u8) -> Self {
        let mut c = Self::new(sh_degree);
        c.positions.reserve(n);
        c.scales.reserve(n);
        c.rotations.reserve(n);
        c.opacities.reserve(n);
        c.dc.reserve(n);
        c.rest.reserve(n * c.rest_len());
        c
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// Floats of higher-order coefficients per splat (all channels): 0, 9, 24 or 45.
    pub fn rest_len(&self) -> usize {
        3 * rest_coefficients(self.sh_degree)
    }

    /// Adds a splat. `rotation` is normalized; `rest` must hold [`SplatCloud::rest_len`]
    /// floats (missing ones are zero, extra ones ignored).
    pub fn push(&mut self, position: [f32; 3], scale: [f32; 3], rotation: [f32; 4], opacity: f32, dc: [f32; 3], rest: &[f32]) {
        self.positions.push(position);
        self.scales.push(scale);
        self.rotations.push(normalize_quaternion(rotation));
        self.opacities.push(opacity.clamp(0.0, 1.0));
        self.dc.push(dc);
        let n = self.rest_len();
        self.rest.extend((0..n).map(|k| rest.get(k).copied().unwrap_or(0.0)));
    }

    /// Higher-order coefficients of splat `i` (channel-major).
    pub fn rest_of(&self, i: usize) -> &[f32] {
        let n = self.rest_len();
        &self.rest[i * n..(i + 1) * n]
    }

    /// True if all the attribute arrays have the length of `positions`.
    pub fn is_consistent(&self) -> bool {
        let n = self.len();
        self.scales.len() == n
            && self.rotations.len() == n
            && self.opacities.len() == n
            && self.dc.len() == n
            && self.rest.len() == n * self.rest_len()
            && self.sh_degree <= 3
    }

    /// View-independent color of splat `i`, display encoded (sRGB), not clamped.
    pub fn display_color(&self, i: usize) -> [f32; 3] {
        self.dc[i].map(|d| 0.5 + SH_C0 * d)
    }

    /// View-independent color of splat `i`, linear RGB in `[0, 1]`.
    pub fn linear_color(&self, i: usize) -> [f32; 3] {
        self.display_color(i).map(srgb_to_linear)
    }

    /// Rewrites the degree 0 term so that splat `i` renders with the linear color `rgb`
    /// (clamped to `[0, 1]`). Its higher-order terms are cleared, otherwise the view-dependent
    /// part would still shift the color.
    pub fn set_linear_color(&mut self, i: usize, rgb: [f32; 3]) {
        self.dc[i] = rgb.map(|c| (linear_to_srgb(c) - 0.5) / SH_C0);
        let n = self.rest_len();
        self.rest[i * n..(i + 1) * n].fill(0.0);
    }

    /// Bounding box of the centers (min, max), `None` if the cloud is empty.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut it = self.positions.iter();
        let first = *it.next()?;
        Some(it.fold((first, first), |(mut mn, mut mx), p| {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
            (mn, mx)
        }))
    }

    /// Keeps the splats whose index passes `keep` (in order).
    pub fn retain_indices(&self, keep: impl Fn(usize) -> bool) -> SplatCloud {
        let mut out = SplatCloud::new(self.sh_degree);
        for i in (0..self.len()).filter(|&i| keep(i)) {
            out.positions.push(self.positions[i]);
            out.scales.push(self.scales[i]);
            out.rotations.push(self.rotations[i]);
            out.opacities.push(self.opacities[i]);
            out.dc.push(self.dc[i]);
            out.rest.extend_from_slice(self.rest_of(i));
        }
        out
    }

    /// Appends `other`. If the degrees differ, the result has the lower one (the extra terms
    /// of the other cloud are dropped).
    pub fn append(&mut self, other: &SplatCloud) {
        let degree = self.sh_degree.min(other.sh_degree);
        if degree != self.sh_degree {
            *self = self.with_degree(degree);
        }
        let other = if other.sh_degree != degree { std::borrow::Cow::Owned(other.with_degree(degree)) } else { std::borrow::Cow::Borrowed(other) };
        self.positions.extend_from_slice(&other.positions);
        self.scales.extend_from_slice(&other.scales);
        self.rotations.extend_from_slice(&other.rotations);
        self.opacities.extend_from_slice(&other.opacities);
        self.dc.extend_from_slice(&other.dc);
        self.rest.extend_from_slice(&other.rest);
    }

    /// Same cloud with another spherical harmonics degree: lower degrees truncate the
    /// coefficients, higher ones pad with zeros.
    pub fn with_degree(&self, degree: u8) -> SplatCloud {
        let degree = degree.min(3);
        let (from, to) = (rest_coefficients(self.sh_degree), rest_coefficients(degree));
        let mut rest = Vec::with_capacity(self.len() * 3 * to);
        for i in 0..self.len() {
            let r = self.rest_of(i);
            for channel in 0..3 {
                for k in 0..to {
                    rest.push(if k < from { r[channel * from + k] } else { 0.0 });
                }
            }
        }
        SplatCloud { sh_degree: degree, rest, ..self.clone() }
    }

    /// Cloud seen through the matrix `m` (positions, orientations and sizes). Exact for a
    /// rotation, a translation, a uniform scale and a mirror (the higher-order spherical
    /// harmonics are rotated too, see [`rotate_sh`]); a non-uniform scale or a shear is applied
    /// to the covariance (`M * Sigma * M^T`) then re-decomposed into a rotation and three
    /// scales, and the higher-order spherical harmonics are then kept as they are.
    pub fn transformed(&self, m: &Mat4) -> SplatCloud {
        let a: Mat3 = [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]];
        let lengths = a.map(|c| (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt());
        let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
        let mean = (lengths[0] + lengths[1] + lengths[2]) / 3.0;
        let tolerance = 1e-4 * mean.max(1e-12);
        let similarity = mean > 1e-12
            && lengths.iter().all(|l| (l - mean).abs() <= tolerance * 10.0)
            && dot(a[0], a[1]).abs() <= tolerance * mean
            && dot(a[1], a[2]).abs() <= tolerance * mean
            && dot(a[0], a[2]).abs() <= tolerance * mean;
        let mut out = self.clone();
        for (p, q) in out.positions.iter_mut().zip(&self.positions) {
            *p = transform_point(m, *q);
        }
        if similarity {
            // A = s * Q; a mirror (det < 0) becomes a rotation Q' = Q F with F = diag(-1, 1, 1),
            // and F R F of a splat rotation R is the quaternion (w, x, -y, -z).
            let mut q = a.map(|c| c.map(|v| v / mean));
            let mirror = determinant(&q) < 0.0;
            if mirror {
                q[0] = q[0].map(|v| -v);
            }
            let qm = matrix_to_quaternion(&q);
            for (r, s) in out.rotations.iter_mut().zip(out.scales.iter_mut()) {
                let local = if mirror { [r[0], r[1], -r[2], -r[3]] } else { *r };
                *r = normalize_quaternion(quaternion_multiply(qm, local));
                *s = s.map(|v| v * mean);
            }
            // The view directions turn with the orthogonal part of `m` (mirror included).
            rotate_sh(&mut out, &a.map(|c| c.map(|v| v / mean)));
        } else {
            for (r, s) in out.rotations.iter_mut().zip(out.scales.iter_mut()) {
                let rm = quaternion_to_matrix(*r);
                // M * R * S: its product with its transpose is the new covariance.
                let mut b: Mat3 = [[0.0; 3]; 3];
                for (c, col) in b.iter_mut().enumerate() {
                    let rc = rm[c].map(|v| v * s[c]);
                    *col = apply(&a, rc);
                }
                let mut cov: Mat3 = [[0.0; 3]; 3];
                for (i, col) in cov.iter_mut().enumerate() {
                    for (j, v) in col.iter_mut().enumerate() {
                        *v = (0..3).map(|k| b[k][i] * b[k][j]).sum();
                    }
                }
                let (values, mut vectors) = symmetric_eigen(cov);
                if determinant(&vectors) < 0.0 {
                    vectors[0] = vectors[0].map(|v| -v);
                }
                *r = normalize_quaternion(matrix_to_quaternion(&vectors));
                *s = values.map(|v| v.max(0.0).sqrt());
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Spherical harmonics

/// Constants of the real spherical harmonics basis of the 3DGS reference renderer (degree 1 to 3),
/// signs included: see [`sh_basis`].
pub const SH_C1: f32 = 0.488_602_5;
pub const SH_C2: [f32; 5] = [1.092_548_4, -1.092_548_4, 0.315_391_57, -1.092_548_4, 0.546_274_2];
pub const SH_C3: [f32; 7] = [-0.590_043_6, 2.890_611_4, -0.457_045_8, 0.373_176_33, -0.457_045_8, 1.445_305_7, -0.590_043_6];

/// The 16 basis functions (degree 0 to 3) at the unit direction `d`, in the order of the
/// coefficients (`dc`, then `rest` per channel): the color of a splat seen along `d` (from the
/// camera towards the splat) is `0.5 + sum(coefficient_j * basis_j)`.
pub fn sh_basis(d: [f32; 3]) -> [f32; 16] {
    let [x, y, z] = d;
    let (xx, yy, zz) = (x * x, y * y, z * z);
    [
        SH_C0,
        -SH_C1 * y,
        SH_C1 * z,
        -SH_C1 * x,
        SH_C2[0] * x * y,
        SH_C2[1] * y * z,
        SH_C2[2] * (2.0 * zz - xx - yy),
        SH_C2[3] * x * z,
        SH_C2[4] * (xx - yy),
        SH_C3[0] * y * (3.0 * xx - yy),
        SH_C3[1] * x * y * z,
        SH_C3[2] * y * (4.0 * zz - xx - yy),
        SH_C3[3] * z * (2.0 * zz - 3.0 * xx - 3.0 * yy),
        SH_C3[4] * x * (4.0 * zz - xx - yy),
        SH_C3[5] * z * (xx - yy),
        SH_C3[6] * x * (xx - 3.0 * yy),
    ]
}

/// Linear map of the coefficients of band `l` (1 to 3) under the orthogonal matrix `q`
/// (columns; a rotation or a mirror): `new = M * old`, `M` row-major, `2l + 1` square. Solved
/// by least squares on a fixed set of directions: `sum(new_j Y_j(d)) = sum(old_j Y_j(q^T d))`.
fn sh_band_matrix(l: usize, q: &Mat3) -> Vec<f64> {
    let (first, n) = (l * l, 2 * l + 1);
    // Fibonacci sphere: well spread, deterministic directions.
    let samples = 48;
    let mut ata = vec![0.0f64; n * n];
    let mut atb = vec![0.0f64; n * n];
    for k in 0..samples {
        let t = (k as f64 + 0.5) / samples as f64;
        let z = 1.0 - 2.0 * t;
        let r = (1.0 - z * z).max(0.0).sqrt();
        let phi = k as f64 * 2.399_963_229_728_653;
        let d = [(r * phi.cos()) as f32, (r * phi.sin()) as f32, z as f32];
        // q^T d: the direction before the transform.
        let before: [f32; 3] = std::array::from_fn(|i| q[i][0] * d[0] + q[i][1] * d[1] + q[i][2] * d[2]);
        let (a, b) = (sh_basis(d), sh_basis(before));
        for i in 0..n {
            for j in 0..n {
                ata[i * n + j] += f64::from(a[first + i]) * f64::from(a[first + j]);
                atb[i * n + j] += f64::from(a[first + i]) * f64::from(b[first + j]);
            }
        }
    }
    // Gauss-Jordan elimination of [ata | atb].
    for col in 0..n {
        let pivot = (col..n).max_by(|&a, &b| ata[a * n + col].abs().total_cmp(&ata[b * n + col].abs())).unwrap_or(col);
        for k in 0..n {
            ata.swap(col * n + k, pivot * n + k);
            atb.swap(col * n + k, pivot * n + k);
        }
        let p = ata[col * n + col];
        if p.abs() < 1e-12 {
            continue;
        }
        for k in 0..n {
            ata[col * n + k] /= p;
            atb[col * n + k] /= p;
        }
        for row in (0..n).filter(|&r| r != col) {
            let f = ata[row * n + col];
            if f != 0.0 {
                for k in 0..n {
                    ata[row * n + k] -= f * ata[col * n + k];
                    atb[row * n + k] -= f * atb[col * n + k];
                }
            }
        }
    }
    // Snap the round-off: the axis permutations and flips give exact 0 and +-1.
    atb.iter().map(|&v| if v.abs() < 1e-6 { 0.0 } else if (v.abs() - 1.0).abs() < 1e-6 { v.signum() } else { v }).collect()
}

/// Rotates the higher-order spherical harmonics of every splat by the orthogonal matrix `q`
/// (columns), so that the view-dependent colors follow the cloud when it is rotated or
/// mirrored by `q`. The degree 0 term is invariant.
pub fn rotate_sh(cloud: &mut SplatCloud, q: &Mat3) {
    let degree = cloud.sh_degree.min(3) as usize;
    if degree == 0 || cloud.rest.is_empty() {
        return;
    }
    let k = rest_coefficients(degree as u8);
    // Nonzero entries (row, column, value) of each band, indices into the rest of one channel.
    let bands: Vec<(usize, usize, f32)> = (1..=degree)
        .flat_map(|l| {
            let (first, n) = (l * l - 1, 2 * l + 1);
            let m = sh_band_matrix(l, q);
            m.into_iter().enumerate().filter(|&(_, v)| v != 0.0).map(move |(e, v)| (first + e / n, first + e % n, v as f32))
        })
        .collect();
    let identity = bands.len() == k && bands.iter().all(|&(r, c, v)| r == c && v == 1.0);
    if identity {
        return;
    }
    let mut old = vec![0.0f32; k];
    for splat in cloud.rest.chunks_exact_mut(3 * k) {
        for channel in splat.chunks_exact_mut(k) {
            old.copy_from_slice(channel);
            channel.fill(0.0);
            for &(r, c, v) in &bands {
                channel[r] += v * old[c];
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 3x3 helpers (columns: m[column][row])

pub type Mat3 = [[f32; 3]; 3];

fn apply(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2])
}

fn determinant(m: &Mat3) -> f32 {
    let (a, b, c) = (m[0], m[1], m[2]);
    a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1]) + c[0] * (a[1] * b[2] - a[2] * b[1])
}

/// Rotation matrix (columns) of a unit quaternion `[w, x, y, z]`.
pub fn quaternion_to_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [w, x, y, z] = q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
        [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
        [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// Unit quaternion `[w, x, y, z]` of a rotation matrix (columns).
pub fn matrix_to_quaternion(m: &[[f32; 3]; 3]) -> [f32; 4] {
    // m[c][r]: element (row r, column c).
    let e = |r: usize, c: usize| m[c][r];
    let trace = e(0, 0) + e(1, 1) + e(2, 2);
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [0.25 * s, (e(2, 1) - e(1, 2)) / s, (e(0, 2) - e(2, 0)) / s, (e(1, 0) - e(0, 1)) / s]
    } else if e(0, 0) > e(1, 1) && e(0, 0) > e(2, 2) {
        let s = (1.0 + e(0, 0) - e(1, 1) - e(2, 2)).sqrt() * 2.0;
        [(e(2, 1) - e(1, 2)) / s, 0.25 * s, (e(0, 1) + e(1, 0)) / s, (e(0, 2) + e(2, 0)) / s]
    } else if e(1, 1) > e(2, 2) {
        let s = (1.0 + e(1, 1) - e(0, 0) - e(2, 2)).sqrt() * 2.0;
        [(e(0, 2) - e(2, 0)) / s, (e(0, 1) + e(1, 0)) / s, 0.25 * s, (e(1, 2) + e(2, 1)) / s]
    } else {
        let s = (1.0 + e(2, 2) - e(0, 0) - e(1, 1)).sqrt() * 2.0;
        [(e(1, 0) - e(0, 1)) / s, (e(0, 2) + e(2, 0)) / s, (e(1, 2) + e(2, 1)) / s, 0.25 * s]
    };
    normalize_quaternion(q)
}

/// Hamilton product `a * b` of quaternions `[w, x, y, z]` (apply `b`, then `a`).
pub fn quaternion_multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [aw, ax, ay, az] = a;
    let [bw, bx, by, bz] = b;
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// Eigenvalues and eigenvectors (columns) of a symmetric 3x3 matrix, by Jacobi rotations.
#[allow(clippy::needless_range_loop)]
fn symmetric_eigen(m: Mat3) -> ([f32; 3], Mat3) {
    let mut a = m.map(|c| c.map(f64::from));
    let mut v = [[1.0f64, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..32 {
        let off = a[1][0].abs() + a[2][0].abs() + a[2][1].abs();
        if off < 1e-15 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[q][p].abs() < 1e-30 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[q][p]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A' = J^T A J with the rotation J in the (p, q) plane.
            for k in 0..3 {
                let (akp, akq) = (a[p][k], a[q][k]);
                a[p][k] = c * akp - s * akq;
                a[q][k] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[k][p], a[k][q]);
                a[k][p] = c * apk - s * aqk;
                a[k][q] = s * apk + c * aqk;
            }
            for row in 0..3 {
                let (vp, vq) = (v[p][row], v[q][row]);
                v[p][row] = c * vp - s * vq;
                v[q][row] = s * vp + c * vq;
            }
        }
    }
    ([a[0][0] as f32, a[1][1] as f32, a[2][2] as f32], v.map(|c| c.map(|x| x as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{rotation_z, scale, translation, trs_matrix};

    fn close(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    /// Covariance `R S S R^T` of splat `i`.
    fn covariance(c: &SplatCloud, i: usize) -> Mat3 {
        let r = quaternion_to_matrix(c.rotations[i]);
        let s = c.scales[i];
        let mut out = [[0.0; 3]; 3];
        for (col, o) in out.iter_mut().enumerate() {
            for (row, v) in o.iter_mut().enumerate() {
                *v = (0..3).map(|k| r[k][row] * s[k] * s[k] * r[k][col]).sum();
            }
        }
        out
    }

    fn sample() -> SplatCloud {
        let mut c = SplatCloud::new(1);
        let rest: Vec<f32> = (0..9).map(|k| k as f32).collect();
        c.push([1.0, 2.0, 3.0], [0.1, 0.2, 0.3], [2.0, 0.0, 0.0, 0.0], 0.5, [0.0; 3], &rest);
        c.push([-1.0, 0.0, 0.0], [0.5, 0.1, 0.1], normalize_quaternion([1.0, 0.3, -0.2, 0.5]), 1.0, [1.0, -1.0, 0.0], &rest);
        c
    }

    #[test]
    fn push_normalizes_and_keeps_arrays_consistent() {
        let c = sample();
        assert!(c.is_consistent());
        assert_eq!(c.len(), 2);
        assert_eq!(c.rest_len(), 9);
        assert_eq!(c.rotations[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(c.rest_of(1)[8], 8.0);
        assert_eq!(c.bounds(), Some(([-1.0, 0.0, 0.0], [1.0, 2.0, 3.0])));
    }

    #[test]
    fn degree_and_rest_counts_match_the_inria_layout() {
        assert_eq!([0, 1, 2, 3].map(|d| 3 * rest_coefficients(d)), [0, 9, 24, 45]);
        assert_eq!(degree_of_rest_count(45), Some(3));
        assert_eq!(degree_of_rest_count(10), None);
        // Lowering then raising the degree keeps the degree 1 terms of each channel.
        let c = sample().with_degree(3);
        assert_eq!(c.rest_len(), 45);
        let r = c.rest_of(0);
        assert_eq!((r[0], r[2], r[3], r[15], r[17], r[30]), (0.0, 2.0, 0.0, 3.0, 5.0, 6.0));
        assert_eq!(c.with_degree(1).rest, sample().rest);
    }

    #[test]
    fn linear_color_round_trips_through_the_dc_term() {
        let mut c = sample();
        // dc = 0 gives the display gray 0.5.
        assert!(close(c.display_color(0)[0], 0.5, 1e-6));
        c.set_linear_color(1, [0.2, 0.7, 0.0]);
        let back = c.linear_color(1);
        assert!(close(back[0], 0.2, 1e-4) && close(back[1], 0.7, 1e-4) && close(back[2], 0.0, 1e-4), "{back:?}");
        assert!(c.rest_of(1).iter().all(|&v| v == 0.0), "the view-dependent terms are cleared");
        assert_eq!(c.rest_of(0)[1], 1.0, "other splats keep theirs");
    }

    #[test]
    fn quaternion_matrix_round_trip() {
        for q in [[1.0, 0.0, 0.0, 0.0], normalize_quaternion([0.2, 0.9, -0.3, 0.1]), normalize_quaternion([-0.1, 0.1, 0.1, 0.98])] {
            let back = matrix_to_quaternion(&quaternion_to_matrix(q));
            let sign = if back[0] * q[0] + back[1] * q[1] + back[2] * q[2] + back[3] * q[3] < 0.0 { -1.0 } else { 1.0 };
            for k in 0..4 {
                assert!(close(back[k] * sign, q[k], 1e-5), "{q:?} {back:?}");
            }
        }
    }

    fn assert_covariance(m: &Mat4, original: &SplatCloud) {
        let t = original.transformed(m);
        let a: Mat3 = [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]];
        for i in 0..original.len() {
            let s = covariance(original, i);
            // Expected: A S A^T.
            let mut expected = [[0.0f32; 3]; 3];
            for (col, e) in expected.iter_mut().enumerate() {
                for (row, v) in e.iter_mut().enumerate() {
                    let mut sum = 0.0;
                    for k in 0..3 {
                        for l in 0..3 {
                            sum += a[k][row] * s[l][k] * a[l][col];
                        }
                    }
                    *v = sum;
                }
            }
            let got = covariance(&t, i);
            for col in 0..3 {
                for row in 0..3 {
                    assert!(close(got[col][row], expected[col][row], 1e-4), "splat {i}: {got:?} != {expected:?}");
                }
            }
            assert!(close(t.rotations[i].iter().map(|v| v * v).sum::<f32>(), 1.0, 1e-4));
        }
    }

    #[test]
    fn transform_moves_centers_and_transforms_covariances() {
        let c = sample();
        let m = trs_matrix([1.0, -2.0, 0.5], [20.0, 40.0, -10.0], [2.0, 2.0, 2.0]);
        let t = c.transformed(&m);
        let p = transform_point(&m, c.positions[1]);
        assert_eq!(t.positions[1], p);
        assert_covariance(&m, &c);
        assert_covariance(&translation([3.0, 0.0, 0.0]), &c);
        // Mirror and non-uniform scale.
        assert_covariance(&scale([-1.0, 1.0, 1.0]), &c);
        assert_covariance(&crate::render3d::multiply(&rotation_z(30.0), &scale([1.0, 3.0, 0.5])), &c);
    }

    /// Color of splat `i` seen along `d` (display value, before clamping).
    fn sh_color(c: &SplatCloud, i: usize, d: [f32; 3]) -> [f32; 3] {
        let basis = sh_basis(d);
        let k = rest_coefficients(c.sh_degree);
        let rest = c.rest_of(i);
        std::array::from_fn(|ch| 0.5 + c.dc[i][ch] * basis[0] + (0..k).map(|j| rest[ch * k + j] * basis[j + 1]).sum::<f32>())
    }

    #[test]
    fn rotated_spherical_harmonics_follow_the_view_directions() {
        let mut c = SplatCloud::new(3);
        let rest: Vec<f32> = (0..45).map(|k| ((k * 37 % 11) as f32 - 5.0) * 0.1).collect();
        c.push([0.0; 3], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 1.0, [0.2, -0.1, 0.3], &rest);
        for m in [rotation_z(30.0), scale([1.0, -1.0, -1.0]), trs_matrix([0.0; 3], [-90.0, 0.0, 0.0], [1.0; 3]), scale([-2.0, 2.0, 2.0])] {
            let t = c.transformed(&m);
            for d in [[0.0, 0.0, 1.0], [0.6, 0.0, 0.8], [-0.48, 0.6, 0.64]] {
                // The new cloud seen along M d looks like the old one seen along d.
                let md = crate::geometry::transform_point(&m, d);
                let n = (md[0] * md[0] + md[1] * md[1] + md[2] * md[2]).sqrt();
                let md = md.map(|v| v / n);
                let (before, after) = (sh_color(&c, 0, d), sh_color(&t, 0, md));
                for k in 0..3 {
                    assert!(close(before[k], after[k], 1e-4), "{m:?} {d:?}: {before:?} != {after:?}");
                }
            }
        }
    }

    #[test]
    fn retain_and_append_keep_attributes_together() {
        let c = sample();
        let only_second = c.retain_indices(|i| i == 1);
        assert_eq!(only_second.len(), 1);
        assert_eq!(only_second.positions[0], [-1.0, 0.0, 0.0]);
        assert_eq!(only_second.dc[0], [1.0, -1.0, 0.0]);
        let mut both = only_second.clone();
        both.append(&SplatCloud::new(0));
        assert_eq!(both.sh_degree, 0);
        let mut degree0 = SplatCloud::new(0);
        degree0.push([0.0; 3], [1.0; 3], [1.0, 0.0, 0.0, 0.0], 1.0, [0.0; 3], &[]);
        let mut mixed = c.clone();
        mixed.append(&degree0);
        assert_eq!(mixed.len(), 3);
        assert_eq!(mixed.sh_degree, 0);
        assert!(mixed.is_consistent());
    }
}
