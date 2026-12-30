//! What the measurements of a camera are for: an image that looks straight from the place of the
//! camera, by one projector or by several that share it.
//!
//! The wanted image is a [`Frame`] drawn on the photo. Each projector has a [`CameraMap`], from
//! the camera to its own pixels, so the place of each point of the image is known in each
//! projector: [`plan`] fits the control points of a `texture.grid_warp` on it by least squares.
//! Past the measured area the grid goes on smoothly, but the image is only kept there within
//! [`REACH`]: further, nothing proves where the light would fall.
//!
//! Several projectors share the light point by point: the weight of each follows its distance to
//! the edge of its own area, whatever the shape of the overlap, and the weights always add up to
//! one. They are written in a mask image, encoded for the gamma of the projectors.
//!
//! [`build`] turns the result into a single batch of [`Command`]s (one undo step). No graphics
//! card, no file and no interface here.

use projekt_i18n::t;

use crate::resolution::SIDE_MAX;
use crate::structured_light::CameraMap;
use crate::{Command, Graph, NodeId, ParamValue, PortType};

/// How far from a measured point the image may go on, as a part of the diagonal of the frame.
pub const REACH: f64 = 0.03;
/// Usual gamma of a projector.
pub const DEFAULT_GAMMA: f32 = 2.2;
pub const MAX_PROJECTORS: usize = 8;
/// Largest number of control points of `texture.grid_warp` across and down, and the smaller grids
/// tried first: fewer points are easier to adjust by hand.
const GRIDS: [usize; 3] = [5, 9, 17];
/// Positions the points of `texture.grid_warp` can hold.
const POINT_RANGE: [f64; 2] = [-2.0, 3.0];
/// Longest side of the image of the weights.
const RASTER: usize = 960;
/// Points read in the measurement along each side of the part of a projector.
const SAMPLES: usize = 96;
/// Part of the frame a projector must light to be of use.
const MIN_PART: f64 = 0.005;
/// Part of the frame from which an unknown area is worth a mask, for a single projector.
const MIN_UNKNOWN: f64 = 0.002;

// ---- the frame -------------------------------------------------------------------------------

/// Where the image must appear on the photo, in camera pixels: top left, top right, bottom right,
/// bottom left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub corners: [[f64; 2]; 4],
}

impl Frame {
    pub fn rectangle([x, y]: [f64; 2], [w, h]: [f64; 2]) -> Self {
        Self { corners: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]] }
    }

    /// Whether an image can be drawn in it: convex, not mirrored and not tiny.
    pub fn is_valid(&self) -> bool {
        let c = &self.corners;
        c.iter().flatten().all(|v| v.is_finite())
            && (0..4).all(|i| {
                let (a, b, d) = (c[i], c[(i + 1) % 4], c[(i + 2) % 4]);
                (b[0] - a[0]) * (d[1] - b[1]) - (b[1] - a[1]) * (d[0] - b[0]) > 64.0
            })
    }

    /// Mean width and height, in camera pixels.
    pub fn size(&self) -> [f64; 2] {
        let c = &self.corners;
        let side = |a: usize, b: usize| (c[b][0] - c[a][0]).hypot(c[b][1] - c[a][1]);
        [(side(0, 1) + side(3, 2)) / 2.0, (side(0, 3) + side(1, 2)) / 2.0]
    }

    /// Place on the photo of a point of the image (0 to 1), in perspective.
    pub fn place(&self, uv: [f64; 2]) -> [f64; 2] {
        self.mapping().apply(uv)
    }

    fn mapping(&self) -> Mapping {
        let [a, b, c, d] = self.corners;
        let sum = [0, 1].map(|k| a[k] - b[k] + c[k] - d[k]);
        let (e, f) = ([b[0] - c[0], b[1] - c[1]], [d[0] - c[0], d[1] - c[1]]);
        let determinant = e[0] * f[1] - e[1] * f[0];
        let (g, h) = if determinant == 0.0 {
            (0.0, 0.0)
        } else {
            ((sum[0] * f[1] - sum[1] * f[0]) / determinant, (e[0] * sum[1] - e[1] * sum[0]) / determinant)
        };
        let row = |k: usize| [b[k] - a[k] + g * b[k], d[k] - a[k] + h * d[k], a[k]];
        Mapping([row(0), row(1), [g, h, 1.0]])
    }
}

/// A projective mapping of the unit square.
#[derive(Clone, Copy)]
struct Mapping([[f64; 3]; 3]);

impl Mapping {
    fn apply(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [u, v, w] = self.0.map(|r| r[0] * x + r[1] * y + r[2]);
        [u / w, v / w]
    }
}

/// The largest frame of proportions `aspect` (width over height), upright on the photo, that the
/// projectors light all over. Small holes of the measurement do not count.
pub fn largest_frame(maps: &[&CameraMap], aspect: f64) -> Option<Frame> {
    const SIDE: usize = 480;
    let first = maps.first()?;
    if !(aspect.is_finite() && aspect > 0.0) {
        return None;
    }
    let step = first.width.max(first.height).div_ceil(SIDE).max(1);
    let inner = [first.width / step, first.height / step];
    let reach = REACH * (inner[0] as f64).hypot(inner[1] as f64) / 2.0;
    // Room around the image for the closing of the holes.
    let pad = reach.ceil() as usize + 2;
    let size = inner.map(|s| s + 2 * pad);
    // One projector at a time: the notch between the edges of two of them is not a hole.
    let mut good = vec![false; size[0] * size[1]];
    for map in maps {
        let measured = |i: usize| {
            let (x, y) = ((i % size[0]).wrapping_sub(pad), (i / size[0]).wrapping_sub(pad));
            x < inner[0] && y < inner[1] && map.get(x * step + step / 2, y * step + step / 2).is_some()
        };
        let near = distances(size, measured);
        let away = distances(size, |i| near[i] > reach);
        // One cell of margin: the measure stops a little before the edge of the light.
        good.iter_mut().zip(away).for_each(|(g, d)| *g |= d > reach + 1.0);
    }

    // Number of bad cells above and before each one.
    let stride = size[0] + 1;
    let mut bad = vec![0u32; stride * (size[1] + 1)];
    for y in 0..size[1] {
        let mut row = 0;
        for x in 0..size[0] {
            row += u32::from(!good[y * size[0] + x]);
            bad[(y + 1) * stride + x + 1] = bad[y * stride + x + 1] + row;
        }
    }
    let good_cells = (0..size[0] * size[1]).filter(|i| good[*i]);
    let (sum, count) = good_cells.fold(([0.0; 2], 0.0), |(s, n), i| ([s[0] + (i % size[0]) as f64, s[1] + (i / size[0]) as f64], n + 1.0));
    if count == 0.0 {
        return None;
    }
    let middle = sum.map(|s| s / count);
    // The place closest to the middle where a frame of this width fits.
    let fit = |width: usize| -> Option<[usize; 2]> {
        let height = ((width as f64 / aspect).round() as usize).max(1);
        if width > size[0] || height > size[1] {
            return None;
        }
        let places = (0..=size[1] - height).flat_map(|y| (0..=size[0] - width).map(move |x| [x, y]));
        let empty = places.filter(|[x, y]| {
            let at = |x: usize, y: usize| bad[y * stride + x];
            at(*x, *y) + at(x + width, y + height) == at(x + width, *y) + at(*x, y + height)
        });
        let away = |p: &[usize; 2]| (p[0] as f64 + width as f64 / 2.0 - middle[0]).hypot(p[1] as f64 + height as f64 / 2.0 - middle[1]);
        empty.min_by(|a, b| away(a).total_cmp(&away(b)))
    };
    let (mut low, mut high) = (0, size[0] + 1);
    while high - low > 1 {
        let width = (low + high) / 2;
        if fit(width).is_some() { low = width } else { high = width }
    }
    if low < 8 {
        return None;
    }
    let at = fit(low)?;
    let scale = step as f64;
    let origin = at.map(|c| (c as f64 - pad as f64) * scale);
    let width = low as f64 * scale;
    Some(Frame::rectangle(origin, [width, width / aspect]))
}

/// Distance from each cell of an image to the nearest one that is `set` (infinite without any).
/// Exact, in two passes (Felzenszwalb and Huttenlocher).
fn distances(size: [usize; 2], set: impl Fn(usize) -> bool) -> Vec<f64> {
    let [w, h] = size;
    let far = ((w + h) * (w + h)) as f64 * 4.0;
    let mut squares: Vec<f64> = (0..w * h).map(|i| if set(i) { 0.0 } else { far }).collect();
    let mut line = Vec::new();
    let (mut hulls, mut bounds) = (Vec::new(), Vec::new());
    let mut pass = |squares: &mut [f64], start: usize, stride: usize, count: usize| {
        line.clear();
        line.extend((0..count).map(|i| squares[start + i * stride]));
        hulls.clear();
        bounds.clear();
        for q in 0..count {
            let meet = |p: usize| ((line[q] + (q * q) as f64) - (line[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            while let (Some(p), Some(from)) = (hulls.last(), bounds.last())
                && meet(*p) <= *from
            {
                hulls.pop();
                bounds.pop();
            }
            bounds.push(hulls.last().map_or(f64::NEG_INFINITY, |p| meet(*p)));
            hulls.push(q);
        }
        let mut k = 0;
        for i in 0..count {
            while k + 1 < hulls.len() && bounds[k + 1] < i as f64 {
                k += 1;
            }
            let p = hulls[k];
            squares[start + i * stride] = (i as f64 - p as f64).powi(2) + line[p];
        }
    };
    for x in 0..w {
        pass(&mut squares, x, w, h);
    }
    for y in 0..h {
        pass(&mut squares, y * w, 1, w);
    }
    squares.iter().map(|s| if *s >= far { f64::INFINITY } else { s.sqrt() }).collect()
}

// ---- the grid --------------------------------------------------------------------------------

/// Control points that follow a measurement.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    /// Points across and down.
    pub side: usize,
    /// Curves instead of straight lines between the points.
    pub smooth: bool,
    /// Row by row, 0 to 1 over the image of the projector.
    pub points: Vec<[f32; 2]>,
}

/// Weights of the control points along an axis at `t` (0 to 1), exactly as `texture.grid_warp`
/// interpolates them.
fn axis_weights(side: usize, smooth: bool, t: f64) -> [(usize, f64); 4] {
    let x = t * (side - 1) as f64;
    let i = (x.floor().max(0.0) as usize).min(side - 2);
    let t = x - i as f64;
    if !smooth {
        return [(i, 1.0 - t), (i + 1, t), (i, 0.0), (i, 0.0)];
    }
    let (t2, t3) = (t * t, t * t * t);
    let w = [0.5 * (2.0 * t2 - t - t3), 0.5 * (2.0 - 5.0 * t2 + 3.0 * t3), 0.5 * (t + 4.0 * t2 - 3.0 * t3), 0.5 * (t3 - t2)];
    let mut result = [(i, w[1]), (i + 1, w[2]), (i, 0.0), (i, 0.0)];
    // Past the border, the spline goes on in a straight line.
    if i > 0 {
        result[2] = (i - 1, w[0]);
    } else {
        result[0].1 += 2.0 * w[0];
        result[1].1 -= w[0];
    }
    if i + 2 < side {
        result[3] = (i + 2, w[3]);
    } else {
        result[1].1 += 2.0 * w[3];
        result[0].1 -= w[3];
    }
    result
}

impl Grid {
    /// Place in the projector (0 to 1) of a point of its part of the image (0 to 1).
    pub fn at(&self, uv: [f64; 2]) -> [f64; 2] {
        let [across, down] = uv.map(|t| axis_weights(self.side, self.smooth, t));
        let mut p = [0.0; 2];
        for (j, b) in down {
            for (i, a) in across {
                let point = self.points[j * self.side + i];
                p = [0, 1].map(|k| p[k] + a * b * f64::from(point[k]));
            }
        }
        p
    }

    /// Whether the image is folded over itself somewhere in the projector.
    fn is_folded(&self) -> bool {
        let n = (self.side - 1) * 4;
        let at: Vec<[f64; 2]> = (0..(n + 1) * (n + 1)).map(|i| self.at([(i % (n + 1)) as f64 / n as f64, (i / (n + 1)) as f64 / n as f64])).collect();
        let (mut front, mut back) = (false, false);
        for j in 0..n {
            for i in 0..n {
                let k = j * (n + 1) + i;
                let (o, a, b) = (at[k], at[k + 1], at[k + n + 1]);
                if [o, a, b].iter().any(|p| p.iter().all(|c| (0.0..=1.0).contains(c))) {
                    let turn = (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
                    front |= turn > 0.0;
                    back |= turn <= 0.0;
                }
            }
        }
        front && back
    }

    /// Least squares over the samples, with a slight preference for an even grid: it decides where
    /// nothing was measured.
    fn fit(samples: &[Sample], side: usize, smooth: bool, stiffness: f64) -> Option<Self> {
        let count = side * side;
        let mut matrix = vec![0.0f64; count * count];
        let mut sides = vec![[0.0f64; 2]; count];
        for sample in samples {
            let [across, down] = sample.uv.map(|t| axis_weights(side, smooth, t));
            let mut row = [(0usize, 0.0f64); 16];
            for (n, value) in row.iter_mut().enumerate() {
                let ((i, a), (j, b)) = (across[n % 4], down[n / 4]);
                *value = (j * side + i, a * b);
            }
            for (i, a) in row.iter().filter(|r| r.1 != 0.0) {
                sides[*i] = [0, 1].map(|k| sides[*i][k] + a * sample.place[k]);
                row.iter().for_each(|(j, b)| matrix[i * count + j] += a * b);
            }
        }
        let weight = stiffness * samples.len() as f64 / count as f64;
        let mut bend = |points: [(usize, f64); 4]| {
            for (i, a) in points {
                for (j, b) in points {
                    matrix[i * count + j] += weight * a * b;
                }
            }
        };
        for j in 0..side {
            for i in 0..side {
                let at = j * side + i;
                if i + 2 < side {
                    bend([(at, 1.0), (at + 1, -2.0), (at + 2, 1.0), (at, 0.0)]);
                }
                if j + 2 < side {
                    bend([(at, 1.0), (at + side, -2.0), (at + 2 * side, 1.0), (at, 0.0)]);
                }
                if i + 1 < side && j + 1 < side {
                    bend([(at, 1.0), (at + 1, -1.0), (at + side, -1.0), (at + side + 1, 1.0)]);
                }
            }
        }
        let points = solve(&mut matrix, sides)?;
        let points = points.into_iter().map(|p| p.map(|c| c.clamp(POINT_RANGE[0], POINT_RANGE[1]) as f32)).collect();
        Some(Self { side, smooth, points })
    }
}

/// Solves a symmetric positive system for two right hand sides (Cholesky). `None` if the samples
/// leave it undecided.
fn solve(matrix: &mut [f64], mut sides: Vec<[f64; 2]>) -> Option<Vec<[f64; 2]>> {
    let n = sides.len();
    for i in 0..n {
        for j in 0..=i {
            let (before, row) = matrix.split_at(i * n);
            let known: f64 = if i == j {
                row[..j].iter().map(|v| v * v).sum()
            } else {
                row[..j].iter().zip(&before[j * n..j * n + j]).map(|(a, b)| a * b).sum()
            };
            let rest = matrix[i * n + j] - known;
            if i == j {
                if !(rest.is_finite() && rest > 1e-12) {
                    return None;
                }
                matrix[i * n + i] = rest.sqrt();
            } else {
                matrix[i * n + j] = rest / matrix[j * n + j];
            }
        }
    }
    for i in 0..n {
        for k in 0..2 {
            let known: f64 = (0..i).map(|j| matrix[i * n + j] * sides[j][k]).sum();
            sides[i][k] = (sides[i][k] - known) / matrix[i * n + i];
        }
    }
    for i in (0..n).rev() {
        for k in 0..2 {
            let known: f64 = (i + 1..n).map(|j| matrix[j * n + i] * sides[j][k]).sum();
            sides[i][k] = (sides[i][k] - known) / matrix[i * n + i];
        }
    }
    Some(sides)
}

/// A point of the image and its measured place in the projector (both 0 to 1).
#[derive(Clone, Copy)]
struct Sample {
    uv: [f64; 2],
    place: [f64; 2],
}

// ---- the plan --------------------------------------------------------------------------------

/// Why no result can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No projector, or too many.
    Count,
    /// The photos do not have the same size: they were not made together.
    OtherCamera,
    InvalidFrame,
    /// This projector (from 0) lights almost nothing of the frame.
    NotInFrame(usize),
    /// The measurement of this projector contradicts itself in the frame.
    Folded(usize),
}

/// What lights a point of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// Out of reach of every projector.
    Dark,
    /// Likely in reach of a projector, but too far from what was measured: left black.
    Unknown,
    One,
    /// Shared by several projectors.
    Shared,
}

/// Distance between the image and the measured places, in projector pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitError {
    pub mean: f64,
    /// 95 % of the points are under it.
    pub most: f64,
}

/// A gray image, one byte per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub levels: Vec<u8>,
}

/// What a projector must show.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Size of its image.
    pub projector: [u32; 2],
    /// Fraction of the image removed from each side: left, right, top, bottom.
    pub crop: [f32; 4],
    pub grid: Grid,
    pub error: FitError,
    /// Encoded weights over the cropped image. `None`: all of it at full light.
    pub mask: Option<Mask>,
}

impl Part {
    /// Place in the projector (0 to 1) of a point of the whole image.
    pub fn at(&self, uv: [f64; 2]) -> [f64; 2] {
        let c = self.crop.map(f64::from);
        self.grid.at([(uv[0] - c[0]) / (1.0 - c[0] - c[1]), (uv[1] - c[2]) / (1.0 - c[2] - c[3])])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub parts: Vec<Part>,
    /// Size of the image of the weights, over the frame.
    pub size: [usize; 2],
    pub lights: Vec<Light>,
    /// Share of the light given by each projector, row by row over the frame.
    pub weights: Vec<Vec<f32>>,
}

impl Plan {
    /// Part of the frame in this light.
    pub fn part(&self, light: Light) -> f64 {
        self.lights.iter().filter(|l| **l == light).count() as f64 / self.lights.len().max(1) as f64
    }
}

/// Computes what each projector must show for the image to fill `frame`. The maps come from the
/// same place of the camera. Takes a moment: to be called from a thread.
pub fn plan(maps: &[&CameraMap], frame: &Frame, gamma: f32) -> Result<Plan, Problem> {
    if maps.is_empty() || maps.len() > MAX_PROJECTORS {
        return Err(Problem::Count);
    }
    if maps.iter().any(|m| (m.width, m.height) != (maps[0].width, maps[0].height)) {
        return Err(Problem::OtherCamera);
    }
    if !frame.is_valid() {
        return Err(Problem::InvalidFrame);
    }
    let mapping = frame.mapping();
    let extent = frame.size();
    let size = extent.map(|s| ((s / extent[0].max(extent[1]) * RASTER as f64).round() as usize).max(16));
    let cells = size[0] * size[1];
    let center = |i: usize| [((i % size[0]) as f64 + 0.5) / size[0] as f64, ((i / size[0]) as f64 + 0.5) / size[1] as f64];
    let reach = REACH * (size[0] as f64).hypot(size[1] as f64);

    let mut fitted = Vec::new();
    // For each projector: where its image is kept, and where it could be.
    let mut covers: Vec<Vec<bool>> = Vec::new();
    let mut possible = vec![false; cells];
    for (n, map) in maps.iter().enumerate() {
        let measured: Vec<bool> = (0..cells)
            .map(|i| {
                let [x, y] = mapping.apply(center(i));
                x >= 0.0 && y >= 0.0 && map.get(x as usize, y as usize).is_some()
            })
            .collect();
        if measured.iter().filter(|m| **m).count() < (MIN_PART * cells as f64) as usize {
            return Err(Problem::NotInFrame(n));
        }
        let crop = crop_around(size, &measured);
        let (grid, error) = follow(map, &mapping, crop, n)?;
        let mut part = Part { projector: map.projector, crop, grid, error, mask: None };
        let far = distances(size, |i| measured[i]);
        let mut cover = vec![false; cells];
        for i in 0..cells {
            let uv = center(i);
            let kept = [crop[0], crop[2]].iter().zip(uv).all(|(c, t)| t >= f64::from(*c))
                && [crop[1], crop[3]].iter().zip(uv).all(|(c, t)| 1.0 - t >= f64::from(*c));
            if kept && part.at(uv).iter().all(|c| (0.0..=1.0).contains(c)) {
                possible[i] = true;
                cover[i] = far[i] <= reach;
            }
        }
        part.projector = part.projector.map(|s| s.min(SIDE_MAX));
        fitted.push(part);
        covers.push(cover);
    }

    let weights = share(size, &covers);
    let lights: Vec<Light> = (0..cells)
        .map(|i| match covers.iter().filter(|c| c[i]).count() {
            0 if possible[i] => Light::Unknown,
            0 => Light::Dark,
            1 => Light::One,
            _ => Light::Shared,
        })
        .collect();
    let mut plan = Plan { parts: fitted, size, lights, weights };
    if maps.len() > 1 || plan.part(Light::Unknown) > MIN_UNKNOWN {
        for (part, weights) in plan.parts.iter_mut().zip(&plan.weights) {
            part.mask = Some(encode(size, weights, part.crop, gamma));
        }
    }
    Ok(plan)
}

/// Part of the image a projector is concerned by, with a margin.
fn crop_around(size: [usize; 2], measured: &[bool]) -> [f32; 4] {
    const MARGIN: f64 = 0.02;
    let mut counts = [vec![0usize; size[0]], vec![0usize; size[1]]];
    for i in (0..measured.len()).filter(|i| measured[*i]) {
        counts[0][i % size[0]] += 1;
        counts[1][i / size[0]] += 1;
    }
    let ends = |k: usize| {
        let mut used = (0..size[k]).filter(|i| counts[k][*i] >= 3);
        let first = used.next().unwrap_or(0);
        let last = used.next_back().unwrap_or(size[k] - 1);
        let (before, after) = (first as f64 / size[k] as f64, 1.0 - (last + 1) as f64 / size[k] as f64);
        [before, after].map(|c| if c <= 2.0 * MARGIN { 0.0 } else { (c - MARGIN) as f32 })
    };
    let ([left, right], [top, bottom]) = (ends(0), ends(1));
    [left, right, top, bottom]
}

/// The grid that follows a map best, with as few points as it takes.
fn follow(map: &CameraMap, mapping: &Mapping, crop: [f32; 4], n: usize) -> Result<(Grid, FitError), Problem> {
    /// A larger grid must bring at least this much, in projector pixels.
    const WORTH: f64 = 0.1;
    let c = crop.map(f64::from);
    let pixels = map.projector.map(f64::from);
    let mut samples = Vec::with_capacity(SAMPLES * SAMPLES);
    for i in 0..SAMPLES * SAMPLES {
        let uv = [i % SAMPLES, i / SAMPLES].map(|k| (k as f64 + 0.5) / SAMPLES as f64);
        let whole = [c[0] + uv[0] * (1.0 - c[0] - c[1]), c[2] + uv[1] * (1.0 - c[2] - c[3])];
        if let Ok(p) = map.locate(mapping.apply(whole)) {
            samples.push(Sample { uv, place: [p[0] / pixels[0], p[1] / pixels[1]] });
        }
    }
    if samples.len() < 40 {
        return Err(Problem::NotInFrame(n));
    }
    let distance = |grid: &Grid, s: &Sample| {
        let p = grid.at(s.uv);
        ((p[0] - s.place[0]) * pixels[0]).hypot((p[1] - s.place[1]) * pixels[1])
    };
    let errors = |grid: &Grid, samples: &[Sample]| {
        let mut all: Vec<f64> = samples.iter().map(|s| distance(grid, s)).collect();
        all.sort_unstable_by(f64::total_cmp);
        let most = all[(all.len() * 95 / 100).min(all.len() - 1)];
        FitError { mean: all.iter().sum::<f64>() / all.len() as f64, most }
    };
    let mut best: Option<(Grid, FitError)> = None;
    for side in GRIDS {
        for smooth in [false, true] {
            for stiffness in [1e-3, 1e-2, 1e-1, 1.0] {
                let Some(rough) = Grid::fit(&samples, side, smooth, stiffness) else { continue };
                // Once more without the readings that are clearly wrong.
                let limit = (8.0 * errors(&rough, &samples).most).max(2.0 * f64::from(map.cell));
                let kept: Vec<Sample> = samples.iter().filter(|s| distance(&rough, s) <= limit).copied().collect();
                let grid = if kept.len() == samples.len() { rough } else { Grid::fit(&kept, side, smooth, stiffness).unwrap_or(rough) };
                if grid.is_folded() {
                    continue;
                }
                let error = errors(&grid, &samples);
                if best.as_ref().is_none_or(|(b, e)| error.most + if side > b.side { WORTH } else { 0.0 } < e.most) {
                    best = Some((grid, error));
                }
                break;
            }
        }
    }
    best.ok_or(Problem::Folded(n))
}

/// Shares the light: each projector fades towards the edge of its own area, wherever it is.
fn share(size: [usize; 2], covers: &[Vec<bool>]) -> Vec<Vec<f32>> {
    let far = (size[0] as f64).hypot(size[1] as f64);
    let ramps: Vec<Vec<f64>> = covers.iter().map(|c| distances(size, |i| !c[i]).iter().map(|d| (d - 0.5).clamp(0.0, far)).collect()).collect();
    let mut weights = vec![vec![0.0f32; size[0] * size[1]]; covers.len()];
    for i in 0..size[0] * size[1] {
        let sum: f64 = ramps.iter().map(|r| r[i]).sum();
        if sum <= 0.0 {
            continue;
        }
        // Without a break of slope at either end of the overlap: the eye sees those.
        let eased = |r: &Vec<f64>| {
            let t = r[i] / sum;
            t * t * (3.0 - 2.0 * t)
        };
        let total: f64 = ramps.iter().map(eased).sum();
        for (w, r) in weights.iter_mut().zip(&ramps) {
            w[i] = (eased(r) / total) as f32;
        }
    }
    weights
}

/// Weights over the cropped image, as the level that gives this part of the light.
fn encode(size: [usize; 2], weights: &[f32], crop: [f32; 4], gamma: f32) -> Mask {
    let c = crop.map(f64::from);
    let kept = [1.0 - c[0] - c[1], 1.0 - c[2] - c[3]];
    let [w, h] = [0, 1].map(|k| ((kept[k] * size[k] as f64).round() as usize).max(1));
    let at = |x: f64, y: f64| {
        let from = [x * size[0] as f64 - 0.5, y * size[1] as f64 - 0.5];
        let low = from.map(|v| v.floor());
        let mut sum = 0.0;
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let cell = [low[0] + dx, low[1] + dy];
            let part = (1.0 - (from[0] - cell[0]).abs()) * (1.0 - (from[1] - cell[1]).abs());
            let i = [0, 1].map(|k| cell[k].clamp(0.0, size[k] as f64 - 1.0) as usize);
            sum += part * f64::from(weights[i[1] * size[0] + i[0]]);
        }
        sum
    };
    let gamma = f64::from(gamma.clamp(1.0, 3.0));
    let levels = (0..w * h)
        .map(|i| {
            let weight = at(c[0] + ((i % w) as f64 + 0.5) / w as f64 * kept[0], c[2] + ((i / w) as f64 + 0.5) / h as f64 * kept[1]);
            (weight.clamp(0.0, 1.0).powf(1.0 / gamma) * 255.0).round() as u8
        })
        .collect();
    Mask { width: w as u32, height: h as u32, levels }
}

// ---- the camera ------------------------------------------------------------------------------

/// How far the camera moved between two measurements of the same projector, in camera pixels.
/// `None` if they have too little in common.
pub fn camera_motion(first: &CameraMap, last: &CameraMap) -> Option<f64> {
    /// Pixels on each side to know which way the positions grow.
    const STEP: usize = 4;
    if (first.width, first.height, first.projector) != (last.width, last.height, last.projector) {
        return None;
    }
    let stride = ((first.width * first.height / 20_000) as f64).sqrt().ceil().max(1.0) as usize;
    let mut moves = Vec::new();
    for y in (STEP..first.height.saturating_sub(STEP)).step_by(stride) {
        for x in (STEP..first.width.saturating_sub(STEP)).step_by(stride) {
            let at = |x: usize, y: usize| first.get(x, y).map(|p| p.map(f64::from));
            let (Some(a), Some(b)) = (at(x, y), last.get(x, y)) else { continue };
            let sides = (at(x - STEP, y), at(x + STEP, y), at(x, y - STEP), at(x, y + STEP));
            let (Some(left), Some(right), Some(up), Some(down)) = sides else { continue };
            let slope = |a: [f64; 2], b: [f64; 2]| [0, 1].map(|k| (b[k] - a[k]) / (2 * STEP) as f64);
            let (across, below) = (slope(left, right), slope(up, down));
            let determinant = across[0] * below[1] - across[1] * below[0];
            if determinant.abs() < 1e-3 {
                continue;
            }
            let gap = [0, 1].map(|k| f64::from(b[k]) - a[k]);
            let dx = (gap[0] * below[1] - gap[1] * below[0]) / determinant;
            let dy = (across[0] * gap[1] - across[1] * gap[0]) / determinant;
            moves.push(dx.hypot(dy));
        }
    }
    if moves.len() < 50 {
        return None;
    }
    let middle = moves.len() / 2;
    Some(*moves.select_nth_unstable_by(middle, f64::total_cmp).1)
}

// ---- the nodes -------------------------------------------------------------------------------

/// A projector to add to the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub part: Part,
    /// File of its mask, as the node reads it.
    pub mask: Option<String>,
    /// Value of the `screen` parameter of `output.screen` (0: none).
    pub screen: i32,
}

/// Batch that adds, from the texture node `source`, a chain `crop -> mask -> grid warp -> screen`
/// for each projector, grouped into one component (the `created` node of the applied batch). The
/// nodes that exist are not touched.
pub fn build(graph: &Graph, source: NodeId, outputs: &[Output]) -> Result<Command, String> {
    let node = graph.node(source).ok_or_else(|| format!("unknown node {}", source.0))?;
    let out = graph
        .outputs_of(source)
        .into_iter()
        .find(|p| p.type_ == PortType::Texture)
        .ok_or_else(|| format!("node {} has no texture output", source.0))?;
    let (origin, parent) = (node.position, node.parent);
    let mut cmds = Vec::new();
    let mut links = Vec::new();
    let mut ids = Vec::new();
    let first = graph.next_node_id().0;
    let mut add = |cmds: &mut Vec<Command>, kind: &str, position: [f32; 2], name: String, params: Vec<(&str, ParamValue)>| {
        let id = NodeId(first + ids.len() as u64);
        cmds.push(Command::AddNode { kind: kind.into(), position, name: Some(name) });
        cmds.extend(params.into_iter().map(|(param, value)| Command::SetParam { node: id, param: param.into(), value }));
        ids.push(id);
        id
    };
    let fixed = |[w, h]: [u32; 2]| {
        vec![("tex_resolution", ParamValue::Int(2)), ("tex_width", ParamValue::Int(w as i32)), ("tex_height", ParamValue::Int(h as i32))]
    };
    for (i, Output { part, mask, screen }) in outputs.iter().enumerate() {
        let n = i + 1;
        let at = |column: f32, row: f32| [origin[0] + 320.0 + 280.0 * column, origin[1] + 440.0 * i as f32 + 220.0 * row];
        let mut last = (source, out.name.clone());
        let mut then = |links: &mut Vec<Command>, node: NodeId| {
            let from = std::mem::replace(&mut last, (node, "output".into()));
            links.push(Command::Connect { from, to: (node, "input".into()) });
        };
        if part.crop.iter().any(|c| *c > 0.0) {
            let sides = ["left", "right", "top", "bottom"].into_iter().zip(part.crop.map(ParamValue::Float)).collect();
            let crop = add(&mut cmds, "texture.crop", at(0.0, 0.0), t!("calibration_warp.node.crop", n = n), sides);
            then(&mut links, crop);
        }
        if let (Some(file), Some(image)) = (mask, &part.mask) {
            // Stretched over the image, and no larger than its file.
            let mut params = fixed([image.width, image.height]);
            params.extend([("file", ParamValue::Text(file.clone())), ("fit", ParamValue::Int(2)), ("tex_format", ParamValue::Int(1))]);
            let picture = add(&mut cmds, "texture.image", at(0.0, 1.0), t!("calibration_warp.node.fade_image", n = n), params);
            let fade = add(&mut cmds, "texture.mask", at(1.0, 0.0), t!("calibration_warp.node.fade", n = n), vec![("mode", ParamValue::Int(1))]);
            then(&mut links, fade);
            links.push(Command::Connect { from: (picture, "output".into()), to: (fade, "mask".into()) });
        }
        // The image must have the pixels of the projector, not those of the cropped image.
        let mut params = fixed(part.projector);
        let side = ParamValue::Int(part.grid.side as i32);
        params.extend([
            ("cols", side.clone()),
            ("rows", side),
            ("points", ParamValue::Points(part.grid.points.clone())),
            ("interpolation", ParamValue::Int(i32::from(part.grid.smooth))),
        ]);
        let warp = add(&mut cmds, "texture.grid_warp", at(2.0, 0.0), t!("calibration_warp.node.warp", n = n), params);
        then(&mut links, warp);
        let output = add(&mut cmds, "output.screen", at(3.0, 0.0), t!("calibration_warp.node.screen", n = n), vec![("screen", ParamValue::Int(*screen))]);
        then(&mut links, output);
    }
    if parent.is_some() {
        cmds.push(Command::Reparent { nodes: ids.clone(), parent });
    }
    cmds.extend(links);
    cmds.push(Command::Group { nodes: ids, name: Some(t!("calibration_warp.node.component")) });
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::History;
    use crate::structured_light::{MapStats, PixelState};

    type Shape = fn(f64) -> f64;
    /// Depth of the wall, in metres: flat and seen at an angle, corner of two walls, curved.
    const WALL: Shape = |x| 3.0 + 0.35 * x;
    const CORNER: Shape = |x| 2.8 + 0.6 * x.abs();
    const CURVE: Shape = |x| 3.2 - 0.3 * x * x;
    const CAMERA: [usize; 2] = [960, 720];
    const PROJECTOR: [u32; 2] = [1920, 1080];

    /// A camera or a projector.
    #[derive(Clone, Copy)]
    struct Lens {
        eye: [f64; 3],
        /// Turned to the side, then around its axis, in degrees.
        yaw: f64,
        roll: f64,
        /// Over the width of the image.
        focal: f64,
        size: [f64; 2],
    }

    impl Lens {
        fn ray(&self, [x, y]: [f64; 2]) -> [f64; 3] {
            let focal = self.focal * self.size[0];
            let (a, b) = ((x - self.size[0] / 2.0) / focal, (y - self.size[1] / 2.0) / focal);
            let (sin, cos) = self.roll.to_radians().sin_cos();
            let (a, b) = (a * cos - b * sin, a * sin + b * cos);
            let (sin, cos) = self.yaw.to_radians().sin_cos();
            [a * cos + sin, b, cos - a * sin]
        }

        fn sees(&self, point: [f64; 3]) -> [f64; 2] {
            let d = [0, 1, 2].map(|k| point[k] - self.eye[k]);
            let (sin, cos) = self.yaw.to_radians().sin_cos();
            let (a, z) = (d[0] * cos - d[2] * sin, d[0] * sin + d[2] * cos);
            let (a, b) = (a / z, d[1] / z);
            let (sin, cos) = self.roll.to_radians().sin_cos();
            let focal = self.focal * self.size[0];
            [self.size[0] / 2.0 + focal * (a * cos + b * sin), self.size[1] / 2.0 + focal * (b * cos - a * sin)]
        }
    }

    fn projector(x: f64, yaw: f64, roll: f64) -> Lens {
        Lens { eye: [x, 0.0, 0.0], yaw, roll, focal: 1.5, size: PROJECTOR.map(f64::from) }
    }

    struct Studio {
        shape: Shape,
        camera: Lens,
        projectors: Vec<Lens>,
    }

    impl Studio {
        fn new(shape: Shape, projectors: Vec<Lens>) -> Self {
            let camera = Lens { eye: [0.5, 0.12, -0.6], yaw: -8.0, roll: 1.5, focal: 0.95, size: CAMERA.map(|s| s as f64) };
            Self { shape, camera, projectors }
        }

        /// Projector pixel that lights a point of the photo.
        fn truth(&self, n: usize, at: [f64; 2]) -> [f64; 2] {
            let (eye, ray) = (self.camera.eye, self.camera.ray(at));
            let gap = |t: f64| eye[2] + t * ray[2] - (self.shape)(eye[0] + t * ray[0]);
            let mut near = 0.0;
            while gap(near + 0.05) < 0.0 && near < 20.0 {
                near += 0.05;
            }
            let mut far = near + 0.05;
            for _ in 0..40 {
                let middle = (near + far) / 2.0;
                if gap(middle) < 0.0 { near = middle } else { far = middle }
            }
            self.projectors[n].sees([0, 1, 2].map(|k| eye[k] + near * ray[k]))
        }

        fn lights(&self, n: usize, at: [f64; 2]) -> bool {
            let p = self.truth(n, at);
            (0..2).all(|k| (0.0..f64::from(PROJECTOR[k])).contains(&p[k]))
        }

        /// A measurement with its usual errors: noise, and one pixel in fifty missing.
        fn map(&self, n: usize, hidden: impl Fn(f64, f64) -> bool) -> CameraMap {
            let mut random = 77 + n as u64;
            let mut next = || {
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (random >> 40) as f64 / (1u64 << 24) as f64
            };
            let (mut states, mut positions) = (Vec::new(), Vec::new());
            for i in 0..CAMERA[0] * CAMERA[1] {
                let at = [(i % CAMERA[0]) as f64 + 0.5, (i / CAMERA[0]) as f64 + 0.5];
                let p = self.truth(n, at);
                let lit = (0..2).all(|k| (0.0..f64::from(PROJECTOR[k])).contains(&p[k])) && !hidden(at[0], at[1]);
                states.push(if lit && next() > 0.02 { PixelState::Interpolated } else { PixelState::Unlit });
                positions.push(p.map(|c| (c + (next() + next() + next() - 1.5) * 0.4) as f32));
            }
            let stats = MapStats { reliable: 0, interpolated: 0, image_coverage: 0.5, lit_coverage: 1.0, projector_coverage: 1.0, estimated_error: 0.4, motion: 0.0 };
            CameraMap::from_parts(CAMERA, PROJECTOR, 4, stats, states, positions).unwrap()
        }

        fn maps(&self) -> Vec<CameraMap> {
            (0..self.projectors.len()).map(|n| self.map(n, |_, _| false)).collect()
        }
    }

    /// Point of the image that a projector shows at one of its pixels, found from `near`.
    fn shown(part: &Part, pixel: [f64; 2], near: [f64; 2]) -> [f64; 2] {
        let wanted = [0, 1].map(|k| pixel[k] / f64::from(part.projector[k]));
        let mut uv = near;
        for _ in 0..12 {
            const E: f64 = 1e-4;
            let (p, a, b) = (part.at(uv), part.at([uv[0] + E, uv[1]]), part.at([uv[0], uv[1] + E]));
            let (a, b) = ([(a[0] - p[0]) / E, (a[1] - p[1]) / E], [(b[0] - p[0]) / E, (b[1] - p[1]) / E]);
            let gap = [wanted[0] - p[0], wanted[1] - p[1]];
            let determinant = a[0] * b[1] - a[1] * b[0];
            uv = [uv[0] + (gap[0] * b[1] - gap[1] * b[0]) / determinant, uv[1] + (a[0] * gap[1] - a[1] * gap[0]) / determinant];
        }
        uv
    }

    /// Light a projector gives to a white image at a point of it, read in its mask as the graphics
    /// card does.
    fn light(part: &Part, uv: [f64; 2], gamma: f64) -> f64 {
        let Some(mask) = &part.mask else { return 1.0 };
        let c = part.crop.map(f64::from);
        let size = [mask.width as usize, mask.height as usize];
        let t = [(uv[0] - c[0]) / (1.0 - c[0] - c[1]), (uv[1] - c[2]) / (1.0 - c[2] - c[3])];
        let from = [0, 1].map(|k| t[k] * size[k] as f64 - 0.5);
        let mut level = 0.0;
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let cell = [from[0].floor() + dx, from[1].floor() + dy];
            let i = [0, 1].map(|k| cell[k].clamp(0.0, size[k] as f64 - 1.0) as usize);
            level += (1.0 - (from[0] - cell[0]).abs()) * (1.0 - (from[1] - cell[1]).abs()) * f64::from(mask.levels[i[1] * size[0] + i[0]]) / 255.0;
        }
        level.powf(gamma)
    }

    /// What the camera sees of the result, in its own pixels.
    #[derive(Debug, Default)]
    struct Seen {
        /// Distance of the points of the image to their straight place: mean, 95 %, largest.
        straight: [f64; 3],
        /// Distance between the images of two projectors at the same place.
        apart: [f64; 3],
        /// Lowest and highest sum of the lights, and its standard deviation.
        light: [f64; 3],
        shared: f64,
    }

    fn summary(mut values: Vec<f64>) -> [f64; 3] {
        if values.is_empty() {
            return [0.0; 3];
        }
        values.sort_by(f64::total_cmp);
        [values.iter().sum::<f64>() / values.len() as f64, values[values.len() * 95 / 100], *values.last().unwrap()]
    }

    fn look(studio: &Studio, frame: &Frame, plan: &Plan, gamma: f64) -> Seen {
        let (mut straight, mut apart, mut lights) = (Vec::new(), Vec::new(), Vec::new());
        let mut shared = 0;
        let size = frame.size();
        const N: usize = 60;
        for i in 0..N * N {
            let uv = [(i % N) as f64 + 0.5, (i / N) as f64 + 0.5].map(|c| c / N as f64);
            let at = frame.place(uv);
            let mut images: Vec<[f64; 2]> = Vec::new();
            let mut sum = 0.0;
            for (n, part) in plan.parts.iter().enumerate() {
                if !studio.lights(n, at) {
                    continue;
                }
                let seen = shown(part, studio.truth(n, at), uv);
                let given = light(part, seen, gamma);
                sum += given;
                if given > 0.02 {
                    let pixels = [(seen[0] - uv[0]) * size[0], (seen[1] - uv[1]) * size[1]];
                    straight.push(pixels[0].hypot(pixels[1]));
                    apart.extend(images.iter().map(|o| (o[0] - pixels[0]).hypot(o[1] - pixels[1])));
                    images.push(pixels);
                }
            }
            shared += usize::from(images.len() > 1);
            lights.push(sum);
        }
        let mean = lights.iter().sum::<f64>() / lights.len() as f64;
        let deviation = (lights.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / lights.len() as f64).sqrt();
        let (low, high) = lights.iter().fold((f64::INFINITY, 0.0f64), |(a, b), l| (a.min(*l), b.max(*l)));
        Seen { straight: summary(straight), apart: summary(apart), light: [low, high, deviation], shared: shared as f64 / (N * N) as f64 }
    }

    /// Two then three projectors side by side, rolled so that no overlap follows their edges.
    fn two() -> Vec<Lens> {
        vec![projector(-0.55, 3.0, 6.0), projector(0.55, -3.0, -5.0)]
    }

    fn three() -> Vec<Lens> {
        vec![projector(-1.0, 3.0, 6.0), projector(0.0, 0.0, -7.0), projector(1.0, -3.0, 5.0)]
    }

    #[test]
    fn the_image_looks_straight_from_the_camera_on_any_wall() {
        for (name, shape, limit) in [("flat", WALL, 0.3), ("corner", CORNER, 0.8), ("curve", CURVE, 0.3)] {
            let studio = Studio::new(shape, vec![projector(0.0, 4.0, 3.0)]);
            let maps = studio.maps();
            let frame = largest_frame(&[&maps[0]], 16.0 / 9.0).unwrap();
            let plan = plan(&[&maps[0]], &frame, DEFAULT_GAMMA).unwrap();
            let seen = look(&studio, &frame, &plan, 2.2);
            let part = &plan.parts[0];
            println!("{name}: {seen:?}, grid {} smooth {} fit {:?}", part.grid.side, part.grid.smooth, part.error);
            assert!(part.mask.is_none() && part.crop == [0.0; 4]);
            assert!(seen.straight[1] < limit && seen.straight[2] < 3.0, "{name}: {seen:?}");
            assert_eq!(plan.part(Light::One), 1.0);
        }
    }

    #[test]
    fn projectors_are_aligned_and_share_an_even_light() {
        let check = |name: &str, shape: Shape, lenses: Vec<Lens>, gamma: f64| {
            let count = lenses.len();
            let studio = Studio::new(shape, lenses);
            let maps = studio.maps();
            let maps: Vec<&CameraMap> = maps.iter().collect();
            let frame = largest_frame(&maps, 16.0 / 9.0).unwrap();
            let plan = plan(&maps, &frame, gamma as f32).unwrap();
            let seen = look(&studio, &frame, &plan, gamma);
            println!("{name}, {count} projectors, gamma {gamma}: {seen:?}");
            assert!(seen.shared > 0.1, "{seen:?}");
            assert!(seen.straight[1] < 0.6 && seen.apart[1] < 0.8, "{name} {count}: {seen:?}");
            assert!(seen.light[0] > 0.97 && seen.light[1] < 1.03 && seen.light[2] < 0.005, "{name} {count}: {seen:?}");
            // No jump from one point to the next.
            for weights in &plan.weights {
                let rows = weights.chunks(plan.size[0]).flat_map(|r| r.windows(2));
                let jump = rows.map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                assert!(jump < 0.2, "{name} {count}: {jump}");
            }
        };
        std::thread::scope(|threads| {
            for (name, shape, gamma) in [("flat", WALL, 1.8), ("corner", CORNER, 2.2), ("curve", CURVE, 2.4)] {
                for lenses in [two(), three()] {
                    threads.spawn(move || check(name, shape, lenses, gamma));
                }
            }
        });
    }

    #[test]
    fn the_proposed_frame_is_lit_all_over_and_cannot_grow() {
        let studio = Studio::new(CORNER, two());
        let maps = studio.maps();
        let lit = |frame: &Frame| {
            let points = (0..400).map(|i| [(i % 20) as f64 / 19.0, (i / 20) as f64 / 19.0]);
            points.filter(|uv| (0..2).any(|n| studio.lights(n, frame.place(*uv)))).count()
        };
        let frame = largest_frame(&[&maps[0], &maps[1]], 16.0 / 9.0).unwrap();
        assert_eq!(lit(&frame), 400);
        let [w, h] = frame.size();
        assert!((w / h - 16.0 / 9.0).abs() < 1e-6);
        let [x, y] = frame.corners[0];
        for (dx, dy) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0), (0.5, 0.5)] {
            let grown = Frame::rectangle([x - 0.08 * w * dx, y - 0.08 * h * dy], [1.08 * w, 1.08 * h]);
            assert!(lit(&grown) < 400, "{dx} {dy}");
        }
        // One projector alone covers less.
        assert!(largest_frame(&[&maps[0]], 16.0 / 9.0).unwrap().size()[0] < w);
        assert_eq!(largest_frame(&[], 1.0), None);
    }

    #[test]
    fn a_small_hole_is_bridged_and_a_large_one_is_told_and_left_black() {
        let studio = Studio::new(WALL, vec![projector(0.0, 4.0, 3.0)]);
        let full = studio.map(0, |_, _| false);
        let frame = largest_frame(&[&full], 16.0 / 9.0).unwrap();
        let [cx, cy] = frame.place([0.5, 0.5]);
        let hole = |radius: f64| studio.map(0, move |x, y| (x - cx).hypot(y - cy) < radius);
        let small = plan(&[&hole(10.0)], &frame, 2.2).unwrap();
        assert!(small.part(Light::Unknown) == 0.0 && small.parts[0].mask.is_none());
        let seen = look(&studio, &frame, &small, 2.2);
        assert!(seen.straight[2] < 1.0, "{seen:?}");
        let large = plan(&[&hole(90.0)], &frame, 2.2).unwrap();
        assert!(large.part(Light::Unknown) > 0.02);
        assert_eq!(light(&large.parts[0], [0.5, 0.5], 2.2), 0.0);
        assert_eq!(light(&large.parts[0], [0.05, 0.05], 2.2), 1.0);
        // The rest stays as good.
        assert!(look(&studio, &frame, &large, 2.2).straight[1] < 0.4);
        // The proposed frame goes around it.
        assert!(largest_frame(&[&hole(90.0)], 16.0 / 9.0).unwrap().size()[0] < 0.7 * frame.size()[0]);
    }

    #[test]
    fn a_frame_past_the_light_is_dark_there() {
        let studio = Studio::new(WALL, vec![projector(0.0, 4.0, 3.0)]);
        let map = studio.map(0, |_, _| false);
        let Frame { corners: [[x, y], ..] } = largest_frame(&[&map], 16.0 / 9.0).unwrap();
        let wide = Frame::rectangle([x - 150.0, y], [600.0, 300.0]);
        let plan = plan(&[&map], &wide, 2.2).unwrap();
        assert!(plan.part(Light::Dark) > 0.05 && plan.part(Light::Unknown) < 0.02, "{} {}", plan.part(Light::Dark), plan.part(Light::Unknown));
    }

    #[test]
    fn what_cannot_be_done_is_refused() {
        let studio = Studio::new(WALL, two());
        let maps = studio.maps();
        let frame = largest_frame(&[&maps[0]], 1.0).unwrap();
        assert_eq!(plan(&[], &frame, 2.2), Err(Problem::Count));
        let mut crossed = frame;
        crossed.corners.swap(0, 1);
        assert_eq!(plan(&[&maps[0]], &crossed, 2.2), Err(Problem::InvalidFrame));
        // Top left corner of the photo, where nobody projects.
        assert_eq!(plan(&[&maps[0]], &Frame::rectangle([0.0, 0.0], [40.0, 30.0]), 2.2), Err(Problem::NotInFrame(0)));
        let stats = maps[0].stats;
        let other = CameraMap::from_parts([2, 1], PROJECTOR, 4, stats, vec![PixelState::Unlit; 2], vec![[0.0; 2]; 2]).unwrap();
        assert_eq!(plan(&[&maps[0], &other], &frame, 2.2), Err(Problem::OtherCamera));
    }

    #[test]
    fn a_camera_that_moved_is_measured() {
        let mut studio = Studio::new(CORNER, vec![projector(0.0, 4.0, 3.0)]);
        let first = studio.map(0, |_, _| false);
        assert!(camera_motion(&first, &first).unwrap() < 1e-9);
        // A tenth of a degree: 1.6 pixels.
        studio.camera.yaw += 0.1;
        let moved = camera_motion(&first, &studio.map(0, |_, _| false)).unwrap();
        assert!((moved - 1.6).abs() < 0.3, "{moved}");
        // The noise of a measurement alone.
        studio.camera.yaw -= 0.1;
        studio.projectors.push(studio.projectors[0]);
        assert!(camera_motion(&first, &studio.map(1, |_, _| false)).unwrap() < 0.4);
    }

    #[test]
    fn a_perspective_frame_goes_through_its_corners() {
        let frame = Frame { corners: [[10.0, 20.0], [210.0, 40.0], [190.0, 160.0], [30.0, 140.0]] };
        for (uv, corner) in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].into_iter().zip(frame.corners) {
            let p = frame.place(uv);
            assert!((p[0] - corner[0]).abs() < 1e-9 && (p[1] - corner[1]).abs() < 1e-9, "{p:?} {corner:?}");
        }
        assert!(frame.is_valid());
    }

    #[test]
    fn distances_are_exact() {
        let size = [23, 17];
        let set = |i: usize| i == 40 || i == 200 || i == 333;
        let found = distances(size, set);
        for (i, distance) in found.iter().enumerate() {
            let to = |j: usize| ((i % 23) as f64 - (j % 23) as f64).hypot((i / 23) as f64 - (j / 23) as f64);
            assert!((distance - to(40).min(to(200)).min(to(333))).abs() < 1e-9);
        }
        assert!(distances(size, |_| false).iter().all(|d| d.is_infinite()));
    }

    #[test]
    fn the_nodes_are_added_in_one_undo_step_and_the_others_stay_as_they_are() {
        let studio = Studio::new(WALL, two());
        let maps = studio.maps();
        let maps: Vec<&CameraMap> = maps.iter().collect();
        let plan = plan(&maps, &largest_frame(&maps, 16.0 / 9.0).unwrap(), 2.2).unwrap();
        let outputs: Vec<Output> = (0..2).map(|i| Output { part: plan.parts[i].clone(), mask: Some(format!("calibration/fade {i}.png")), screen: 2 + i as i32 }).collect();
        for inside in [false, true] {
            let mut h = History::new(Graph::new());
            let source = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
            let outer = inside.then(|| h.apply(Command::Group { nodes: vec![source], name: None }).unwrap().created.unwrap());
            let before = h.graph().to_json();
            let nodes: Vec<_> = h.graph().nodes().cloned().collect();
            let component = h.apply(build(h.graph(), source, &outputs).unwrap()).unwrap().created.unwrap();
            let g = h.graph();
            assert!(g.is_component(component) && g.parent_of(component) == outer);
            assert!(nodes.iter().all(|n| g.node(n.id) == Some(n)));
            let kinds = |kind: &str| g.nodes().filter(|n| n.kind == kind).collect::<Vec<_>>();
            assert_eq!((kinds("texture.crop").len(), kinds("texture.mask").len(), kinds("texture.grid_warp").len()), (2, 2, 2));
            assert_eq!(kinds("texture.image")[1].params["file"], ParamValue::Text("calibration/fade 1.png".into()));
            assert_eq!(kinds("output.screen")[1].params["screen"], ParamValue::Int(3));
            assert_eq!(kinds("texture.grid_warp")[0].params["tex_width"], ParamValue::Int(1920));
            // It can be saved and read again.
            assert_eq!(Graph::from_json(&g.to_json()).unwrap().to_json(), g.to_json());
            h.undo().unwrap();
            let undone: Vec<_> = h.graph().nodes().cloned().collect();
            assert!(undone == nodes, "{before}");
        }
        assert!(build(&Graph::new(), NodeId(4), &outputs).is_err());
    }
}
