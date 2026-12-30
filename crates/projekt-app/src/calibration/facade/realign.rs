//! The projector moved: the surfaces already on the wall are found again on the photo of the
//! measurement made before, then carried to the photo of the new one.
//!
//! From the same place, both photos show the wall at the same pixels. If the phone moved too, four
//! points of the facade seen on both photos give the change, for a flat facade.

use projekt_graph::structured_light::{CameraMap, ProjectorMap};
use projekt_graph::surfaces::{Homography, Surface};

use super::convert::{Figure, Frame, Point};

/// Cells of the projector looked at around a point, on each side.
const REACH: i64 = 5;
/// Largest distance accepted between the measured places and the plane through them, in pixels of
/// the photo.
const MAX_ERROR: f64 = 2.0;

/// A surface found again on the new photo.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    pub id: u32,
    pub name: String,
    pub figure: Figure,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Realigned {
    pub moved: Vec<Moved>,
    /// Names of the surfaces the old measurement did not see whole.
    pub lost: Vec<String>,
}

/// Not immediate: to be called from a thread. `between`: from the old photo to the new one.
pub fn realign(old: &CameraMap, frame: Frame, surfaces: &[Surface], between: Option<Homography>) -> Realigned {
    let inverse = old.inverse();
    let mut out = Realigned::default();
    for surface in surfaces {
        let points: Vec<Point> = surface.points.iter().map(|p| frame.to_projector(*p)).collect();
        let seen: Option<Vec<Point>> = points.iter().map(|p| on_photo(&inverse, *p, &points)).collect();
        let carried = seen.and_then(|seen| match &between {
            None => Some(seen),
            Some(m) => seen.into_iter().map(|p| through(m, p)).collect(),
        });
        match carried {
            Some(points) => out.moved.push(Moved { id: surface.id, name: surface.name.clone(), figure: Figure::like(surface, points) }),
            None => out.lost.push(surface.name.clone()),
        }
    }
    out
}

/// Place of the photo lit by a pixel of the projector. The corner of a dark window is on the edge
/// of what was measured: it is read from the cells around it, else from those of all the shape.
fn on_photo(inverse: &ProjectorMap, p: Point, shape: &[Point]) -> Option<Point> {
    let cell = f64::from(inverse.cell);
    let own = p.map(|c| (c / cell).floor() as i64);
    let limits = [inverse.columns as f64 * cell, inverse.rows as f64 * cell];
    if (0..2).any(|k| !(-0.5..=limits[k] + 0.5).contains(&p[k])) {
        return None;
    }
    let pairs = |low: [i64; 2], high: [i64; 2]| {
        let step = [0, 1].map(|k| ((high[k] - low[k]) / 40 + 1) as usize);
        let mut pairs = Vec::new();
        for j in (low[1].max(0)..=high[1].min(inverse.rows as i64 - 1)).step_by(step[1]) {
            for i in (low[0].max(0)..=high[0].min(inverse.columns as i64 - 1)).step_by(step[0]) {
                if let Some(seen) = inverse.get(i as usize, j as usize) {
                    pairs.push(([(i as f64 + 0.5) * cell, (j as f64 + 0.5) * cell], seen.map(f64::from)));
                }
            }
        }
        pairs
    };
    let distance = |a: Point, b: Point| (a[0] - b[0]).hypot(a[1] - b[1]);
    let near = pairs(own.map(|c| c - REACH), own.map(|c| c + REACH));
    if near.len() >= 20
        && near.iter().any(|(a, _)| distance(*a, p) <= 2.0 * cell)
        && let Some(found) = fit(&near).filter(|m| error(m, &near) <= MAX_ERROR).and_then(|m| through(&m, p))
    {
        return Some(found);
    }
    let bound = |k: usize, pick: fn(f64, f64) -> f64, start: f64| shape.iter().map(|q| q[k]).fold(start, pick);
    let low = [0, 1].map(|k| bound(k, f64::min, f64::INFINITY));
    let high = [0, 1].map(|k| bound(k, f64::max, f64::NEG_INFINITY));
    let reach = 0.15 * distance(low, high);
    let all = pairs([0, 1].map(|k| ((low[k] - reach) / cell) as i64), [0, 1].map(|k| ((high[k] + reach) / cell) as i64));
    if all.len() < 20 || !all.iter().any(|(a, _)| distance(*a, p) <= reach) {
        return None;
    }
    fit(&all).filter(|m| error(m, &all) <= MAX_ERROR).and_then(|m| through(&m, p))
}

/// The change between two photos of a flat facade, from four points seen on both. `None` if three
/// of them are in line, or if they do not go together.
pub fn between(old: &[Point], new: &[Point]) -> Option<Homography> {
    if old.len() != 4 || new.len() != 4 {
        return None;
    }
    // The three point triangles must turn the same way on both photos, and have some area.
    let turn = |p: &[Point], [a, b, c]: [usize; 3]| (p[b][0] - p[a][0]) * (p[c][1] - p[a][1]) - (p[b][1] - p[a][1]) * (p[c][0] - p[a][0]);
    let extent = |p: &[Point]| p.iter().flat_map(|a| p.iter().map(move |b| (a[0] - b[0]).hypot(a[1] - b[1]))).fold(0.0, f64::max);
    let (wide, wide_new) = (extent(old), extent(new));
    for three in [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]] {
        let (a, b) = (turn(old, three), turn(new, three));
        if a.abs() < 0.01 * wide * wide || b.abs() < 0.01 * wide_new * wide_new || a.signum() != b.signum() {
            return None;
        }
    }
    let pairs: Vec<_> = old.iter().copied().zip(new.iter().copied()).collect();
    fit(&pairs).filter(|m| error(m, &pairs) < 0.5)
}

/// Applies a homography, `None` beyond its horizon.
fn through(m: &Homography, [x, y]: Point) -> Option<Point> {
    let [u, v, w] = [0, 1, 2].map(|r| m[r][0] * x + m[r][1] * y + m[r][2]);
    (w > 1e-9).then(|| [u / w, v / w])
}

/// Root mean square distance.
fn error(m: &Homography, pairs: &[(Point, Point)]) -> f64 {
    let sum: f64 = pairs.iter().map(|(a, b)| through(m, *a).map_or(f64::INFINITY, |p| (p[0] - b[0]).powi(2) + (p[1] - b[1]).powi(2))).sum();
    (sum / pairs.len().max(1) as f64).sqrt()
}

/// Homography closest to all the pairs (four at least), by least squares.
fn fit(pairs: &[(Point, Point)]) -> Option<Homography> {
    if pairs.len() < 4 {
        return None;
    }
    // Centred and scaled, for the accuracy.
    let scale = |side: fn(&(Point, Point)) -> Point| {
        let n = pairs.len() as f64;
        let c = [0, 1].map(|k| pairs.iter().map(|p| side(p)[k]).sum::<f64>() / n);
        let size = pairs.iter().map(|p| (side(p)[0] - c[0]).hypot(side(p)[1] - c[1])).sum::<f64>() / n;
        (size > 1e-9).then_some((c, size))
    };
    let ((ca, sa), (cb, sb)) = (scale(|p| p.0)?, scale(|p| p.1)?);
    let mut m = [[0.0f64; 9]; 8];
    for (a, b) in pairs {
        let [x, y] = [0, 1].map(|k| (a[k] - ca[k]) / sa);
        let [u, v] = [0, 1].map(|k| (b[k] - cb[k]) / sb);
        for row in [[x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u], [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v]] {
            for r in 0..8 {
                for c in 0..9 {
                    m[r][c] += row[r] * row[c];
                }
            }
        }
    }
    // Gauss-Jordan elimination.
    for k in 0..8 {
        let pivot = (k..8).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs()))?;
        m.swap(k, pivot);
        if m[k][k].abs() < 1e-12 * pairs.len() as f64 {
            return None;
        }
        let source = m[k];
        for (r, row) in m.iter_mut().enumerate() {
            let factor = if r == k { 0.0 } else { row[k] / source[k] };
            row.iter_mut().zip(source).for_each(|(v, s)| *v -= factor * s);
        }
    }
    let h: [f64; 8] = std::array::from_fn(|k| m[k][8] / m[k][k]);
    let rows = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], 1.0]];
    // Back to pixels on both sides.
    let rows = rows.map(|r| [r[0] / sa, r[1] / sa, r[2] - (r[0] * ca[0] + r[1] * ca[1]) / sa]);
    let last = rows[2];
    let line = |k: usize| [0, 1, 2].map(|c| rows[k][c] * sb + cb[k] * last[c]);
    let out = [line(0), line(1), last];
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_points_give_the_change_between_two_photos() {
        let truth: Homography = [[0.9, 0.08, 30.0], [-0.05, 1.05, 12.0], [1e-4, -5e-5, 1.0]];
        // In any order.
        let old = [[100.0, 90.0], [900.0, 650.0], [880.0, 60.0], [140.0, 700.0]];
        let new = old.map(|p| through(&truth, p).unwrap());
        let m = between(&old, &new).unwrap();
        for p in [[300.0, 200.0], [500.0, 500.0], [20.0, 700.0]] {
            let (a, b) = (through(&m, p).unwrap(), through(&truth, p).unwrap());
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        }
    }

    #[test]
    fn points_that_cannot_match_are_refused() {
        let old = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        assert!(between(&old, &[[0.0, 0.0], [50.0, 0.0], [100.0, 0.0], [0.0, 100.0]]).is_none());
        // Two points taken one for the other.
        assert!(between(&old, &[[0.0, 0.0], [100.0, 100.0], [100.0, 0.0], [0.0, 100.0]]).is_none());
        assert!(between(&old[..3], &old[..3]).is_none());
    }
}
