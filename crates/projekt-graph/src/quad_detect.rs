//! Proposes the four sided shapes of a photo (windows, doors, panels), for the mapping surfaces.
//! Pure image processing, without any model: what it finds are proposals, for a person to sort. A
//! busy facade (bricks, ironwork, reflections, shadows) gives wrong ones and hides right ones.
//!
//! 1. The photo is reduced, then cut in regions in several ways: by level, by difference with the
//!    light around, and by closed outlines.
//! 2. The convex hull of each region is reduced to four sides, when it is close to such a shape.
//! 3. Each side is fitted again on the strongest edge near it. A side without a straight edge along
//!    most of its length rules the shape out.
//! 4. Shapes found several times, and the panes of a window found whole, are merged.
//!
//! Positions are continuous, as in [`crate::structured_light`]: pixel (0, 0) covers 0..1.

use crate::structured_light::GrayFrame;

/// Most shapes given.
pub const MAX_QUADS: usize = 128;
/// Longest side of the reduced photo.
const WORK_SIDE: usize = 960;
/// Edges sampled along a side.
const SAMPLES: usize = 32;
/// Part of its best four sided outline a region must fill.
const MIN_FILL: f64 = 0.9;

type Point = [f64; 2];

/// A shape found in the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoundQuad {
    /// Top left, top right, bottom right, bottom left, in pixels of the photo.
    pub corners: [Point; 4],
    /// 0 to 1: how straight and marked its sides are.
    pub score: f64,
}

/// What is accepted, from the sensitivity.
struct Limits {
    /// Smallest step of a side, in gray levels.
    contrast: f64,
    /// Part of each side that must follow an edge.
    support: f64,
    /// Smallest side, in reduced pixels.
    side: f64,
}

/// Four sided shapes of a photo, in reading order. `sensitivity` goes from 0 (only the obvious
/// ones) to 1 (many wrong ones). Gives nothing for an unusable image, or once `cancelled`.
pub fn detect_quads(image: GrayFrame<'_>, sensitivity: f64, cancelled: &dyn Fn() -> bool) -> Vec<FoundQuad> {
    let (w, h) = (image.width, image.height);
    if w < 16 || h < 16 || w.checked_mul(h) != Some(image.pixels.len()) {
        return Vec::new();
    }
    let s = if sensitivity.is_finite() { sensitivity.clamp(0.0, 1.0) } else { 0.5 };
    let factor = w.max(h).div_ceil(WORK_SIDE);
    let work = Plane::reduced(&image, factor).blurred();
    let limits = Limits {
        contrast: 30.0 - 24.0 * s,
        support: 0.92 - 0.3 * s,
        side: (0.07 - 0.052 * s) * work.w.max(work.h) as f64,
    };

    let mut candidates: Vec<[Point; 4]> = Vec::new();
    for mask in masks(&work, &limits) {
        if cancelled() {
            return Vec::new();
        }
        for hull in region_hulls(&mask, work.w, work.h, limits.side) {
            let Some(quad) = reduce_to_quad(hull) else { continue };
            let known = |c: &[Point; 4]| c.iter().zip(&quad).all(|(a, b)| distance(*a, *b) < 1.5);
            if plausible(&quad, &work, limits.side) && !candidates.iter().any(known) {
                candidates.push(quad);
            }
        }
    }

    let mut found: Vec<FoundQuad> = Vec::new();
    for quad in candidates {
        if cancelled() {
            return Vec::new();
        }
        // The regions between outlines stop before them: the edge is up to a few pixels away.
        let Some((quad, score)) = refine(&work, quad, 5.0, 1.0, &limits) else { continue };
        if plausible(&quad, &work, limits.side) {
            found.push(FoundQuad { corners: quad, score });
        }
    }
    let mut found = merged(found);

    if factor > 1 && !found.is_empty() {
        let full = Plane::reduced(&image, 1).blurred();
        let scale = factor as f64;
        for f in &mut found {
            f.corners = f.corners.map(|p| p.map(|c| c * scale));
            let near = Limits { contrast: limits.contrast * 0.5, support: limits.support * 0.8, side: 0.0 };
            if let Some((corners, _)) = refine(&full, f.corners, 1.5 * scale + 1.0, 0.5 * scale, &near) {
                f.corners = corners;
            }
        }
    }
    reading_order(&mut found);
    found
}

// ---- images ----------------------------------------------------------------------------------

struct Plane {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Plane {
    /// Mean of the squares of `factor` pixels.
    fn reduced(image: &GrayFrame<'_>, factor: usize) -> Self {
        let (w, h) = (image.width / factor, image.height / factor);
        let mut v = vec![0.0f32; w * h];
        for y in 0..h * factor {
            let row = &image.pixels[y * image.width..][..w * factor];
            let out = &mut v[y / factor * w..][..w];
            for (o, square) in out.iter_mut().zip(row.chunks_exact(factor)) {
                *o += square.iter().map(|p| f32::from(*p)).sum::<f32>();
            }
        }
        let area = (factor * factor) as f32;
        v.iter_mut().for_each(|p| *p /= area);
        Self { w, h, v }
    }

    /// Smoothed by a pixel or so, against the noise.
    fn blurred(mut self) -> Self {
        let (w, h) = (self.w, self.h);
        let mut line = Vec::new();
        for _ in 0..2 {
            for row in self.v.chunks_exact_mut(w) {
                line.clear();
                line.extend_from_slice(row);
                for x in 0..w {
                    row[x] = (line[x.saturating_sub(1)] + 2.0 * line[x] + line[(x + 1).min(w - 1)]) / 4.0;
                }
            }
            let source = self.v.clone();
            for y in 0..h {
                let (up, down) = (y.saturating_sub(1) * w, (y + 1).min(h - 1) * w);
                for x in 0..w {
                    self.v[y * w + x] = (source[up + x] + 2.0 * source[y * w + x] + source[down + x]) / 4.0;
                }
            }
        }
        self
    }

    /// Level at a continuous position, the border being extended.
    fn at(&self, [x, y]: Point) -> f64 {
        let (x, y) = ((x - 0.5).clamp(0.0, (self.w - 1) as f64), (y - 0.5).clamp(0.0, (self.h - 1) as f64));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let v = |x: usize, y: usize| f64::from(self.v[y * self.w + x]);
        (v(x0, y0) * (1.0 - fx) + v(x1, y0) * fx) * (1.0 - fy) + (v(x0, y1) * (1.0 - fx) + v(x1, y1) * fx) * fy
    }

    /// Mean over the square of `2 * radius + 1` pixels around each pixel, cut by the border.
    fn local_mean(&self, radius: usize) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut sums = vec![0.0f64; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0.0;
            for x in 0..w {
                row += f64::from(self.v[y * w + x]);
                sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
            }
        }
        let mut mean = Vec::with_capacity(w * h);
        for y in 0..h {
            let (top, bottom) = (y.saturating_sub(radius), (y + radius + 1).min(h));
            for x in 0..w {
                let (left, right) = (x.saturating_sub(radius), (x + radius + 1).min(w));
                let sum = sums[bottom * (w + 1) + right] - sums[top * (w + 1) + right] - sums[bottom * (w + 1) + left] + sums[top * (w + 1) + left];
                mean.push((sum / ((bottom - top) * (right - left)) as f64) as f32);
            }
        }
        mean
    }

    /// Largest difference across each pixel.
    fn edges(&self) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut out = vec![0.0; w * h];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                out[i] = (self.v[i + 1] - self.v[i - 1]).hypot(self.v[i + w] - self.v[i - w]);
            }
        }
        out
    }
}

/// The ways to cut the photo in regions.
fn masks(plane: &Plane, limits: &Limits) -> impl Iterator<Item = Vec<bool>> {
    const LEVELS: usize = 9;
    let mut sorted = plane.v.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    let part = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let (low, high) = (part(0.02), part(0.98));
    let edges = plane.edges();
    let contrast = limits.contrast as f32;
    let mean = plane.local_mean(plane.w.max(plane.h) / 10);
    let v = &plane.v;
    let mut all: Vec<Vec<bool>> = Vec::new();
    if high - low >= contrast {
        for k in 1..=LEVELS {
            let level = low + (high - low) * k as f32 / (LEVELS + 1) as f32;
            all.push(v.iter().map(|p| *p < level).collect());
            all.push(v.iter().map(|p| *p >= level).collect());
        }
    }
    for step in [0.4 * contrast, 1.2 * contrast] {
        all.push(v.iter().zip(&mean).map(|(p, m)| *p < m - step).collect());
        all.push(v.iter().zip(&mean).map(|(p, m)| *p > m + step).collect());
        all.push(edges.iter().map(|e| *e < step).collect());
    }
    all.into_iter()
}

// ---- regions ---------------------------------------------------------------------------------

/// Convex hulls of the connected regions of a mask that are large enough.
fn region_hulls(mask: &[bool], w: usize, h: usize, min_side: f64) -> Vec<Vec<Point>> {
    struct Run {
        y: usize,
        from: usize,
        to: usize,
    }
    fn root(parents: &mut [usize], mut i: usize) -> usize {
        while parents[i] != i {
            parents[i] = parents[parents[i]];
            i = parents[i];
        }
        i
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut parents: Vec<usize> = Vec::new();
    let mut above = 0..0;
    for y in 0..h {
        let row = &mask[y * w..][..w];
        let start = runs.len();
        let mut near = above.start;
        let mut x = 0;
        while x < w {
            if !row[x] {
                x += 1;
                continue;
            }
            let from = x;
            while x < w && row[x] {
                x += 1;
            }
            let own = runs.len();
            parents.push(own);
            runs.push(Run { y, from, to: x });
            while near < above.end && runs[near].to <= from {
                near += 1;
            }
            let mut k = near;
            while k < above.end && runs[k].from < x {
                let (a, b) = (root(&mut parents, k), root(&mut parents, own));
                parents[a.max(b)] = a.min(b);
                k += 1;
            }
        }
        above = start..runs.len();
    }
    // Box and list of the runs of each region.
    let mut boxes = vec![[usize::MAX, usize::MAX, 0, 0]; runs.len()];
    for (i, run) in runs.iter().enumerate() {
        let b = &mut boxes[root(&mut parents, i)];
        *b = [b[0].min(run.from), b[1].min(run.y), b[2].max(run.to), b[3].max(run.y + 1)];
    }
    let mut points: std::collections::BTreeMap<usize, Vec<Point>> = std::collections::BTreeMap::new();
    for (i, run) in runs.iter().enumerate() {
        let r = root(&mut parents, i);
        let [x0, y0, x1, y1] = boxes[r];
        if ((x1 - x0) as f64) < 0.7 * min_side || ((y1 - y0) as f64) < 0.7 * min_side {
            continue;
        }
        let (from, to, y) = (run.from as f64, run.to as f64, run.y as f64);
        points.entry(r).or_default().extend([[from, y], [from, y + 1.0], [to, y], [to, y + 1.0]]);
    }
    points.into_values().map(convex_hull).filter(|p| p.len() >= 4).collect()
}

/// Clockwise on the screen (y down).
fn convex_hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    let mut hull: Vec<Point> = Vec::new();
    for pass in 0..2 {
        let floor = hull.len() + 1;
        let mut add = |p: Point| {
            while hull.len() > floor && turn(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        };
        if pass == 0 { points.iter().copied().for_each(&mut add) } else { points.iter().rev().copied().for_each(&mut add) }
        hull.pop();
    }
    hull
}

/// Removes the sides of a convex outline, the least useful first, until four are left. `None` if
/// the outline is not close to a shape with four sides.
fn reduce_to_quad(mut p: Vec<Point>) -> Option<[Point; 4]> {
    let area = area(&p);
    while p.len() > 4 {
        let n = p.len();
        let mut best: Option<(f64, usize, Point)> = None;
        for i in 0..n {
            let (before, a, b, after) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
            // The two neighbours of the side must meet beyond it.
            let Some(meet) = intersection(before, a, after, b) else { continue };
            let ahead = |from: Point, to: Point| (meet[0] - to[0]) * (to[0] - from[0]) + (meet[1] - to[1]) * (to[1] - from[1]) >= 0.0;
            if !ahead(before, a) || !ahead(after, b) {
                continue;
            }
            let added = turn(a, meet, b).abs() / 2.0;
            if best.is_none_or(|(least, _, _)| added < least) {
                best = Some((added, i, meet));
            }
        }
        let (_, i, meet) = best?;
        p[i] = meet;
        p.remove((i + 1) % n);
    }
    let quad: [Point; 4] = p.try_into().ok()?;
    (area >= MIN_FILL * self::area(&quad)).then(|| ordered(quad))
}

/// Right size, inside the photo, and what a rectangle can look like from the side.
fn plausible(quad: &[Point; 4], plane: &Plane, min_side: f64) -> bool {
    let inside = |p: &Point| p[0] >= 1.5 && p[1] >= 1.5 && p[0] <= plane.w as f64 - 1.5 && p[1] <= plane.h as f64 - 1.5;
    let sides: [f64; 4] = std::array::from_fn(|i| distance(quad[i], quad[(i + 1) % 4]));
    let shortest = sides.iter().copied().fold(f64::INFINITY, f64::min);
    let longest = sides.iter().copied().fold(0.0, f64::max);
    let square_enough = (0..4).all(|i| {
        let (a, b, c) = (quad[(i + 3) % 4], quad[i], quad[(i + 1) % 4]);
        let cosine = ((a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1])) / (distance(a, b) * distance(c, b));
        turn(a, b, c) > 0.0 && cosine.abs() < 0.65
    });
    let alike = |a: f64, b: f64| a.min(b) >= 0.4 * a.max(b);
    quad.iter().all(inside)
        && shortest >= min_side
        && longest <= 12.0 * shortest
        && square_enough
        && alike(sides[0], sides[2])
        && alike(sides[1], sides[3])
        && area(quad) <= 0.9 * (plane.w * plane.h) as f64
}

// ---- sides -----------------------------------------------------------------------------------

/// Moves each side to the strongest straight edge within `reach` pixels, and gives the score.
/// `tolerance`: distance of an edge to the side it belongs to.
fn refine(plane: &Plane, quad: [Point; 4], reach: f64, tolerance: f64, limits: &Limits) -> Option<([Point; 4], f64)> {
    let mut sides = [([0.0; 2], [0.0; 2]); 4];
    let (mut support, mut contrast) = (0.0, f64::INFINITY);
    for (i, side) in sides.iter_mut().enumerate() {
        let found = refine_side(plane, quad[i], quad[(i + 1) % 4], reach, tolerance, limits)?;
        *side = found.0;
        support += found.1 / 4.0;
        contrast = contrast.min(found.2);
    }
    let mut corners = quad;
    for (i, corner) in corners.iter_mut().enumerate() {
        let (before, own) = (sides[(i + 3) % 4], sides[i]);
        let meet = intersection(before.0, before.1, own.0, own.1)?;
        if distance(meet, *corner) > 2.5 * reach {
            return None;
        }
        *corner = meet;
    }
    Some((corners, support * contrast / (contrast + 15.0)))
}

type Side = ((Point, Point), f64, f64);

/// Line of the edge followed by a side, part of the side that follows it, and its contrast.
fn refine_side(plane: &Plane, a: Point, b: Point, reach: f64, tolerance: f64, limits: &Limits) -> Option<Side> {
    const STEP: f64 = 0.5;
    let length = distance(a, b);
    if length < 4.0 {
        return None;
    }
    let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
    let across = [-along[1], along[0]];
    let steps = (reach / STEP).ceil() as i64;
    let mut best: Option<Side> = None;
    let mut profile = Vec::new();
    // Offsets of the edges from dark to light, then from light to dark.
    let mut edges: [Vec<[f64; 3]>; 2] = Default::default();
    for k in 0..SAMPLES {
        let s = length * (0.08 + 0.84 * k as f64 / (SAMPLES - 1) as f64);
        let level = |t: f64| plane.at([a[0] + along[0] * s + across[0] * t, a[1] + along[1] * s + across[1] * t]);
        profile.clear();
        profile.extend((-steps - 1..=steps + 1).map(|n| {
            let t = n as f64 * STEP;
            level(t + 1.0) - level(t - 1.0)
        }));
        for (sign, list) in [1.0, -1.0].into_iter().zip(&mut edges) {
            let strongest = (1..profile.len() - 1).max_by(|i, j| (sign * profile[*i]).total_cmp(&(sign * profile[*j])));
            let Some(i) = strongest.filter(|i| sign * profile[*i] >= limits.contrast) else { continue };
            // Top of the parabola through the three values.
            let (p, q, r) = (sign * profile[i - 1], sign * profile[i], sign * profile[i + 1]);
            let bend = p - 2.0 * q + r;
            let shift = if bend < -1e-9 { (0.5 * (p - r) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            list.push([s, (i as f64 - 1.0 - steps as f64 + shift) * STEP, q]);
        }
    }
    for list in &edges {
        let near = |line: [f64; 2]| list.iter().filter(move |e| (e[1] - line[0] - line[1] * e[0]).abs() <= tolerance);
        let mut most: Option<(usize, [f64; 2])> = None;
        for (i, p) in list.iter().enumerate() {
            for q in list[i + 1..].iter().filter(|q| q[0] - p[0] >= length / 3.0) {
                let slope = (q[1] - p[1]) / (q[0] - p[0]);
                let line = [p[1] - slope * p[0], slope];
                let count = near(line).count();
                if most.is_none_or(|(n, _)| count > n) {
                    most = Some((count, line));
                }
            }
        }
        let Some((_, mut line)) = most else { continue };
        for _ in 0..2 {
            let kept: Vec<_> = near(line).collect();
            let n = kept.len() as f64;
            let (ms, mt) = kept.iter().fold((0.0, 0.0), |m, e| (m.0 + e[0] / n, m.1 + e[1] / n));
            let (ss, st) = kept.iter().fold((0.0, 0.0), |v, e| (v.0 + (e[0] - ms).powi(2), v.1 + (e[0] - ms) * (e[1] - mt)));
            if ss > 1e-9 {
                line = [mt - st / ss * ms, st / ss];
            }
        }
        let mut strengths: Vec<f64> = near(line).map(|e| e[2]).collect();
        let support = strengths.len() as f64 / SAMPLES as f64;
        if support < limits.support {
            continue;
        }
        strengths.sort_unstable_by(f64::total_cmp);
        let contrast = strengths[strengths.len() / 2];
        if best.as_ref().is_none_or(|b| support * contrast > b.1 * b.2) {
            let at = |s: f64| {
                let t = line[0] + line[1] * s;
                [a[0] + along[0] * s + across[0] * t, a[1] + along[1] * s + across[1] * t]
            };
            best = Some(((at(0.0), at(length)), support, contrast));
        }
    }
    best
}

// ---- merging ---------------------------------------------------------------------------------

/// Keeps one shape for each thing of the photo.
fn merged(mut found: Vec<FoundQuad>) -> Vec<FoundQuad> {
    // At equal quality, the larger one: the frame of a window rather than its glass.
    let rank = |f: &FoundQuad| f.score * area(&f.corners).powf(0.15);
    found.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
    let mut kept: Vec<FoundQuad> = Vec::new();
    for f in found {
        let own = area(&f.corners);
        let clash = kept.iter().any(|k| {
            let other = area(&k.corners);
            let (small, large) = (own.min(other), own.max(other));
            let shared = overlap_area(&f.corners, &k.corners) / small;
            // One inside the other are two things, unless they are about the same size.
            if shared > 0.9 { small > 0.5 * large } else { shared > 0.25 }
        });
        if !clash {
            kept.push(f);
        }
    }
    let inside = |c: &FoundQuad, p: &FoundQuad| area(&c.corners) < area(&p.corners) && overlap_area(&c.corners, &p.corners) > 0.9 * area(&c.corners);
    let panes: Vec<bool> = kept
        .iter()
        .map(|c| {
            kept.iter().filter(|p| inside(c, p)).any(|p| {
                let all: Vec<f64> = kept.iter().filter(|o| inside(o, p)).map(|o| area(&o.corners)).collect();
                all.len() >= 2 && all.iter().sum::<f64>() > 0.55 * area(&p.corners)
            })
        })
        .collect();
    let mut panes = panes.into_iter();
    kept.retain(|_| !panes.next().unwrap_or(false));
    kept.truncate(MAX_QUADS);
    kept
}

/// Rows from top to bottom, each from left to right.
fn reading_order(found: &mut Vec<FoundQuad>) {
    let center = |f: &FoundQuad, k: usize| f.corners.iter().map(|c| c[k]).sum::<f64>() / 4.0;
    found.sort_by(|a, b| center(a, 1).total_cmp(&center(b, 1)));
    let mut rest = std::mem::take(found);
    while !rest.is_empty() {
        let first = &rest[0];
        let limit = center(first, 1) + 0.4 * (first.corners[3][1] - first.corners[0][1]).abs();
        let count = rest.iter().take_while(|f| center(f, 1) <= limit).count().max(1);
        let mut row: Vec<FoundQuad> = rest.drain(..count).collect();
        row.sort_by(|a, b| center(a, 0).total_cmp(&center(b, 0)));
        found.extend(row);
    }
}

// ---- geometry --------------------------------------------------------------------------------

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Positive when a, b, c turn clockwise on the screen (y down).
fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
}

fn area(p: &[Point]) -> f64 {
    (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum::<f64>().abs() / 2.0
}

/// Meeting point of the lines (a, b) and (c, d).
fn intersection(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let cross = u[0] * v[1] - u[1] * v[0];
    if cross.abs() < 1e-9 * (u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-9) {
        return None;
    }
    let t = ((c[0] - a[0]) * v[1] - (c[1] - a[1]) * v[0]) / cross;
    Some([a[0] + t * u[0], a[1] + t * u[1]])
}

/// The same corners, clockwise on the screen from the top left one.
pub fn ordered(mut quad: [Point; 4]) -> [Point; 4] {
    let center = [0, 1].map(|k| quad.iter().map(|p| p[k]).sum::<f64>() / 4.0);
    quad.sort_by(|a, b| {
        let angle = |p: &Point| (p[1] - center[1]).atan2(p[0] - center[0]);
        angle(a).total_cmp(&angle(b))
    });
    let first = (0..4).min_by(|i, j| (quad[*i][0] + quad[*i][1]).total_cmp(&(quad[*j][0] + quad[*j][1]))).unwrap_or(0);
    quad.rotate_left(first);
    quad
}

/// Area shared by two convex shapes with four corners, in the order of [`ordered`].
pub fn overlap_area(a: &[Point; 4], b: &[Point; 4]) -> f64 {
    let mut shape = a.to_vec();
    for i in 0..4 {
        let (from, to) = (b[i], b[(i + 1) % 4]);
        let source = std::mem::take(&mut shape);
        for (k, p) in source.iter().enumerate() {
            let next = source[(k + 1) % source.len()];
            let (here, there) = (turn(from, to, *p) >= 0.0, turn(from, to, next) >= 0.0);
            if here {
                shape.push(*p);
            }
            if here != there
                && let Some(cut) = intersection(from, to, *p, next)
            {
                shape.push(cut);
            }
        }
    }
    area(&shape)
}

/// How alike two shapes are: shared area over the area of both (0 to 1).
pub fn likeness(a: &[Point; 4], b: &[Point; 4]) -> f64 {
    let shared = overlap_area(a, b);
    let both = area(a) + area(b) - shared;
    if both > 0.0 { shared / both } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [usize; 2] = [640, 480];

    fn inside(q: &[Point], p: Point) -> bool {
        (0..q.len()).all(|i| turn(q[i], q[(i + 1) % q.len()], p) >= 0.0)
    }

    /// Wall with shapes (outline and level) over it, a light that falls off, and some noise.
    fn picture(size: [usize; 2], shapes: &[(Vec<Point>, f64)], noise: f64) -> Vec<u8> {
        let mut random = 12345u64;
        let mut pixels = Vec::with_capacity(size[0] * size[1]);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let mut sum = 0.0;
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let p = [x as f64 + dx, y as f64 + dy];
                    sum += shapes.iter().rev().find(|(q, _)| inside(q, p)).map_or(170.0, |(_, v)| *v) / 4.0;
                }
                let light = 1.0 - 0.35 * x as f64 / size[0] as f64;
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let jitter = ((random >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 2.0 * noise;
                pixels.push((sum * light + jitter).clamp(0.0, 255.0) as u8);
            }
        }
        pixels
    }

    fn detect(size: [usize; 2], pixels: &[u8], sensitivity: f64) -> Vec<FoundQuad> {
        detect_quads(GrayFrame { width: size[0], height: size[1], pixels }, sensitivity, &|| false)
    }

    fn worst(found: &FoundQuad, truth: &[Point]) -> f64 {
        found.corners.iter().zip(truth).map(|(a, b)| distance(*a, *b)).fold(0.0, f64::max)
    }

    fn windows() -> Vec<(Vec<Point>, f64)> {
        vec![
            (vec![[80.0, 70.0], [170.0, 78.0], [172.0, 200.0], [78.0, 205.0]], 25.0),
            (vec![[260.0, 82.0], [345.0, 90.0], [344.0, 196.0], [262.0, 201.0]], 40.0),
            // A light panel, darker than the wall on the lit side of the picture.
            (vec![[430.0, 100.0], [560.0, 112.0], [555.0, 180.0], [431.0, 184.0]], 235.0),
            (vec![[250.0, 290.0], [350.0, 292.0], [352.0, 440.0], [248.0, 442.0]], 90.0),
        ]
    }

    #[test]
    fn windows_doors_and_panels_are_found_in_reading_order() {
        let shapes = windows();
        let found = detect(SIZE, &picture(SIZE, &shapes, 6.0), 0.5);
        assert_eq!(found.len(), 4, "{found:?}");
        for (f, (truth, _)) in found.iter().zip(&shapes) {
            assert!(worst(f, truth) < 0.6, "{} {f:?}", worst(f, truth));
        }
    }

    #[test]
    fn a_large_photo_is_read_to_the_pixel() {
        let size = [2400, 1800];
        let shapes: Vec<_> = windows().into_iter().map(|(q, v)| (q.iter().map(|p| p.map(|c| c * 3.75)).collect::<Vec<_>>(), v)).collect();
        let found = detect(size, &picture(size, &shapes, 6.0), 0.5);
        assert_eq!(found.len(), 4);
        for (f, (truth, _)) in found.iter().zip(&shapes) {
            assert!(worst(f, truth) < 1.0, "{}", worst(f, truth));
        }
    }

    #[test]
    fn a_window_with_panes_is_one_shape() {
        let mut shapes = vec![(vec![[200.0, 100.0], [400.0, 100.0], [400.0, 340.0], [200.0, 340.0]], 240.0)];
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (x, y) = (210.0 + 95.0 * f64::from(i), 110.0 + 115.0 * f64::from(j));
            shapes.push((vec![[x, y], [x + 85.0, y], [x + 85.0, y + 105.0], [x, y + 105.0]], 20.0));
        }
        let found = detect(SIZE, &picture(SIZE, &shapes, 3.0), 0.5);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(worst(&found[0], &shapes[0].0) < 0.6);
    }

    #[test]
    fn other_shapes_and_noise_are_not_proposed() {
        let circle = |n: usize| (0..n).map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [200.0 + 70.0 * c, 200.0 + 70.0 * s]).collect::<Vec<_>>();
        let triangle = vec![[450.0, 100.0], [540.0, 260.0], [380.0, 260.0]];
        let found = detect(SIZE, &picture(SIZE, &[(circle(48), 30.0), (triangle, 30.0)], 4.0), 0.5);
        assert_eq!(found, []);
        assert_eq!(detect(SIZE, &picture(SIZE, &[], 25.0), 1.0), []);
        assert_eq!(detect(SIZE, &[90; 640 * 480], 1.0), []);
    }

    #[test]
    fn the_sensitivity_gives_faint_and_small_shapes() {
        let faint = (vec![[80.0, 80.0], [200.0, 80.0], [200.0, 200.0], [80.0, 200.0]], 150.0);
        let small = (vec![[400.0, 300.0], [420.0, 300.0], [420.0, 324.0], [400.0, 324.0]], 20.0);
        let pixels = picture(SIZE, &[faint, small], 2.0);
        assert_eq!(detect(SIZE, &pixels, 0.0), []);
        assert_eq!(detect(SIZE, &pixels, 0.9).len(), 2);
    }

    #[test]
    fn unusable_images_and_cancelling_give_nothing() {
        assert_eq!(detect([640, 480], &[0; 12], 0.5), []);
        assert_eq!(detect([2, 2], &[0; 4], f64::NAN), []);
        let pixels = picture(SIZE, &windows(), 0.0);
        assert_eq!(detect_quads(GrayFrame { width: 640, height: 480, pixels: &pixels }, 0.5, &|| true), []);
    }

    #[test]
    fn shapes_are_compared_by_their_common_area() {
        let a = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let b = a.map(|p| [p[0] + 5.0, p[1]]);
        assert!((overlap_area(&a, &b) - 50.0).abs() < 1e-9 && (likeness(&a, &b) - 1.0 / 3.0).abs() < 1e-9);
        assert!(overlap_area(&a, &a.map(|p| [p[0] + 50.0, p[1]])).abs() < 1e-9);
        assert_eq!(ordered([a[2], a[0], a[3], a[1]]), a);
    }
}
