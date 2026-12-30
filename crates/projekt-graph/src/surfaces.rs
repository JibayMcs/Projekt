//! Mapping surfaces of `texture.surfaces`, kept as JSON in its `surfaces` text parameter. Pure
//! functions, shared by the engine (rendering) and the app (editing).
//!
//! `[{"id": 1, "name": "Window", "shape": "quad", "points": [[0, 0], [1, 0], [1, 1], [0, 1]],
//! "source": 1, "region": [0, 0, 1, 1], "opacity": 1, "feather": 0, "blend": "normal",
//! "visible": true, "locked": false}, ...]`
//!
//! Every field may be omitted: it then takes the default above (a missing `id` gets the
//! smallest free number, missing `points` the default outline of the shape). An empty text is an
//! empty list. The order of the list is the stacking order: the last surface is on top.
//!
//! Points are in normalized output coordinates (origin top left), in the same range as
//! `texture.corner_pin`. By shape:
//! - `quad`, `ellipse`: four corners (top left, top right, bottom right, bottom left), the
//!   ellipse being inscribed in its quad;
//! - `triangle`: three corners (top, bottom right, bottom left);
//! - `polygon`: 3 to [`MAX_POLYGON_POINTS`] corners;
//! - `grid`: `cols` x `rows` points, row by row (`smooth`: bicubic instead of bilinear).
//!
//! `region` is the part of the source shown by the surface, in source coordinates: a rectangle
//! `[x, y, width, height]`, or points `[[x, y], ...]`, three for a triangle and four otherwise. It
//! fills the quad, the grid, or the bounding box of the polygon (which only cuts the image out).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::regular_grid;

/// Largest number of surfaces of a node.
pub const MAX_SURFACES: usize = 128;
/// Longest text read, in bytes (a full list of the largest grids stays well below).
pub const MAX_TEXT: usize = 4 << 20;
/// Number of Texture inputs of the node (`input_1`...).
pub const SOURCES: u32 = 8;
/// Largest number of corners of a polygon.
pub const MAX_POLYGON_POINTS: usize = 64;
/// Number of control points of a grid, per axis (same as `texture.grid_warp`).
pub const GRID_POINTS: std::ops::RangeInclusive<usize> = 2..=17;
/// Range of the destination points (same as `texture.corner_pin`).
pub const POINT_MIN: f32 = -2.0;
pub const POINT_MAX: f32 = 3.0;
/// Largest softening of the edge, as a fraction of the output height.
pub const MAX_FEATHER: f32 = 0.5;

/// Rounding accepted on the borders of a source region.
const REGION_TOLERANCE: f32 = 1e-4;
/// Shift of a copy, so that it does not hide its original.
const COPY_OFFSET: f32 = 0.02;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Quad,
    Triangle,
    Ellipse,
    Polygon,
    Grid,
}

/// Blend modes, in the order of the `mode` parameter of `texture.composite`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Subtract,
    Multiply,
    Screen,
    Overlay,
    Difference,
    Lighten,
    Darken,
}

/// Part of the source shown by a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Region {
    /// `[x, y, width, height]`.
    Rect([f32; 4]),
    /// Three points for a triangle, four otherwise, in the order of the corners.
    Points(Vec<[f32; 2]>),
}

impl Default for Region {
    fn default() -> Self {
        Self::Rect([0.0, 0.0, 1.0, 1.0])
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surface {
    /// Stable identifier, unique in the list; 0 only in a text, for "not given".
    pub id: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub shape: Shape,
    /// Control points of a grid, per axis (unused by the other shapes).
    #[serde(skip_serializing_if = "is_default_grid")]
    pub cols: usize,
    #[serde(skip_serializing_if = "is_default_grid")]
    pub rows: usize,
    #[serde(skip_serializing_if = "is_false")]
    pub smooth: bool,
    pub points: Vec<[f32; 2]>,
    /// Number of the Texture input, from 1 to [`SOURCES`].
    pub source: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub region: Region,
    #[serde(skip_serializing_if = "is_one")]
    pub opacity: f32,
    /// Width of the soft edge, inside the outline, as a fraction of the output height.
    #[serde(skip_serializing_if = "is_default")]
    pub feather: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub blend: Blend,
    #[serde(skip_serializing_if = "is_true")]
    pub visible: bool,
    /// Protects the surface from [`move_surface`]; no effect on the render.
    #[serde(skip_serializing_if = "is_false")]
    pub locked: bool,
}

const DEFAULT_GRID: usize = 3;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn is_default_grid(v: &usize) -> bool {
    *v == DEFAULT_GRID
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_false(v: &bool) -> bool {
    !*v
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            shape: Shape::Quad,
            cols: DEFAULT_GRID,
            rows: DEFAULT_GRID,
            smooth: false,
            points: Vec::new(),
            source: 1,
            region: Region::default(),
            opacity: 1.0,
            feather: 0.0,
            blend: Blend::Normal,
            visible: true,
            locked: false,
        }
    }
}

/// Outline of a shape that fills the whole output.
pub fn default_points(shape: Shape, cols: usize, rows: usize) -> Vec<[f32; 2]> {
    match shape {
        Shape::Quad | Shape::Ellipse => vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        Shape::Triangle => vec![[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]],
        Shape::Polygon => vec![[0.25, 0.0], [0.75, 0.0], [1.0, 0.5], [0.75, 1.0], [0.25, 1.0], [0.0, 0.5]],
        Shape::Grid => regular_grid(cols, rows),
    }
}

impl Surface {
    /// True if the surface can appear in the image (before any channel).
    pub fn shown(&self) -> bool {
        self.visible && self.opacity > 0.0
    }

    /// What makes the surface unusable, in the language of the interface.
    fn check(&self) -> Result<(), String> {
        use projekt_i18n::t;
        if self.shape == Shape::Grid && !(GRID_POINTS.contains(&self.cols) && GRID_POINTS.contains(&self.rows)) {
            return Err(t!("engine.texture.surfaces.bad_grid", min = GRID_POINTS.start(), max = GRID_POINTS.end()));
        }
        let count = self.points.len();
        let (min, max) = match self.shape {
            Shape::Quad | Shape::Ellipse => (4, 4),
            Shape::Triangle => (3, 3),
            Shape::Polygon => (3, MAX_POLYGON_POINTS),
            Shape::Grid => (self.cols * self.rows, self.cols * self.rows),
        };
        if count < min || count > max {
            return Err(t!("engine.texture.surfaces.bad_point_count", count = count, min = min, max = max));
        }
        // A value that is not finite is in no range.
        if !self.points.iter().flatten().all(|v| (POINT_MIN..=POINT_MAX).contains(v)) {
            return Err(t!("engine.texture.surfaces.bad_points", min = POINT_MIN, max = POINT_MAX));
        }
        if !(1..=SOURCES).contains(&self.source) {
            return Err(t!("engine.texture.surfaces.bad_source", max = SOURCES));
        }
        let inside = |v: f32| (-REGION_TOLERANCE..=1.0 + REGION_TOLERANCE).contains(&v);
        let region_ok = match &self.region {
            Region::Rect([x, y, w, h]) => *w > 0.0 && *h > 0.0 && [*x, *y, x + w, y + h].into_iter().all(inside),
            Region::Points(p) => p.len() == if self.shape == Shape::Triangle { 3 } else { 4 } && p.iter().flatten().all(|v| inside(*v)),
        };
        if !region_ok {
            return Err(t!("engine.texture.surfaces.bad_region"));
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(t!("engine.texture.surfaces.bad_opacity"));
        }
        if !(0.0..=MAX_FEATHER).contains(&self.feather) {
            return Err(t!("engine.texture.surfaces.bad_feather", max = MAX_FEATHER));
        }
        Ok(())
    }

    /// Smallest box around the points: `[left, top, right, bottom]`.
    pub fn bounds(&self) -> [f32; 4] {
        self.points.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, p| {
            [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
        })
    }

    /// Homography from the local coordinates of the surface to the output. Local coordinates: the
    /// unit square for a quad and an ellipse, the bounding box for a polygon; for a triangle,
    /// `(a, b)` along its edges from the first corner. `None` for a flat or folded shape, and
    /// for a grid (it has no single homography).
    pub fn output_homography(&self) -> Option<Homography> {
        match self.shape {
            Shape::Quad | Shape::Ellipse => unit_square_to_quad(self.points.as_slice().try_into().ok()?),
            Shape::Triangle => triangle_to_triangle(self.points.as_slice().try_into().ok()?),
            Shape::Polygon => {
                let [x0, y0, x1, y1] = self.bounds();
                unit_square_to_quad([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
            }
            Shape::Grid => None,
        }
    }

    /// Homography from the local coordinates (see [`Surface::output_homography`]; the unit square
    /// for a grid) to the source image. `None` for a flat or folded region.
    pub fn source_homography(&self) -> Option<Homography> {
        if self.shape == Shape::Triangle {
            return triangle_to_triangle(match &self.region {
                Region::Rect([x, y, w, h]) => [[x + w / 2.0, *y], [x + w, y + h], [*x, y + h]],
                Region::Points(p) => p.as_slice().try_into().ok()?,
            });
        }
        unit_square_to_quad(match &self.region {
            Region::Rect([x, y, w, h]) => [[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]],
            Region::Points(p) => p.as_slice().try_into().ok()?,
        })
    }

    /// True if the point `p` (normalized output coordinates) is on the surface. A smooth grid is
    /// tested through the straight cells between its control points.
    pub fn contains(&self, p: [f32; 2]) -> bool {
        match self.shape {
            Shape::Quad | Shape::Triangle | Shape::Polygon => in_polygon(&self.points, p),
            Shape::Ellipse => {
                let Some(h) = self.output_homography() else { return false };
                let center = self.points.iter().fold([0.0; 2], |s, c| [s[0] + f64::from(c[0]) / 4.0, s[1] + f64::from(c[1]) / 4.0]);
                let Some(back) = inverse(&h, center) else { return false };
                let p = p.map(f64::from);
                if back[2][0] * p[0] + back[2][1] * p[1] + back[2][2] <= 0.0 {
                    return false;
                }
                let [x, y] = apply(&back, p);
                (x - 0.5).hypot(y - 0.5) <= 0.5
            }
            Shape::Grid => {
                let at = |i: usize, j: usize| self.points.get(j * self.cols + i).copied().unwrap_or([f32::NAN; 2]);
                (1..self.rows).any(|j| (1..self.cols).any(|i| in_polygon(&[at(i - 1, j - 1), at(i, j - 1), at(i, j), at(i - 1, j)], p)))
            }
        }
    }
}

/// Even-odd rule.
fn in_polygon(points: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut inside = false;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    inside
}

/// Reads the `surfaces` parameter. The error is a sentence for the user, never a panic: damaged
/// JSON, values out of range, oversized lists, duplicate identifiers.
pub fn parse_surfaces(text: &str) -> Result<Vec<Surface>, String> {
    use projekt_i18n::t;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let too_many = || t!("engine.texture.surfaces.too_many", max = MAX_SURFACES);
    if text.len() > MAX_TEXT {
        return Err(too_many());
    }
    let values: Vec<Value> = serde_json::from_str(text).map_err(|e| t!("engine.texture.surfaces.bad_json", e = e))?;
    if values.len() > MAX_SURFACES {
        return Err(too_many());
    }
    let mut surfaces = Vec::with_capacity(values.len());
    let mut ids = HashSet::new();
    for (i, value) in values.into_iter().enumerate() {
        let bad = |e: String| t!("engine.texture.surfaces.bad_surface", n = i + 1, e = e);
        let mut s: Surface = serde_json::from_value(value).map_err(|e| bad(e.to_string()))?;
        // The size of the grid is checked before anything is built from it.
        if s.points.is_empty() && (s.shape != Shape::Grid || (GRID_POINTS.contains(&s.cols) && GRID_POINTS.contains(&s.rows))) {
            s.points = default_points(s.shape, s.cols, s.rows);
        }
        s.check().map_err(bad)?;
        if s.id != 0 && !ids.insert(s.id) {
            return Err(bad(t!("engine.texture.surfaces.duplicate_id", id = s.id)));
        }
        surfaces.push(s);
    }
    let mut next = 1;
    for s in surfaces.iter_mut().filter(|s| s.id == 0) {
        while !ids.insert(next) {
            next += 1;
        }
        s.id = next;
    }
    Ok(surfaces)
}

/// Text of the `surfaces` parameter (empty without surfaces). Default values are left out.
pub fn write_surfaces(surfaces: &[Surface]) -> String {
    if surfaces.is_empty() {
        return String::new();
    }
    serde_json::to_string(surfaces).expect("plain data serializes")
}

/// Identifier for a new surface: above all the others, so that a removed one is not reused by
/// mistake while something still refers to it.
fn new_id(surfaces: &[Surface]) -> u32 {
    let highest = surfaces.iter().map(|s| s.id).max().unwrap_or(0);
    highest.checked_add(1).unwrap_or_else(|| (1..).find(|id| surfaces.iter().all(|s| s.id != *id)).expect("a bounded list leaves free numbers"))
}

/// Position of the surface `id` in the list.
pub fn find_surface(surfaces: &[Surface], id: u32) -> Option<usize> {
    surfaces.iter().position(|s| s.id == id)
}

/// Adds a surface on top, centered on half of the output. Returns its index, `None` if the list
/// is full.
pub fn add_surface(surfaces: &mut Vec<Surface>, shape: Shape, name: &str) -> Option<usize> {
    if surfaces.len() >= MAX_SURFACES {
        return None;
    }
    let points = default_points(shape, DEFAULT_GRID, DEFAULT_GRID).into_iter().map(|p| p.map(|v| 0.25 + v * 0.5)).collect();
    surfaces.push(Surface { id: new_id(surfaces), name: name.to_string(), shape, points, ..Default::default() });
    Some(surfaces.len() - 1)
}

/// Copies the surface at `index` just above it, slightly shifted and unlocked. Returns the index
/// of the copy, `None` if there is no such surface or if the list is full.
pub fn duplicate_surface(surfaces: &mut Vec<Surface>, index: usize, name: &str) -> Option<usize> {
    if surfaces.len() >= MAX_SURFACES {
        return None;
    }
    let mut copy = surfaces.get(index)?.clone();
    copy.id = new_id(surfaces);
    copy.name = name.to_string();
    copy.locked = false;
    translate(&mut copy, [COPY_OFFSET; 2]);
    surfaces.insert(index + 1, copy);
    Some(index + 1)
}

/// Removes the surface at `index`; `None` if there is none.
pub fn remove_surface(surfaces: &mut Vec<Surface>, index: usize) -> Option<Surface> {
    (index < surfaces.len()).then(|| surfaces.remove(index))
}

/// Shifts the points by `delta`, reduced so that all of them stay in range: the shape is kept.
fn translate(surface: &mut Surface, delta: [f32; 2]) {
    let [x0, y0, x1, y1] = surface.bounds();
    // `min` before `max`: a surface already out of range must not panic like `clamp` would.
    let fit = |d: f32, low: f32, high: f32| d.min(POINT_MAX - high).max(POINT_MIN - low);
    let d = [fit(delta[0], x0, x1), fit(delta[1], y0, y1)];
    for p in &mut surface.points {
        *p = [(p[0] + d[0]).clamp(POINT_MIN, POINT_MAX), (p[1] + d[1]).clamp(POINT_MIN, POINT_MAX)];
    }
}

/// Moves the surface at `index` by `delta` (normalized output coordinates), without leaving the
/// range of the points. False if there is no such surface, if it is locked, or if `delta` is not finite.
pub fn move_surface(surfaces: &mut [Surface], index: usize, delta: [f32; 2]) -> bool {
    match surfaces.get_mut(index) {
        Some(s) if !s.locked && delta.iter().all(|d| d.is_finite()) => {
            translate(s, delta);
            true
        }
        _ => false,
    }
}

/// Moves the surface at `from` to the index `to` of the stacking order (0: bottom).
pub fn reorder_surface(surfaces: &mut Vec<Surface>, from: usize, to: usize) -> bool {
    if from >= surfaces.len() || to >= surfaces.len() {
        return false;
    }
    let s = surfaces.remove(from);
    surfaces.insert(to, s);
    true
}

/// Indices of the visible surfaces under the point `p`, from top to bottom. Locked ones are
/// included: an editor that wants to click through them skips them.
pub fn surfaces_at(surfaces: &[Surface], p: [f32; 2]) -> impl Iterator<Item = usize> {
    surfaces.iter().enumerate().rev().filter(move |(_, s)| s.visible && s.contains(p)).map(|(i, _)| i)
}

/// Index of the topmost visible surface under the point `p`.
pub fn surface_at(surfaces: &[Surface], p: [f32; 2]) -> Option<usize> {
    surfaces_at(surfaces, p).next()
}

/// 3x3 matrix, by rows, applied to `(x, y, 1)`.
pub type Homography = [[f64; 3]; 3];

/// Homography mapping the unit square (0,0) (1,0) (1,1) (0,1) onto the quad `corners`
/// (top-left, top-right, bottom-right, bottom-left). `None` if the quad is degenerate or
/// not convex (the warp would fold).
pub fn unit_square_to_quad(corners: [[f32; 2]; 4]) -> Option<Homography> {
    let c: Vec<[f64; 2]> = corners.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]).collect();
    // Convex and non-degenerate: all cross products of consecutive edges have the same sign.
    let mut sign = 0.0f64;
    for i in 0..4 {
        let (a, b, d) = (c[i], c[(i + 1) % 4], c[(i + 2) % 4]);
        let cross = (b[0] - a[0]) * (d[1] - b[1]) - (b[1] - a[1]) * (d[0] - b[0]);
        if cross.abs() < 1e-9 || (sign != 0.0 && cross.signum() != sign) {
            return None;
        }
        sign = cross.signum();
    }
    let (x0, y0, x1, y1, x2, y2, x3, y3) = (c[0][0], c[0][1], c[1][0], c[1][1], c[2][0], c[2][1], c[3][0], c[3][1]);
    let sx = x0 - x1 + x2 - x3;
    let sy = y0 - y1 + y2 - y3;
    if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
        return Some([[x1 - x0, x3 - x0, x0], [y1 - y0, y3 - y0, y0], [0.0, 0.0, 1.0]]);
    }
    let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
    let den = dx1 * dy2 - dx2 * dy1;
    if den.abs() < 1e-12 {
        return None;
    }
    let g = (sx * dy2 - dx2 * sy) / den;
    let h = (dx1 * sy - sx * dy1) / den;
    Some([[x1 - x0 + g * x1, x3 - x0 + h * x3, x0], [y1 - y0 + g * y1, y3 - y0 + h * y3, y0], [g, h, 1.0]])
}

/// Affine map from `(a, b)`, along the edges from the first corner, to the triangle `corners`.
/// `None` for a flat triangle.
fn triangle_to_triangle(corners: [[f32; 2]; 3]) -> Option<Homography> {
    let [p, q, r] = corners.map(|c| c.map(f64::from));
    let m = [[q[0] - p[0], r[0] - p[0], p[0]], [q[1] - p[1], r[1] - p[1], p[1]], [0.0, 0.0, 1.0]];
    ((m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs() >= 1e-9).then_some(m)
}

/// Applies a homography to a point.
pub fn apply(m: &Homography, p: [f64; 2]) -> [f64; 2] {
    let w = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2];
    [(m[0][0] * p[0] + m[0][1] * p[1] + m[0][2]) / w, (m[1][0] * p[0] + m[1][1] * p[1] + m[1][2]) / w]
}

/// Inverse by the adjugate, scaled so that `w` is positive at the quad centroid (a negative
/// scale would otherwise make the shader reject the whole quad).
pub fn inverse(m: &Homography, centroid: [f64; 2]) -> Option<Homography> {
    let a = m;
    let cof = [
        [a[1][1] * a[2][2] - a[1][2] * a[2][1], a[0][2] * a[2][1] - a[0][1] * a[2][2], a[0][1] * a[1][2] - a[0][2] * a[1][1]],
        [a[1][2] * a[2][0] - a[1][0] * a[2][2], a[0][0] * a[2][2] - a[0][2] * a[2][0], a[0][2] * a[1][0] - a[0][0] * a[1][2]],
        [a[1][0] * a[2][1] - a[1][1] * a[2][0], a[0][1] * a[2][0] - a[0][0] * a[2][1], a[0][0] * a[1][1] - a[0][1] * a[1][0]],
    ];
    let det = a[0][0] * cof[0][0] + a[0][1] * cof[1][0] + a[0][2] * cof[2][0];
    if det.abs() < 1e-12 {
        return None;
    }
    let w = cof[2][0] * centroid[0] + cof[2][1] * centroid[1] + cof[2][2];
    let k = if w < 0.0 { -1.0 } else { 1.0 };
    let mut out = cof;
    for row in &mut out {
        for v in row.iter_mut() {
            *v *= k;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_values_take_their_defaults() {
        assert_eq!(parse_surfaces("").unwrap(), []);
        assert_eq!(parse_surfaces(" \n").unwrap(), []);
        assert_eq!(parse_surfaces("[]").unwrap(), []);
        let s = parse_surfaces(r#"[{}, {"id": 1, "shape": "grid", "cols": 4, "rows": 2}, {"shape": "triangle"}]"#).unwrap();
        // The missing identifiers avoid the given ones.
        assert_eq!(s.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 1, 3]);
        assert_eq!(s[0], Surface { id: 2, points: default_points(Shape::Quad, 0, 0), ..Default::default() });
        assert_eq!(s[1].points, regular_grid(4, 2));
        assert_eq!(s[2].points.len(), 3);
        assert!(s.iter().all(Surface::shown));
    }

    #[test]
    fn a_list_survives_a_round_trip() {
        let mut list = vec![];
        for shape in [Shape::Quad, Shape::Triangle, Shape::Ellipse, Shape::Polygon, Shape::Grid] {
            add_surface(&mut list, shape, "Fenêtre \"1\"").unwrap();
        }
        list[0].region = Region::Points(vec![[0.0, 0.1], [1.0, 0.0], [0.9, 1.0], [0.0, 1.0]]);
        list[1].region = Region::Rect([0.1, 0.2, 0.3, 0.4]);
        list[2].blend = Blend::Multiply;
        list[2].feather = 0.1;
        list[3].opacity = 0.3;
        list[3].visible = false;
        list[4].locked = true;
        list[4].smooth = true;
        let text = write_surfaces(&list);
        assert_eq!(parse_surfaces(&text).unwrap(), list);
        assert_eq!(write_surfaces(&[]), "");
    }

    #[test]
    fn damaged_or_oversized_texts_are_errors() {
        let bad = [
            "{", "null", "3", "[3]", "[null]", r#"{"id": 1}"#, r#"[{"shape": "star"}]"#, r#"[{"blend": "burn"}]"#,
            r#"[{"points": [[0, 0], [1, 0], [1, 1]]}]"#,
            r#"[{"points": [[0, 0], [1, 0], [1, 1], [0, 1e39]]}]"#,
            r#"[{"points": [[0, 0], [1, 0], [1, 1], [0, 1e999]]}]"#,
            r#"[{"points": [[0, 0], [1, 0], [1, 1], [0, 3.5]]}]"#,
            r#"[{"shape": "triangle", "points": [[0, 0], [1, 0], [1, 1], [0, 1]]}]"#,
            r#"[{"shape": "polygon", "points": [[0, 0], [1, 0]]}]"#,
            r#"[{"shape": "grid", "cols": 4000000000, "rows": 4000000000}]"#,
            r#"[{"shape": "grid", "cols": 1}]"#,
            r#"[{"shape": "grid", "points": [[0, 0]]}]"#,
            r#"[{"source": 0}]"#, r#"[{"source": 9}]"#, r#"[{"source": -1}]"#,
            r#"[{"region": [0, 0, 0, 1]}]"#, r#"[{"region": [0.5, 0, 1, 1]}]"#, r#"[{"region": [[0, 0]]}]"#, r#"[{"region": [0, 0, 1]}]"#,
            r#"[{"opacity": 2}]"#, r#"[{"opacity": 1e39}]"#, r#"[{"feather": -1}]"#,
            r#"[{"id": 5}, {"id": 5}]"#, r#"[{"id": -1}]"#, r#"[{"id": 99999999999}]"#,
        ];
        for text in bad {
            let e = parse_surfaces(text).expect_err(text);
            assert!(!e.is_empty() && !e.starts_with("engine."), "{text}: {e}");
        }
        assert!(parse_surfaces(&"[".repeat(100_000)).is_err());
        let list = |n: usize| format!("[{}]", vec!["{}"; n].join(","));
        assert_eq!(parse_surfaces(&list(MAX_SURFACES)).unwrap().len(), MAX_SURFACES);
        assert!(parse_surfaces(&list(MAX_SURFACES + 1)).is_err());
        assert!(parse_surfaces(&list(MAX_TEXT)).is_err());
    }

    #[test]
    fn truncated_texts_never_panic() {
        let mut list = vec![];
        add_surface(&mut list, Shape::Grid, "é");
        add_surface(&mut list, Shape::Quad, "b");
        let text = write_surfaces(&list);
        for (i, _) in text.char_indices().skip(1) {
            assert!(parse_surfaces(&text[..i]).is_err());
        }
    }

    #[test]
    fn surfaces_are_added_copied_moved_and_ordered() {
        let mut list = vec![];
        assert_eq!(add_surface(&mut list, Shape::Quad, "a"), Some(0));
        assert_eq!(add_surface(&mut list, Shape::Ellipse, "b"), Some(1));
        list[0].locked = true;
        assert_eq!(duplicate_surface(&mut list, 0, "a2"), Some(1));
        let names = |l: &[Surface]| l.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&list), ["a", "a2", "b"]);
        assert_eq!(list.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 3, 2]);
        assert!(!list[1].locked && list[1].points != list[0].points);
        assert_eq!(duplicate_surface(&mut list, 9, "x"), None);

        assert!(!move_surface(&mut list, 0, [0.1, 0.0]), "locked");
        assert!(!move_surface(&mut list, 2, [f32::NAN, 0.0]));
        assert!(!move_surface(&mut list, 9, [0.1, 0.0]));
        assert!(move_surface(&mut list, 2, [0.25, -0.25]));
        assert_eq!(list[2].points[0], [0.5, 0.0]);
        // Stopped at the limit without being deformed.
        assert!(move_surface(&mut list, 2, [100.0, 0.0]));
        assert_eq!(list[2].bounds(), [2.5, 0.0, 3.0, 0.5]);

        assert!(reorder_surface(&mut list, 0, 2));
        assert_eq!(names(&list), ["a2", "b", "a"]);
        assert!(!reorder_surface(&mut list, 0, 3));
        assert_eq!(find_surface(&list, 3), Some(0));
        assert_eq!(remove_surface(&mut list, 0).unwrap().name, "a2");
        assert!(remove_surface(&mut list, 5).is_none());

        list[0].id = u32::MAX;
        let i = add_surface(&mut list, Shape::Quad, "c").unwrap();
        assert_eq!(list[i].id, 2);
        while add_surface(&mut list, Shape::Quad, "").is_some() {}
        assert_eq!(list.len(), MAX_SURFACES);
        assert_eq!(duplicate_surface(&mut list, 0, ""), None);
        assert!(parse_surfaces(&write_surfaces(&list)).is_ok());
    }

    #[test]
    fn the_topmost_visible_surface_is_found() {
        let mut list = vec![];
        // All on the box from 0.25 to 0.75.
        add_surface(&mut list, Shape::Quad, "quad");
        add_surface(&mut list, Shape::Ellipse, "ellipse");
        add_surface(&mut list, Shape::Triangle, "triangle");
        assert_eq!(surface_at(&list, [0.5, 0.5]), Some(2));
        assert_eq!(surface_at(&list, [0.3, 0.4]), Some(1), "beside the triangle");
        assert_eq!(surface_at(&list, [0.26, 0.26]), Some(0), "corner of the quad, outside the ellipse");
        assert_eq!(surface_at(&list, [0.1, 0.5]), None);
        assert_eq!(surfaces_at(&list, [0.5, 0.5]).collect::<Vec<_>>(), [2, 1, 0]);
        list[2].visible = false;
        assert_eq!(surface_at(&list, [0.5, 0.5]), Some(1));

        let mut grid = vec![];
        add_surface(&mut grid, Shape::Grid, "");
        grid[0].points[4] = [0.5, 0.3];
        assert_eq!(surface_at(&grid, [0.5, 0.5]), Some(0));
        assert_eq!(surface_at(&grid, [0.8, 0.5]), None);
        // Concave polygon.
        let hollow = Surface { shape: Shape::Polygon, points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 0.2], [0.0, 1.0]], ..Default::default() };
        assert!(hollow.contains([0.1, 0.5]) && !hollow.contains([0.5, 0.5]));
    }

    #[test]
    fn homographies_follow_the_corners() {
        let close = |a: [f64; 2], b: [f32; 2]| (a[0] - f64::from(b[0])).abs() < 1e-6 && (a[1] - f64::from(b[1])).abs() < 1e-6;
        let t = Surface { shape: Shape::Triangle, points: vec![[0.2, 0.1], [0.9, 0.8], [0.0, 0.7]], ..Default::default() };
        let (out, src) = (t.output_homography().unwrap(), t.source_homography().unwrap());
        for (local, o, s) in [([0.0, 0.0], [0.2, 0.1], [0.5, 0.0]), ([1.0, 0.0], [0.9, 0.8], [1.0, 1.0]), ([0.0, 1.0], [0.0, 0.7], [0.0, 1.0])] {
            assert!(close(apply(&out, local), o) && close(apply(&src, local), s));
        }
        let q = Surface { region: Region::Rect([0.5, 0.0, 0.5, 0.25]), points: default_points(Shape::Quad, 0, 0), ..Default::default() };
        assert!(close(apply(&q.source_homography().unwrap(), [1.0, 1.0]), [1.0, 0.25]));
        let folded = Surface { points: vec![[0.0, 0.0], [1.0, 0.0], [0.5, 0.1], [0.0, 1.0]], ..Default::default() };
        assert!(folded.output_homography().is_none());
    }
}
