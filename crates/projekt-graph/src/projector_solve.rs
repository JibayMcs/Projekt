//! Projector alignment: finds the position, the orientation, the focal length and the lens shift
//! of a projector from pairs "point of the 3D model, position on the projected image". Pure
//! functions, without native dependency, used by `channels.projector_align`.
//!
//! The pairs are kept in a text parameter: `[{"x": 0, "y": 0, "z": 0, "u": 0.5, "v": 0.5}, ...]`
//! where `x`, `y`, `z` is the point in the space of the Render 3D scene (Y up) and `u`, `v` its
//! position on the projected image, from (0, 0) at the top left to (1, 1) at the bottom right.
//! A point chosen on the model and not placed yet has neither `u` nor `v`; `"off": true` sets a
//! point aside. Both keep their place in the list, hence their number (see [`AlignPoint`]).
//!
//! Method: poses are estimated for a few focal lengths and lens shifts (homography for a flat
//! set, POSIT otherwise), then each is refined on the error in pixels (Levenberg-Marquardt).
//! The best one is kept only if the pairs determine it: a result that another projector would
//! explain as well, or that one pixel of error would move far away, is refused. See
//! `docs/dev/td/calage-3d.md`.

use serde::{Deserialize, Serialize};

use crate::camera::CameraSettings;

type Vec3 = [f64; 3];
type Mat3 = [[f64; 3]; 3];

/// Vertical fields of view accepted for a result, in degrees.
pub const FOV_LIMITS: (f64, f64) = (1.0, 150.0);
/// Largest lens shift accepted for a result, in image sizes.
pub const SHIFT_LIMIT: f64 = 2.0;
/// Most pairs read from the parameter.
pub const MAX_PAIRS: usize = 256;

/// Thickness of a set of points over its extent, under which it is flat (or, for the second
/// extent, aligned).
const FLAT: f64 = 1e-3;
const ALIGNED: f64 = 1e-2;
/// Error expected on a pointed position, in pixels.
const CLICK_ERROR: f64 = 1.0;
/// Largest standard deviation of the position of the projector, over its distance, that an error
/// of [`CLICK_ERROR`] may cause.
const MAX_UNCERTAINTY: f64 = 0.1;
/// Up to this number of pairs, the search of a suspect solves again from scratch without each.
const FULL_SEARCH_PAIRS: usize = 12;

/// A point of the model and where it must fall on the projected image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignPair {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Position on the image, from the left (0) to the right (1).
    pub u: f64,
    /// Position on the image, from the top (0) to the bottom (1).
    pub v: f64,
}

/// An entry of the `pairs` parameter: a point of the model, its position on the image once it is
/// placed, and whether it counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignPoint {
    pub model: [f64; 3],
    /// Position on the image (u, v); `None` until it is placed.
    pub place: Option<[f64; 2]>,
    /// Set aside: kept in the list, ignored by the computation.
    pub off: bool,
}

impl AlignPoint {
    /// The pair to solve; `None` for a point set aside or not placed yet.
    pub fn pair(&self) -> Option<AlignPair> {
        let [x, y, z] = self.model;
        self.place.filter(|_| !self.off).map(|[u, v]| AlignPair { x, y, z, u, v })
    }
}

/// An entry as it is written.
#[derive(Serialize, Deserialize)]
struct Row {
    x: f64,
    y: f64,
    z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    u: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    v: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    off: bool,
}

/// Reads all the entries of the `pairs` parameter; an empty text is an empty list.
pub fn parse_points(text: &str) -> Result<Vec<AlignPoint>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let bad = |e: String| projekt_i18n::t!("engine.projector_align.bad_pairs", e = e);
    let rows: Vec<Row> = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    if rows.len() > MAX_PAIRS {
        return Err(projekt_i18n::t!("engine.projector_align.too_many", max = MAX_PAIRS));
    }
    let point = |(i, r): (usize, Row)| {
        let place = match (r.u, r.v) {
            (Some(u), Some(v)) => Some([u, v]),
            (None, None) => None,
            (u, _) => return Err(bad(format!("[{i}] {}?", if u.is_none() { "u" } else { "v" }))),
        };
        Ok(AlignPoint { model: [r.x, r.y, r.z], place, off: r.off })
    };
    rows.into_iter().enumerate().map(point).collect()
}

/// Text of the `pairs` parameter (empty without points).
pub fn write_points(points: &[AlignPoint]) -> String {
    if points.is_empty() {
        return String::new();
    }
    let row = |p: &AlignPoint| {
        let ([x, y, z], place) = (p.model, p.place);
        Row { x, y, z, u: place.map(|q| q[0]), v: place.map(|q| q[1]), off: p.off }
    };
    serde_json::to_string(&points.iter().map(row).collect::<Vec<_>>()).expect("plain data serializes")
}

/// The pairs to solve, and the index in `points` of each.
pub fn active_pairs(points: &[AlignPoint]) -> (Vec<AlignPair>, Vec<usize>) {
    points.iter().enumerate().filter_map(|(i, p)| Some((p.pair()?, i))).unzip()
}

/// Reads the pairs to solve of the `pairs` parameter; an empty text is an empty list.
pub fn parse_pairs(text: &str) -> Result<Vec<AlignPair>, String> {
    Ok(active_pairs(&parse_points(text)?).0)
}

/// Text of the `pairs` parameter (empty without pairs).
pub fn write_pairs(pairs: &[AlignPair]) -> String {
    let point = |p: &AlignPair| AlignPoint { model: [p.x, p.y, p.z], place: Some([p.u, p.v]), off: false };
    write_points(&pairs.iter().map(point).collect::<Vec<_>>())
}

/// What is known of the projector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolveOptions {
    /// Size of the projected image, in pixels.
    pub width: f64,
    pub height: f64,
    /// Known vertical field of view in degrees; `None` to find it.
    pub fov: Option<f64>,
    /// Known lens shift (see [`CameraSettings::shift_x`]); `None` to find it.
    pub shift: Option<[f64; 2]>,
    /// Largest mean error, in pixels, of a valid result.
    pub tolerance: f64,
}

impl Default for SolveOptions {
    fn default() -> Self {
        Self { width: 1920.0, height: 1080.0, fov: None, shift: None, tolerance: 5.0 }
    }
}

impl SolveOptions {
    /// Number of unknowns: six for the pose, one for the focal length, two for the lens shift.
    pub fn unknowns(&self) -> usize {
        6 + usize::from(self.fov.is_none()) + 2 * usize::from(self.shift.is_none())
    }

    /// Fewest distinct pairs that determine these unknowns.
    pub fn min_pairs(&self) -> usize {
        match (self.fov, self.shift) {
            (_, Some(_)) => 4,
            (Some(_), None) => 5,
            (None, None) => 6,
        }
    }
}

/// Why no projector is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SolveError {
    /// Fewer distinct pairs than [`SolveOptions::min_pairs`].
    NotEnough { count: usize, needed: usize },
    /// A value is not a number, or the size of the image is not positive.
    InvalidValue,
    /// The points of the model are all on one line, or at the same place.
    AlignedPoints,
    /// The positions on the image are all on one line, or at the same place.
    AlignedPositions,
    /// A flat set of points cannot give both the focal length and the lens shift.
    FlatNeedsLock,
    /// The pairs fit projectors too different from one another.
    Undetermined,
    /// Two distinct projectors fit the pairs equally well.
    Ambiguous,
    /// The pairs only fit a projector with the scene behind it, or a mirrored image.
    Behind,
    /// The only fit has a field of view or a lens shift no projector has.
    OutOfRange,
    /// No projector fits the pairs at all.
    NoFit,
    /// No projector fits all the pairs, but one fits them without this one (index from 0).
    WrongPair(usize),
}

impl SolveError {
    /// The same reason, naming the entries of the list `numbers` comes from (see
    /// [`active_pairs`]) instead of the pairs that were solved.
    pub fn renumbered(self, numbers: &[usize]) -> Self {
        match self {
            Self::WrongPair(i) => Self::WrongPair(numbers.get(i).copied().unwrap_or(i)),
            other => other,
        }
    }
}

impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            Self::NotEnough { count, needed } => projekt_i18n::t!("engine.projector_align.not_enough", count = count, needed = needed),
            Self::InvalidValue => projekt_i18n::t!("engine.projector_align.invalid_value"),
            Self::AlignedPoints => projekt_i18n::t!("engine.projector_align.aligned_points"),
            Self::AlignedPositions => projekt_i18n::t!("engine.projector_align.aligned_positions"),
            Self::FlatNeedsLock => projekt_i18n::t!("engine.projector_align.flat_needs_lock"),
            Self::Undetermined => projekt_i18n::t!("engine.projector_align.undetermined"),
            Self::Ambiguous => projekt_i18n::t!("engine.projector_align.ambiguous"),
            Self::Behind => projekt_i18n::t!("engine.projector_align.behind"),
            Self::OutOfRange => projekt_i18n::t!("engine.projector_align.out_of_range"),
            Self::NoFit => projekt_i18n::t!("engine.projector_align.no_fit"),
            Self::WrongPair(index) => projekt_i18n::t!("engine.projector_align.wrong_pair", pair = index + 1),
        })
    }
}

/// The projector found.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    /// The projector as an orbit camera. The elevation goes up to 90 degrees (a projector that
    /// points straight down) and the field of view may leave the range of the parameters: see
    /// [`crate::camera::EXACT_CAMERA_CHANNEL`].
    pub settings: CameraSettings,
    pub position: [f64; 3],
    /// Distance in pixels between each pair and where `settings` puts its point.
    pub errors: Vec<f64>,
    pub mean_error: f64,
    /// The mean error is within [`SolveOptions::tolerance`].
    pub valid: bool,
    /// Index of the pair that contradicts all the others, if there is one.
    pub suspect: Option<usize>,
}

/// Where a point of the scene falls on the image of `settings`, as (u, v) from the top left;
/// `None` behind the camera. Same projection as the Render 3D, in double precision.
pub fn project(settings: &CameraSettings, aspect: f64, point: Vec3) -> Option<[f64; 2]> {
    let s = settings.values().map(f64::from);
    let [azimuth, elevation, distance, fov, tx, ty, tz, roll, shift_x, shift_y] = s;
    let ((sa, ca), (se, ce)) = (azimuth.to_radians().sin_cos(), elevation.to_radians().sin_cos());
    let back = [ce * sa, se, ce * ca];
    let (right, up) = ([ca, 0.0, -sa], [-se * sa, ce, -se * ca]);
    let (sr, cr) = roll.to_radians().sin_cos();
    let (right, up): (Vec3, Vec3) =
        (std::array::from_fn(|k| right[k] * cr - up[k] * sr), std::array::from_fn(|k| up[k] * cr + right[k] * sr));
    let eye: Vec3 = std::array::from_fn(|k| [tx, ty, tz][k] + distance * back[k]);
    let v = sub(point, eye);
    let depth = -dot(v, back);
    if depth <= 0.0 {
        return None;
    }
    let f = 0.5 / (fov.to_radians() / 2.0).tan();
    Some([0.5 + f * dot(v, right) / depth / aspect - shift_x, 0.5 - f * dot(v, up) / depth + shift_y])
}

/// Finds the projector that puts every point of `pairs` at its position on the image.
pub fn solve(pairs: &[AlignPair], options: &SolveOptions) -> Result<Solution, SolveError> {
    let known = [options.width, options.height, options.fov.unwrap_or(45.0)];
    let numbers = pairs.iter().flat_map(|p| [p.x, p.y, p.z, p.u, p.v]).chain(options.shift.into_iter().flatten());
    if known.iter().any(|v| !v.is_finite() || *v <= 0.0) || known[2] >= 179.0 || numbers.into_iter().any(|v| !v.is_finite() || v.abs() > 1e12) {
        return Err(SolveError::InvalidValue);
    }
    let needed = options.min_pairs();
    let count = distinct(pairs);
    if count < needed {
        return Err(SolveError::NotEnough { count, needed });
    }

    let problem = Problem::new(pairs, options)?;
    let fits = problem.fits();
    let best = *fits.first().ok_or(SolveError::NoFit)?;
    let good = best.rms <= options.tolerance;
    if !good && !problem.flat {
        // Seen from the front, a scene behind the projector is a mirrored one.
        let mirrored = problem.mirrored().fits().first().map(|f| f.rms);
        if mirrored.is_some_and(|m| m < 0.25 * best.rms && m <= options.tolerance) {
            return Err(SolveError::Behind);
        }
    }
    if good {
        if problem.uncertainty(&best.view).is_none_or(|u| u > MAX_UNCERTAINTY) {
            return Err(SolveError::Undetermined);
        }
        let limit = (1.5 * best.rms).max(CLICK_ERROR);
        if fits.iter().any(|f| f.rms < limit && f.view.differs(&best.view)) {
            return Err(SolveError::Ambiguous);
        }
    }

    let suspect = problem.suspect(&best);
    let refusal = |e: SolveError| suspect.map_or(e, SolveError::WrongPair);
    let (settings, position) = problem.settings(&best.view);
    let fov = f64::from(settings.fov);
    let shift = f64::from(settings.shift_x.abs().max(settings.shift_y.abs()));
    if !(FOV_LIMITS.0..=FOV_LIMITS.1).contains(&fov) || shift > SHIFT_LIMIT || settings.values().iter().any(|v| !v.is_finite()) {
        return Err(refusal(SolveError::OutOfRange));
    }
    // Measured on the settings as they are published, rounding included.
    let aspect = options.width / options.height;
    let errors: Option<Vec<f64>> = pairs
        .iter()
        .map(|p| {
            let [u, v] = project(&settings, aspect, [p.x, p.y, p.z])?;
            Some(((u - p.u) * options.width).hypot((v - p.v) * options.height))
        })
        .collect();
    let errors = errors.ok_or_else(|| refusal(SolveError::Behind))?;
    let mean_error = errors.iter().sum::<f64>() / errors.len() as f64;
    Ok(Solution { settings, position, errors, mean_error, valid: mean_error <= options.tolerance, suspect })
}

/// Number of pairs whose point of the model is not the one of an earlier pair.
pub fn distinct(pairs: &[AlignPair]) -> usize {
    (0..pairs.len()).filter(|&i| !pairs[..i].iter().any(|q| (q.x, q.y, q.z) == (pairs[i].x, pairs[i].y, pairs[i].z))).count()
}

// ---------------------------------------------------------------------------------------------
// Small linear algebra

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalized(a: Vec3) -> Option<Vec3> {
    let n = dot(a, a).sqrt();
    (n > 1e-12 && n.is_finite()).then(|| a.map(|v| v / n))
}

/// `m * v`, `m` given by its rows.
fn apply(m: &Mat3, v: Vec3) -> Vec3 {
    std::array::from_fn(|r| dot(m[r], v))
}

/// `transpose(m) * v`.
fn apply_transposed(m: &Mat3, v: Vec3) -> Vec3 {
    std::array::from_fn(|c| (0..3).map(|r| m[r][c] * v[r]).sum())
}

fn product(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The rotation whose first two rows are close to `a` and `b`, treated alike.
fn rotation_from(a: Vec3, b: Vec3) -> Option<Mat3> {
    let (a, b) = (normalized(a)?, normalized(b)?);
    let sum = normalized(std::array::from_fn(|k| a[k] + b[k]))?;
    let difference = normalized(sub(a, b))?;
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let x: Vec3 = std::array::from_fn(|k| (sum[k] + difference[k]) * h);
    let y: Vec3 = std::array::from_fn(|k| (sum[k] - difference[k]) * h);
    Some([x, y, cross(x, y)])
}

/// Rotation of `|w|` radians around `w`.
fn rotation(w: Vec3) -> Mat3 {
    let angle = dot(w, w).sqrt();
    let [x, y, z] = w;
    let (a, b) = if angle < 1e-9 { (1.0, 0.5) } else { (angle.sin() / angle, (1.0 - angle.cos()) / (angle * angle)) };
    let skew = [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]];
    let square = product(&skew, &skew);
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(u8::from(r == c)) + a * skew[r][c] + b * square[r][c]))
}

/// Eigenvalues (ascending) and eigenvectors of a symmetric matrix, by Jacobi rotations.
#[allow(clippy::needless_range_loop)]
fn eigen<const N: usize>(mut m: [[f64; N]; N]) -> [(f64, [f64; N]); N] {
    let mut vectors: [[f64; N]; N] = std::array::from_fn(|r| std::array::from_fn(|c| f64::from(u8::from(r == c))));
    for _ in 0..60 {
        let off: f64 = (0..N).flat_map(|r| (0..r).map(move |c| (r, c))).map(|(r, c)| m[r][c] * m[r][c]).sum();
        let diagonal: f64 = (0..N).map(|k| m[k][k] * m[k][k]).sum();
        if off <= 1e-32 * diagonal {
            break;
        }
        for p in 0..N {
            for q in p + 1..N {
                if m[p][q] == 0.0 {
                    continue;
                }
                let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
                let t = if theta >= 0.0 { 1.0 } else { -1.0 } / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..N {
                    let (a, b) = (m[k][p], m[k][q]);
                    (m[k][p], m[k][q]) = (c * a - s * b, s * a + c * b);
                }
                for k in 0..N {
                    let (a, b) = (m[p][k], m[q][k]);
                    (m[p][k], m[q][k]) = (c * a - s * b, s * a + c * b);
                }
                for k in 0..N {
                    let (a, b) = (vectors[p][k], vectors[q][k]);
                    (vectors[p][k], vectors[q][k]) = (c * a - s * b, s * a + c * b);
                }
            }
        }
    }
    let mut out: [(f64, [f64; N]); N] = std::array::from_fn(|k| (m[k][k], vectors[k]));
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Solves `m x = b` on the first `n` rows and columns; `None` if singular. `m` is symmetric
/// positive: its scale is taken out so that the pivots compare.
#[allow(clippy::needless_range_loop)]
fn solve_linear(m: &[[f64; 9]; 9], b: &[f64; 9], n: usize) -> Option<[f64; 9]> {
    let mut scale = [0.0; 9];
    for k in 0..n {
        if m[k][k].is_nan() || m[k][k] <= 0.0 {
            return None;
        }
        scale[k] = 1.0 / m[k][k].sqrt();
    }
    // Cholesky of the matrix scaled to a unit diagonal.
    let mut l = [[0.0; 9]; 9];
    for r in 0..n {
        for c in 0..=r {
            let mut v = m[r][c] * scale[r] * scale[c];
            for k in 0..c {
                v -= l[r][k] * l[c][k];
            }
            if r == c {
                if v.is_nan() || v <= 1e-15 {
                    return None;
                }
                l[r][r] = v.sqrt();
            } else {
                l[r][c] = v / l[c][c];
            }
        }
    }
    let mut x = [0.0; 9];
    for r in 0..n {
        let v = b[r] * scale[r] - (0..r).map(|k| l[r][k] * x[k]).sum::<f64>();
        x[r] = v / l[r][r];
    }
    for r in (0..n).rev() {
        let v = x[r] - (r + 1..n).map(|k| l[k][r] * x[k]).sum::<f64>();
        x[r] = v / l[r][r];
    }
    for k in 0..n {
        x[k] *= scale[k];
    }
    Some(x)
}

// ---------------------------------------------------------------------------------------------
// Problem

/// A projector in the units of the [`Problem`]: `rotation` and `translation` bring a point into
/// its frame (x right, y down, z forward), the image is `focal * (x, y) / z + center`.
#[derive(Debug, Clone, Copy)]
struct View {
    rotation: Mat3,
    translation: Vec3,
    focal: f64,
    center: [f64; 2],
}

impl View {
    fn position(&self) -> Vec3 {
        apply_transposed(&self.rotation, self.translation).map(|v| -v)
    }

    /// True when the two projectors are visibly not the same one.
    fn differs(&self, other: &View) -> bool {
        let (a, b) = (self.position(), other.position());
        let gap = sub(a, b);
        let trace: f64 = (0..3).map(|r| dot(self.rotation[r], other.rotation[r])).sum();
        let turned = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos();
        dot(gap, gap).sqrt() > 0.1 * other.translation[2].abs() || turned > 0.1
    }
}

/// A refined projector and its error, in pixels.
#[derive(Debug, Clone, Copy)]
struct Fit {
    view: View,
    rms: f64,
}

/// The pairs, centered and scaled: points of the model around the origin at a mean distance of
/// 1, positions on the image from its center, in image heights (y down).
#[derive(Clone)]
struct Problem {
    points: Vec<Vec3>,
    image: Vec<[f64; 2]>,
    origin: Vec3,
    scale: f64,
    /// Main axes of the points, the last one across the thinnest extent (right-handed).
    axes: Mat3,
    /// All the points are in one plane.
    flat: bool,
    /// Pixels per image height.
    height: f64,
    aspect: f64,
    fov: Option<f64>,
    shift: Option<[f64; 2]>,
}

/// Extents of points around their mean along their main axes, ascending.
fn extents<const N: usize>(points: &[[f64; N]]) -> [(f64, [f64; N]); N] {
    let n = points.len().max(1) as f64;
    let mean: [f64; N] = std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f64>() / n);
    let mut m = [[0.0; N]; N];
    for p in points {
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v += (p[r] - mean[r]) * (p[c] - mean[c]) / n;
            }
        }
    }
    eigen(m).map(|(value, axis)| (value.max(0.0).sqrt(), axis))
}

impl Problem {
    fn new(pairs: &[AlignPair], options: &SolveOptions) -> Result<Self, SolveError> {
        let n = pairs.len() as f64;
        let raw: Vec<Vec3> = pairs.iter().map(|p| [p.x, p.y, p.z]).collect();
        let origin: Vec3 = std::array::from_fn(|k| raw.iter().map(|p| p[k]).sum::<f64>() / n);
        let scale = raw.iter().map(|p| dot(sub(*p, origin), sub(*p, origin)).sqrt()).sum::<f64>() / n;
        if scale <= 0.0 {
            return Err(SolveError::AlignedPoints);
        }
        let points: Vec<Vec3> = raw.iter().map(|p| sub(*p, origin).map(|v| v / scale)).collect();
        let [(thin, _), (middle, second), (wide, first)] = extents(&points);
        if middle < ALIGNED * wide {
            return Err(SolveError::AlignedPoints);
        }
        let aspect = options.width / options.height;
        let image: Vec<[f64; 2]> = pairs.iter().map(|p| [(p.u - 0.5) * aspect, p.v - 0.5]).collect();
        let [(narrow, _), (long, _)] = extents(&image);
        if narrow < ALIGNED * long || long * options.height < CLICK_ERROR {
            return Err(SolveError::AlignedPositions);
        }
        let flat = thin < FLAT * wide;
        if flat && options.fov.is_none() && options.shift.is_none() {
            return Err(SolveError::FlatNeedsLock);
        }
        let axes = [first, second, cross(first, second)];
        Ok(Self { points, image, origin, scale, axes, flat, height: options.height, aspect, fov: options.fov, shift: options.shift })
    }

    /// The same pairs with the scene seen in a mirror.
    fn mirrored(&self) -> Self {
        let mut p = self.clone();
        p.points.iter_mut().for_each(|v| v[0] = -v[0]);
        let [first, second, _] = self.axes.map(|a| [-a[0], a[1], a[2]]);
        p.axes = [first, second, cross(first, second)];
        p
    }

    fn unknowns(&self) -> usize {
        6 + usize::from(self.fov.is_none()) + 2 * usize::from(self.shift.is_none())
    }

    /// Sum of the squared errors, in image heights; `None` if a point is behind the projector.
    fn cost(&self, view: &View) -> Option<f64> {
        let mut sum = 0.0;
        for (p, q) in self.points.iter().zip(&self.image) {
            let c = apply(&view.rotation, *p);
            let c: Vec3 = std::array::from_fn(|k| c[k] + view.translation[k]);
            if c[2] <= 1e-6 {
                return None;
            }
            for k in 0..2 {
                sum += (view.focal * c[k] / c[2] + view.center[k] - q[k]).powi(2);
            }
        }
        sum.is_finite().then_some(sum)
    }

    fn rms(&self, cost: f64) -> f64 {
        (cost / self.points.len() as f64).sqrt() * self.height
    }

    /// Normal equations of the errors at `view`: unknowns are a rotation (3), a translation (3),
    /// then the logarithm of the focal length and the center of the lens when they are free.
    fn normal_equations(&self, view: &View) -> ([[f64; 9]; 9], [f64; 9]) {
        let n = self.unknowns();
        let (mut a, mut b) = ([[0.0; 9]; 9], [0.0; 9]);
        for (p, q) in self.points.iter().zip(&self.image) {
            let turned = apply(&view.rotation, *p);
            let c: Vec3 = std::array::from_fn(|k| turned[k] + view.translation[k]);
            for k in 0..2 {
                let ratio = c[k] / c[2];
                // Derivative by the point in the frame of the projector.
                let mut d = [0.0; 3];
                d[k] = view.focal / c[2];
                d[2] = -view.focal * ratio / c[2];
                let mut row = [0.0; 9];
                row[..3].copy_from_slice(&cross(turned, d));
                row[3..6].copy_from_slice(&d);
                let mut at = 6;
                if self.fov.is_none() {
                    row[at] = view.focal * ratio;
                    at += 1;
                }
                if self.shift.is_none() {
                    row[at + k] = 1.0;
                }
                let error = view.focal * ratio + view.center[k] - q[k];
                for r in 0..n {
                    b[r] -= row[r] * error;
                    for c in 0..n {
                        a[r][c] += row[r] * row[c];
                    }
                }
            }
        }
        (a, b)
    }

    fn moved(&self, view: &View, step: &[f64; 9]) -> View {
        let mut out = *view;
        out.rotation = product(&rotation([step[0], step[1], step[2]]), &view.rotation);
        for k in 0..3 {
            out.translation[k] += step[3 + k];
        }
        let mut at = 6;
        if self.fov.is_none() {
            out.focal *= step[at].clamp(-1.0, 1.0).exp();
            at += 1;
        }
        if self.shift.is_none() {
            out.center[0] += step[at];
            out.center[1] += step[at + 1];
        }
        out
    }

    /// Levenberg-Marquardt from `view`.
    fn refine(&self, mut view: View, iterations: usize) -> Option<Fit> {
        let n = self.unknowns();
        let mut cost = self.cost(&view)?;
        let mut damping = 1e-3;
        'iterations: for _ in 0..iterations {
            let (a, b) = self.normal_equations(&view);
            loop {
                let mut damped = a;
                for (k, row) in damped.iter_mut().enumerate().take(n) {
                    row[k] += damping * row[k] + 1e-15;
                }
                let next = solve_linear(&damped, &b, n).map(|step| self.moved(&view, &step));
                match next.and_then(|v| Some((v, self.cost(&v)?))) {
                    Some((v, c)) if c < cost => {
                        let gain = (cost - c) / cost;
                        (view, cost) = (v, c);
                        damping = (damping * 0.2).max(1e-12);
                        if gain < 1e-10 || self.rms(cost) < 1e-7 {
                            break 'iterations;
                        }
                        break;
                    }
                    _ => {
                        damping *= 5.0;
                        if damping > 1e10 {
                            break 'iterations;
                        }
                    }
                }
            }
        }
        // The rotation products drift slowly from a rotation.
        view.rotation = rotation_from(view.rotation[0], view.rotation[1])?;
        let cost = self.cost(&view)?;
        Some(Fit { view, rms: self.rms(cost) })
    }

    /// Refined projectors from every first estimate, the best one first.
    fn fits(&self) -> Vec<Fit> {
        let mut fits: Vec<Fit> = self.estimates().into_iter().filter_map(|v| self.refine(v, 25)).collect();
        fits.sort_by(|a, b| a.rms.total_cmp(&b.rms));
        // The hopeless ones are dropped, the others are brought to the end of their descent.
        let limit = fits.first().map_or(0.0, |f| 20.0 * f.rms + 50.0);
        let mut fits: Vec<Fit> = fits.into_iter().filter(|f| f.rms <= limit).filter_map(|f| self.refine(f.view, 200)).collect();
        fits.sort_by(|a, b| a.rms.total_cmp(&b.rms));
        fits
    }

    /// First estimates, over a few focal lengths and lens shifts when they are free.
    fn estimates(&self) -> Vec<View> {
        let focal = |fov: f64| 0.5 / (fov.to_radians() / 2.0).tan();
        let focals = self.fov.map_or_else(|| [6.0, 14.0, 28.0, 50.0, 85.0].map(focal).to_vec(), |fov| vec![focal(fov)]);
        let centers = self.shift.map_or_else(|| vec![[0.0, 0.0], [0.0, 0.5], [0.0, -0.5]], |s| vec![[-s[0] * self.aspect, s[1]]]);
        let homography = self.homography();
        let mut out = Vec::new();
        for &focal in &focals {
            for &center in &centers {
                if let Some(h) = &homography {
                    out.extend(self.views_of_plane(h, focal, center));
                }
                if !self.flat {
                    out.extend(self.posit(focal, center));
                }
            }
        }
        out
    }

    /// Homography (rows) from the main plane of the points to the image.
    fn homography(&self) -> Option<Mat3> {
        let mut m = [[0.0; 9]; 9];
        for (p, q) in self.points.iter().zip(&self.image) {
            let (a, b) = (dot(self.axes[0], *p), dot(self.axes[1], *p));
            let [x, y] = *q;
            let rows = [[a, b, 1.0, 0.0, 0.0, 0.0, -x * a, -x * b, -x], [0.0, 0.0, 0.0, a, b, 1.0, -y * a, -y * b, -y]];
            for row in rows {
                for r in 0..9 {
                    for c in 0..9 {
                        m[r][c] += row[r] * row[c];
                    }
                }
            }
        }
        let [(_, h), ..] = eigen(m);
        let h = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], h[8]]];
        h.iter().flatten().all(|v| v.is_finite()).then_some(h)
    }

    /// The two poses a plane may have for this homography: the direct one, and the one with the
    /// plane tilted the other way, which looks alike from far away.
    fn views_of_plane(&self, h: &Mat3, focal: f64, center: [f64; 2]) -> Vec<View> {
        let column = |c: usize| -> Vec3 {
            [(h[0][c] - center[0] * h[2][c]) / focal, (h[1][c] - center[1] * h[2][c]) / focal, h[2][c]]
        };
        let (a, b, t) = (column(0), column(1), column(2));
        let size = (dot(a, a) * dot(b, b)).sqrt().sqrt();
        if size < 1e-12 || t[2] == 0.0 {
            return Vec::new();
        }
        let k = t[2].signum() / size;
        let (a, b, translation) = (a.map(|v| v * k), b.map(|v| v * k), t.map(|v| v * k));
        let Some(sight) = normalized(translation) else { return Vec::new() };
        let flip = |v: Vec3| -> Vec3 { std::array::from_fn(|i| v[i] - 2.0 * dot(sight, v) * sight[i]) };
        [(a, b), (flip(a), flip(b))]
            .into_iter()
            .filter_map(|(a, b)| {
                // `rotation_from` gives the images of the axes of the plane, as rows.
                let images = rotation_from(a, b)?;
                let rotation = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| images[k][r] * self.axes[k][c]).sum()));
                Some(View { rotation, translation, focal, center })
            })
            .collect()
    }

    /// Pose of points that are not in one plane (POSIT, DeMenthon and Davis): the image is first
    /// taken as a scaled orthographic one, then corrected by the depths found.
    fn posit(&self, focal: f64, center: [f64; 2]) -> Option<View> {
        let n = self.points.len() as f64;
        let axes = extents(&self.points);
        if axes[0].0 <= 0.0 {
            return None;
        }
        let mut weights = vec![1.0; self.points.len()];
        let mut view = None;
        for _ in 0..20 {
            let (mut rows, mut offset) = ([[0.0; 3]; 2], [0.0; 2]);
            for k in 0..2 {
                let mut moment = [0.0; 3];
                for ((p, q), w) in self.points.iter().zip(&self.image).zip(&weights) {
                    let v = (q[k] - center[k]) * w;
                    offset[k] += v / n;
                    for i in 0..3 {
                        moment[i] += p[i] * v / n;
                    }
                }
                // Inverse of the covariance of the points, on its axes.
                for (extent, axis) in &axes {
                    let g = dot(*axis, moment) / (extent * extent);
                    for i in 0..3 {
                        rows[k][i] += g * axis[i];
                    }
                }
            }
            let size = (dot(rows[0], rows[0]) * dot(rows[1], rows[1])).sqrt().sqrt();
            if size.is_nan() || size <= 1e-12 {
                break;
            }
            let Some(rotation) = rotation_from(rows[0], rows[1]) else { break };
            let depth = focal / size;
            view = Some(View { rotation, translation: [offset[0] / size, offset[1] / size, depth], focal, center });
            for (w, p) in weights.iter_mut().zip(&self.points) {
                *w = (1.0 + dot(rotation[2], *p) / depth).max(0.1);
            }
        }
        // Every point in front, so that the refinement can start.
        let mut view: View = view?;
        let nearest = self.points.iter().map(|p| dot(view.rotation[2], *p)).fold(f64::MAX, f64::min);
        view.translation[2] = view.translation[2].max(0.1 - nearest);
        Some(view)
    }

    /// Standard deviation of the position of the projector over its distance, for an error of
    /// [`CLICK_ERROR`] on every position; `None` if the pairs leave a direction free.
    fn uncertainty(&self, view: &View) -> Option<f64> {
        let (a, _) = self.normal_equations(view);
        let n = self.unknowns();
        let t = view.translation;
        // The position moves by `step + translation x turn` in the frame of the projector.
        let mut variance = 0.0;
        for k in 0..3 {
            let mut unit = [0.0; 3];
            unit[k] = 1.0;
            let mut row = [0.0; 9];
            row[..3].copy_from_slice(&cross(unit, t));
            row[3 + k] = 1.0;
            let x = solve_linear(&a, &row, n)?;
            variance += (0..n).map(|i| row[i] * x[i]).sum::<f64>();
        }
        let out = variance.max(0.0).sqrt() * CLICK_ERROR / self.height / t[2];
        out.is_finite().then_some(out)
    }

    /// Orbit camera of `view`, and its position in the scene.
    fn settings(&self, view: &View) -> (CameraSettings, Vec3) {
        let at = view.position();
        let position: Vec3 = std::array::from_fn(|k| self.origin[k] + self.scale * at[k]);
        let [right, down, forward] = view.rotation;
        let back = forward.map(|v| -v);
        let horizontal = back[0].hypot(back[2]);
        // Straight up or down, the azimuth and the roll are the same turn: the roll takes it.
        let azimuth = if horizontal < 1e-9 { 0.0 } else { back[0].atan2(back[2]) };
        let elevation = back[1].atan2(horizontal);
        let ((sa, ca), (se, ce)) = (azimuth.sin_cos(), elevation.sin_cos());
        let (level, above) = ([ca, 0.0, -sa], [-se * sa, ce, -se * ca]);
        let up = down.map(|v| -v);
        let roll = dot(up, level).atan2(dot(up, above));
        debug_assert!(dot(cross(right, up), back) > 0.0);
        // The target is on the axis of the lens, at the depth of the points.
        let distance = (view.translation[2] * self.scale).max(0.1);
        let target: Vec3 = std::array::from_fn(|k| position[k] + forward[k] * distance);
        let settings = CameraSettings {
            azimuth: azimuth.to_degrees() as f32,
            elevation: elevation.to_degrees() as f32,
            distance: distance as f32,
            fov: (2.0 * (0.5 / view.focal).atan()).to_degrees() as f32,
            target_x: target[0] as f32,
            target_y: target[1] as f32,
            target_z: target[2] as f32,
            roll: roll.to_degrees() as f32,
            shift_x: (-view.center[0] / self.aspect) as f32,
            shift_y: view.center[1] as f32,
        };
        (settings, position)
    }

    /// Without the pair at `index`.
    fn without(&self, index: usize) -> Self {
        let mut p = self.clone();
        p.points.remove(index);
        p.image.remove(index);
        p
    }

    /// The pair whose removal makes all the others agree: largest errors are not enough, a wrong
    /// pair also pulls the projector away from the right ones.
    fn suspect(&self, best: &Fit) -> Option<usize> {
        let n = self.points.len();
        // Without redundancy left, removing any pair would make the others agree.
        if best.rms <= CLICK_ERROR || 2 * (n - 1) < self.unknowns() + 2 {
            return None;
        }
        let mut without: Vec<(f64, usize, View)> = (0..n)
            .filter_map(|i| {
                let p = self.without(i);
                let here = p.refine(best.view, 100);
                let anew = if n <= FULL_SEARCH_PAIRS { p.fits().first().copied() } else { None };
                let fit = here.into_iter().chain(anew).min_by(|a, b| a.rms.total_cmp(&b.rms))?;
                Some((fit.rms, i, fit.view))
            })
            .collect();
        without.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (rms, index, view) = *without.first()?;
        let second = without.get(1).map_or(f64::MAX, |w| w.0);
        let mut alone = self.clone();
        alone.points = vec![self.points[index]];
        alone.image = vec![self.image[index]];
        // Behind the projector of the others: as wrong as it gets.
        let error = alone.cost(&view).map_or(f64::MAX, |c| alone.rms(c));
        (error > (5.0 * rms).max(3.0 * CLICK_ERROR) && rms < 0.5 * best.rms && second > 1.5 * rms).then_some(index)
    }
}

#[cfg(test)]
#[path = "projector_solve_tests.rs"]
mod tests;
