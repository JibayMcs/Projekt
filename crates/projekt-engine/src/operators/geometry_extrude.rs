//! `geometry.extrude`: closed 2D shape (circle, polygon, text outline) extruded along Z, with
//! a simple bevel.
//!
//! This file also holds the 2D building blocks shared by `geometry.sweep` and `geometry.text`:
//! contour cleaning, per-vertex normals with hard corners ([`contour_entries`]) and the
//! triangulation of polygons with holes ([`triangulate`]).
//!
//! Conventions: the shape lies in the XY plane, the extrusion is centered on Z (from `-depth / 2`
//! to `depth / 2`), outer contours are counter-clockwise and holes clockwise, so that the outward
//! normal of the solid is always on the right of the direction of travel of a contour.

use std::f32::consts::FRAC_PI_2;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, Mesh, Vertex};
use crate::{Context, operator};

pub(crate) type P2 = [f32; 2];

/// Squared distance under which two consecutive points are the same point.
const SAME_POINT: f32 = 1e-14;

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist2(a: P2, b: P2) -> f32 {
    let d = sub(a, b);
    d[0] * d[0] + d[1] * d[1]
}

fn cross2(a: P2, b: P2) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn normalize2(v: P2) -> P2 {
    let n = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if n > 1e-20 { [v[0] / n, v[1] / n] } else { [0.0, 0.0] }
}

/// Removes consecutive duplicate points (and, for a closed contour, the closing duplicate).
pub(crate) fn clean(points: &[P2], closed: bool) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|&l| dist2(l, p) > SAME_POINT) {
            out.push(p);
        }
    }
    if closed {
        while out.len() > 1 && dist2(out[0], out[out.len() - 1]) <= SAME_POINT {
            out.pop();
        }
    }
    out
}

/// Signed area (positive when counter-clockwise).
pub(crate) fn signed_area(points: &[P2]) -> f32 {
    let n = points.len();
    (0..n).map(|i| cross2(points[i], points[(i + 1) % n])).sum::<f32>() * 0.5
}

/// True when `p` is inside the closed polygon (even-odd rule).
fn inside(points: &[P2], p: P2) -> bool {
    let n = points.len();
    let mut result = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (points[i], points[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            result = !result;
        }
        j = i;
    }
    result
}

/// A vertex of a contour ring: position, outward 2D normal, offset direction and arc length.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    pub pos: P2,
    /// Unit normal on the right of the direction of travel.
    pub normal: P2,
    /// Vector to subtract from `pos` times a distance to inset the contour by that distance
    /// (the corner's miter).
    pub miter: P2,
    /// Position along the contour, from 0 to 1.
    pub u: f32,
    /// A quad joins this entry to the next one (false between the two halves of a hard corner
    /// and after the last one).
    pub connect: bool,
}

/// Miter vector of a corner between two unit edge normals (length clamped to 3).
fn miter_of(previous: P2, next: P2) -> P2 {
    let d = previous[0] * next[0] + previous[1] * next[1];
    let k = 1.0 / (1.0 + d).max(0.05);
    let m = [(previous[0] + next[0]) * k, (previous[1] + next[1]) * k];
    let len = (m[0] * m[0] + m[1] * m[1]).sqrt();
    if len > 3.0 { [m[0] * 3.0 / len, m[1] * 3.0 / len] } else { m }
}

/// Unit normals on the right of each edge (`n` edges when closed, `n - 1` otherwise).
fn edge_normals(points: &[P2], closed: bool) -> Vec<P2> {
    let n = points.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    (0..count)
        .map(|i| {
            let d = sub(points[(i + 1) % n], points[i]);
            normalize2([d[1], -d[0]])
        })
        .collect()
}

/// Ring of a cleaned contour (at least 2 points; 3 if closed). Corners sharper than the angle
/// whose cosine is `smooth_cos` are split in two entries with the normal of each edge (hard
/// edge); the others get the averaged normal. A closed contour ends with a copy of its first
/// entry (`u = 1`), so that the seam has a vertex on each side.
pub(crate) fn contour_entries(points: &[P2], closed: bool, smooth_cos: f32) -> Vec<Entry> {
    let n = points.len();
    let normals = edge_normals(points, closed);
    let mut cumulative = vec![0.0f32; n];
    for i in 1..n {
        cumulative[i] = cumulative[i - 1] + dist2(points[i], points[i - 1]).sqrt();
    }
    let total = cumulative[n - 1] + if closed { dist2(points[0], points[n - 1]).sqrt() } else { 0.0 };
    let total = total.max(1e-20);
    let mut out = Vec::with_capacity(n + 2);
    for i in 0..n {
        let previous = if closed { Some(normals[(i + n - 1) % n]) } else if i > 0 { Some(normals[i - 1]) } else { None };
        let next = if closed || i + 1 < n { Some(normals[i]) } else { None };
        let u = cumulative[i] / total;
        let pos = points[i];
        match (previous, next) {
            (Some(p), Some(q)) => {
                let miter = miter_of(p, q);
                if p[0] * q[0] + p[1] * q[1] < smooth_cos {
                    out.push(Entry { pos, normal: p, miter, u, connect: false });
                    out.push(Entry { pos, normal: q, miter, u, connect: true });
                } else {
                    let normal = normalize2([p[0] + q[0], p[1] + q[1]]);
                    let normal = if normal == [0.0, 0.0] { p } else { normal };
                    out.push(Entry { pos, normal, miter, u, connect: true });
                }
            }
            (Some(v), None) | (None, Some(v)) => out.push(Entry { pos, normal: v, miter: v, u, connect: i + 1 < n }),
            (None, None) => {}
        }
    }
    if closed {
        let mut seam = out[0];
        seam.u = 1.0;
        seam.connect = false;
        out.push(seam);
    }
    out
}

/// Points of a closed contour moved inward (into the solid) by `distance`.
fn inset(points: &[P2], distance: f32) -> Vec<P2> {
    if distance <= 0.0 {
        return points.to_vec();
    }
    let n = points.len();
    let normals = edge_normals(points, true);
    (0..n)
        .map(|i| {
            let m = miter_of(normals[(i + n - 1) % n], normals[i]);
            [points[i][0] - m[0] * distance, points[i][1] - m[1] * distance]
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Triangulation

fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    // Proper crossing only: sharing an end point is not a crossing.
    let (d1, d2) = (cross2(sub(b, a), sub(c, a)), cross2(sub(b, a), sub(d, a)));
    let (d3, d4) = (cross2(sub(d, c), sub(a, c)), cross2(sub(d, c), sub(b, c)));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

fn in_triangle(a: P2, b: P2, c: P2, p: P2) -> bool {
    let (d1, d2, d3) = (cross2(sub(b, a), sub(p, a)), cross2(sub(c, b), sub(p, b)), cross2(sub(a, c), sub(p, c)));
    d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
}

/// Triangulates a polygon with holes: `rings[0]` is the outer ring (counter-clockwise), the
/// others are the holes (clockwise). Returns triangles (counter-clockwise) as indices into the
/// concatenation of the rings.
pub(crate) fn triangulate(rings: &[Vec<P2>]) -> Vec<u32> {
    triangulate_checked(rings).0
}

/// Same as [`triangulate`], and tells whether the polygon was cut cleanly (false: ear clipping
/// stalled, the polygon is probably self-intersecting).
fn triangulate_checked(rings: &[Vec<P2>]) -> (Vec<u32>, bool) {
    let mut points: Vec<P2> = Vec::new();
    let mut ranges = Vec::new();
    for r in rings {
        ranges.push(points.len()..points.len() + r.len());
        points.extend_from_slice(r);
    }
    let Some(outer) = ranges.first() else { return (Vec::new(), true) };
    let mut polygon: Vec<usize> = outer.clone().collect();

    // Bridges: holes by decreasing rightmost x, each joined to a visible vertex of the polygon.
    let mut holes: Vec<usize> = (1..ranges.len()).collect();
    let rightmost = |h: usize| ranges[h].clone().max_by(|&a, &b| points[a][0].total_cmp(&points[b][0])).unwrap_or(0);
    holes.sort_by(|&a, &b| points[rightmost(b)][0].total_cmp(&points[rightmost(a)][0]));
    for h in holes {
        let hv = rightmost(h);
        let mut candidates: Vec<usize> = (0..polygon.len()).collect();
        candidates.sort_by(|&a, &b| dist2(points[polygon[a]], points[hv]).total_cmp(&dist2(points[polygon[b]], points[hv])));
        let visible = |pv: usize| -> bool {
            let (a, b) = (points[hv], points[pv]);
            let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            if !inside(&rings[0], mid) || (1..rings.len()).any(|k| inside(&rings[k], mid)) {
                return false;
            }
            for r in &ranges {
                for i in r.clone() {
                    let j = if i + 1 == r.end { r.start } else { i + 1 };
                    if segments_cross(a, b, points[i], points[j]) {
                        return false;
                    }
                }
            }
            true
        };
        let chosen = candidates.iter().copied().find(|&c| visible(polygon[c])).unwrap_or(candidates[0]);
        let pv = polygon[chosen];
        let r = &ranges[h];
        let mut merged: Vec<usize> = polygon[..=chosen].to_vec();
        let length = r.len();
        for k in 0..=length {
            merged.push(r.start + (hv - r.start + k) % length);
        }
        merged.push(pv);
        merged.extend_from_slice(&polygon[chosen + 1..]);
        polygon = merged;
    }

    // Ear clipping.
    let scale = points.iter().fold(0.0f32, |m, p| m.max(p[0].abs()).max(p[1].abs())).max(1e-12);
    let epsilon = scale * scale * 1e-10;
    let mut triangles = Vec::with_capacity(polygon.len().saturating_sub(2) * 3);
    let mut guard = polygon.len() * polygon.len() + 16;
    let mut i = 0;
    while polygon.len() > 3 && guard > 0 {
        guard -= 1;
        let n = polygon.len();
        let (ia, ib, ic) = (polygon[(i + n - 1) % n], polygon[i % n], polygon[(i + 1) % n]);
        let (a, b, c) = (points[ia], points[ib], points[ic]);
        let area = cross2(sub(b, a), sub(c, a));
        if area.abs() <= epsilon {
            polygon.remove(i % n);
            continue;
        }
        let ear = area > 0.0
            && !polygon.iter().any(|&k| {
                let p = points[k];
                k != ia && k != ib && k != ic && p != a && p != b && p != c && in_triangle(a, b, c, p)
            });
        if ear {
            triangles.extend([ia as u32, ib as u32, ic as u32]);
            polygon.remove(i % n);
            i = i.saturating_sub(1);
        } else {
            i += 1;
            if i >= polygon.len() {
                i = 0;
            }
        }
    }
    if polygon.len() == 3 {
        let (a, b, c) = (points[polygon[0]], points[polygon[1]], points[polygon[2]]);
        if cross2(sub(b, a), sub(c, a)) > epsilon {
            triangles.extend(polygon.iter().map(|&k| k as u32));
        }
    } else if polygon.len() > 3 {
        // Ear clipping stalled (degenerate input): fan the remainder, better than a hole.
        for k in 1..polygon.len() - 1 {
            triangles.extend([polygon[0] as u32, polygon[k] as u32, polygon[k + 1] as u32]);
        }
        return (triangles, false);
    }
    (triangles, true)
}

// ---------------------------------------------------------------------------------------------
// Extrusion

#[derive(Debug, Clone, Copy)]
pub(crate) struct ExtrudeParams {
    pub depth: f32,
    pub bevel: f32,
    pub bevel_segments: u32,
    /// Cosine of the angle above which a corner is smooth.
    pub smooth_cos: f32,
}

/// A solid group: one outer contour (counter-clockwise) and its holes (clockwise).
struct Group {
    rings: Vec<Vec<P2>>,
}

/// Sorts closed contours into outer contours and holes by nesting depth (even-odd), and orients
/// them.
fn groups(contours: &[Vec<P2>]) -> Vec<Group> {
    let polygons: Vec<Vec<P2>> = contours
        .iter()
        .map(|c| clean(c, true))
        .filter(|c| c.len() >= 3 && signed_area(c).abs() > 1e-14)
        .collect();
    let depth: Vec<usize> =
        (0..polygons.len()).map(|i| (0..polygons.len()).filter(|&j| j != i && inside(&polygons[j], polygons[i][0])).count()).collect();
    let oriented: Vec<Vec<P2>> = polygons
        .into_iter()
        .zip(&depth)
        .map(|(mut p, &d)| {
            if (signed_area(&p) > 0.0) != (d % 2 == 0) {
                p.reverse();
            }
            p
        })
        .collect();
    let mut result = Vec::new();
    for (i, outer) in oriented.iter().enumerate().filter(|(i, _)| depth[*i].is_multiple_of(2)) {
        let mut rings = vec![outer.clone()];
        for (j, hole) in oriented.iter().enumerate() {
            if depth[j] == depth[i] + 1 && inside(outer, hole[0]) {
                rings.push(hole.clone());
            }
        }
        result.push(Group { rings });
    }
    result
}

/// Extrudes closed contours (all in the XY plane) along Z. Fails if there is nothing to extrude.
/// If the bevel is too large for the thin parts of the shape (the inset caps would cross
/// themselves), it is reduced until the caps can be cut.
pub(crate) fn extrude(contours: &[Vec<P2>], p: &ExtrudeParams) -> Result<Mesh, String> {
    let groups = groups(contours);
    if groups.is_empty() {
        return Err(projekt_i18n::t!("engine.geometry.shape_empty"));
    }
    let mut bevel = p.bevel.clamp(0.0, p.depth * 0.5);
    for _ in 0..8 {
        if let Some(mesh) = build(&groups, p, bevel) {
            return Ok(mesh);
        }
        bevel *= 0.5;
    }
    build(&groups, p, 0.0).ok_or_else(|| projekt_i18n::t!("engine.geometry.shape_empty"))
}

/// The mesh for a given bevel, `None` if a cap could not be cut cleanly (and the bevel is not 0).
fn build(groups: &[Group], p: &ExtrudeParams, bevel: f32) -> Option<Mesh> {
    let half = p.depth * 0.5;
    let segments = p.bevel_segments.max(1);

    // Rings from front to back: inset distance, z, and the normal as (weight of the 2D normal, z).
    let mut rings: Vec<(f32, f32, [f32; 2])> = Vec::new();
    if bevel <= 0.0 {
        rings.push((0.0, half, [1.0, 0.0]));
        rings.push((0.0, -half, [1.0, 0.0]));
    } else {
        let angle = |k: u32| {
            if segments == 1 { FRAC_PI_2 * 0.5 } else { FRAC_PI_2 * k as f32 / segments as f32 }
        };
        let straight = half - bevel > 1e-6;
        for k in 0..=segments {
            let a = if segments == 1 { angle(0) } else { angle(k) };
            let t = FRAC_PI_2 * k as f32 / segments as f32;
            rings.push((bevel * (1.0 - t.sin()), half - bevel + bevel * t.cos(), [a.sin(), a.cos()]));
        }
        for k in (0..=segments).rev().skip(usize::from(!straight)) {
            let a = if segments == 1 { angle(0) } else { angle(k) };
            let t = FRAC_PI_2 * k as f32 / segments as f32;
            rings.push((bevel * (1.0 - t.sin()), -(half - bevel + bevel * t.cos()), [a.sin(), -a.cos()]));
        }
    }

    // Bounds, to scale the uv uniformly.
    let all = groups.iter().flat_map(|g| g.rings[0].iter());
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in all {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let reference = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for group in groups {
        // Caps on the inset contours.
        let capped: Vec<Vec<P2>> = group.rings.iter().map(|r| inset(r, bevel)).collect();
        let (triangles, clean_cut) = triangulate_checked(&capped);
        if !clean_cut && bevel > 0.0 {
            return None;
        }
        for (front, z, nz) in [(true, half, 1.0f32), (false, -half, -1.0)] {
            let base = vertices.len() as u32;
            for q in capped.iter().flatten() {
                let u = if front { (q[0] - lo[0]) / reference } else { (hi[0] - q[0]) / reference };
                vertices.push(Vertex { position: [q[0], q[1], z], normal: [0.0, 0.0, nz], uv: [u, (hi[1] - q[1]) / reference] });
            }
            for t in triangles.as_chunks::<3>().0 {
                if front {
                    indices.extend([base + t[0], base + t[1], base + t[2]]);
                } else {
                    indices.extend([base + t[0], base + t[2], base + t[1]]);
                }
            }
        }
        // Sides and bevels.
        for contour in &group.rings {
            let entries = contour_entries(contour, true, p.smooth_cos);
            let perimeter: f32 = (0..contour.len()).map(|i| dist2(contour[i], contour[(i + 1) % contour.len()]).sqrt()).sum();
            let start = vertices.len() as u32;
            for &(distance, z, normal) in &rings {
                for e in &entries {
                    let n = [e.normal[0] * normal[0], e.normal[1] * normal[0], normal[1]];
                    vertices.push(Vertex {
                        position: [e.pos[0] - e.miter[0] * distance, e.pos[1] - e.miter[1] * distance, z],
                        normal: n,
                        uv: [e.u * perimeter / reference, (half - z) / reference],
                    });
                }
            }
            let width = entries.len() as u32;
            for r in 0..rings.len() as u32 - 1 {
                for (i, e) in entries.iter().enumerate() {
                    if !e.connect {
                        continue;
                    }
                    let i = i as u32;
                    let (a0, a1) = (start + r * width + i, start + r * width + i + 1);
                    let (b0, b1) = (start + (r + 1) * width + i, start + (r + 1) * width + i + 1);
                    indices.extend([a0, b0, a1, a1, b0, b1]);
                }
            }
        }
    }
    Some(Mesh::new(vertices, indices))
}

/// Closed contours of a geometry's shape, projected on XY.
pub(crate) fn closed_contours(g: &Geometry) -> Result<Vec<Vec<P2>>, String> {
    let shape = g.shape.as_ref().ok_or_else(|| projekt_i18n::t!("engine.geometry.shape_missing"))?;
    let closed: Vec<Vec<P2>> =
        shape.contours.iter().filter(|c| c.closed).map(|c| c.points.iter().map(|p| [p[0], p[1]]).collect()).collect();
    if closed.is_empty() {
        return Err(projekt_i18n::t!("engine.geometry.shape_not_closed"));
    }
    Ok(closed)
}

#[derive(Default)]
struct Extrude;

impl Producer for Extrude {
    const INPUTS: &'static [&'static str] = &["shape"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("shape").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let contours = closed_contours(input)?;
        let p = &ctx.params;
        let params = ExtrudeParams {
            depth: p.float("depth"),
            bevel: p.float("bevel"),
            bevel_segments: p.int("bevel_segments").max(1) as u32,
            smooth_cos: p.float("smooth_angle").to_radians().cos(),
        };
        Ok(Geometry::from_mesh(extrude(&contours, &params)?))
    }
}

operator!("geometry.extrude", GeometryNode<Extrude>);

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn square(side: f32) -> Vec<P2> {
        let h = side / 2.0;
        vec![[-h, -h], [h, -h], [h, h], [-h, h]]
    }

    pub(crate) fn circle(r: f32, n: usize) -> Vec<P2> {
        (0..n).map(|i| [r * (std::f32::consts::TAU * i as f32 / n as f32).cos(), r * (std::f32::consts::TAU * i as f32 / n as f32).sin()]).collect()
    }

    /// Checks unit normals, valid indices and that no triangle faces against its vertex normals.
    pub(crate) fn assert_sound(m: &Mesh) {
        assert_eq!(m.indices.len() % 3, 0);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        for v in &m.vertices {
            let n = v.normal;
            assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-3, "normal {n:?}");
            assert!(v.uv.iter().all(|c| c.is_finite()) && v.position.iter().all(|c| c.is_finite()));
        }
    }

    /// Number of triangles whose geometric normal opposes the average of their vertex normals.
    pub(crate) fn inward_triangles(m: &Mesh) -> usize {
        let mut bad = 0;
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize]);
            let u = [b.position[0] - a.position[0], b.position[1] - a.position[1], b.position[2] - a.position[2]];
            let v = [c.position[0] - a.position[0], c.position[1] - a.position[1], c.position[2] - a.position[2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len < 1e-9 {
                continue;
            }
            let avg: [f32; 3] = std::array::from_fn(|k| a.normal[k] + b.normal[k] + c.normal[k]);
            if n[0] * avg[0] + n[1] * avg[1] + n[2] * avg[2] <= 0.0 {
                bad += 1;
            }
        }
        bad
    }

    pub(crate) fn bounds(m: &Mesh) -> ([f32; 3], [f32; 3]) {
        m.bounds().expect("non-empty mesh")
    }

    fn params(depth: f32, bevel: f32, segments: u32) -> ExtrudeParams {
        ExtrudeParams { depth, bevel, bevel_segments: segments, smooth_cos: 40f32.to_radians().cos() }
    }

    #[test]
    fn square_prism_has_exact_bounds_and_counts() {
        let m = extrude(&[square(2.0)], &params(1.0, 0.0, 1)).unwrap();
        assert_sound(&m);
        // 2 caps of 4 vertices; 4 hard corners = 8 entries + seam = 9 per ring, 2 rings.
        assert_eq!(m.vertices.len(), 4 + 4 + 2 * 9);
        let (lo, hi) = bounds(&m);
        assert_eq!((lo, hi), ([-1.0, -1.0, -0.5], [1.0, 1.0, 0.5]));
        assert_eq!(inward_triangles(&m), 0);
        // 2 triangles per cap, 2 per side face.
        assert_eq!(m.triangle_count(), 2 * 2 + 4 * 2);
    }

    #[test]
    fn bevel_keeps_the_bounds_and_the_orientation() {
        let m = extrude(&[circle(1.0, 24)], &params(0.5, 0.1, 3)).unwrap();
        assert_sound(&m);
        let (lo, hi) = bounds(&m);
        assert!((hi[2] - 0.25).abs() < 1e-5 && (lo[2] + 0.25).abs() < 1e-5);
        assert!(hi[0] <= 1.0001 && hi[0] > 0.99);
        assert_eq!(inward_triangles(&m), 0);
    }

    #[test]
    fn holes_are_cut_out_whatever_their_orientation() {
        let outer = square(4.0);
        let mut hole = square(1.0);
        hole.reverse(); // wrong orientation on purpose
        let m = extrude(&[outer, hole], &params(1.0, 0.0, 1)).unwrap();
        assert_sound(&m);
        assert_eq!(inward_triangles(&m), 0);
        // Area of the front cap: 16 - 1.
        let mut area = 0.0;
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize].position);
            if a[2] > 0.49 && b[2] > 0.49 && c[2] > 0.49 {
                area += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) * 0.5;
            }
        }
        assert!((area - 15.0).abs() < 1e-3, "cap area {area}");
    }

    #[test]
    fn concave_polygon_is_triangulated_completely() {
        // An L shape: area 3.
        let l = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        let t = triangulate(std::slice::from_ref(&l));
        assert_eq!(t.len(), 4 * 3);
        let area: f32 = t.as_chunks::<3>().0.iter().map(|c| {
            let [a, b, d] = [c[0], c[1], c[2]].map(|i| l[i as usize]);
            cross2(sub(b, a), sub(d, a)) * 0.5
        }).sum();
        assert!((area - 3.0).abs() < 1e-5);
    }

    #[test]
    fn nothing_closed_is_an_error() {
        assert!(extrude(&[], &params(1.0, 0.0, 1)).is_err());
    }
}
