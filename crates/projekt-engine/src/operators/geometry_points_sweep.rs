//! `geometry.points_sweep`: a scan front travels through a point cloud, mesh vertices or
//! Gaussian splats (see [`crate::points`]) like a lidar acquisition: a point appears when the
//! front passes over it, stays for `persistence` seconds, then fades out over `fade` seconds
//! (alpha, or opacity of a splat). Hidden points are removed. The points just behind the front
//! are tinted with `head_color` and made more opaque.
//!
//! Every point has a coordinate in `[0, 1]` along the sweep: its place along an axis between
//! the bounds of the input (plane), its distance to the center relative to the farthest point
//! (sphere), or its angle around the axis through the center (rotating beam).
//!
//! With a `speed` (passes per second) the image only depends on the time: nothing is revealed
//! before the first pass. With a speed of 0 the front is where `position` says (by hand or by a
//! channel); the node then remembers when each part of the range was last swept, so that the
//! persistence applies there too. At its first computation, or when the time goes back, the
//! range from 0 to the position counts as just swept.
//!
//! The measurement noise offsets every point at random, renewed [`NOISE_RATE`] times per
//! second. The work is in the local space of the mesh.

use std::f32::consts::TAU;
use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, Vertex};
use crate::points::{self, PointStyle, parallel_map, point_hash, point_random};
use crate::{Context, Params, operator};

/// Values of the `shape` parameter (0 is the plane).
const SPHERE: i32 = 1;
const ROTATION: i32 = 2;
/// Value of the `loop_mode` parameter (0 is the loop).
const PING_PONG: i32 = 1;

/// Renewals of the measurement noise per second.
const NOISE_RATE: f32 = 30.0;
/// Resolution of the memory of the manual mode.
const BINS: usize = 4096;
/// Share of the missing alpha added to a point at the very front.
const HEAD_BOOST: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    shape: i32,
    axis: usize,
    center: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sweep {
    pub frame: Frame,
    /// Passes per second; 0 or less: manual position.
    pub speed: f32,
    pub position: f32,
    pub ping_pong: bool,
    pub persistence: f32,
    pub fade: f32,
    /// Width of the highlighted band, as a share of the range of the sweep.
    pub head_width: f32,
    /// Linear RGB of the highlight; the alpha is its strength.
    pub head_color: [f32; 4],
    pub noise: f32,
}

impl Sweep {
    pub(crate) fn from_params(p: &Params<'_>) -> Self {
        Self {
            frame: Frame { shape: p.int("shape"), axis: p.int("axis").clamp(0, 2) as usize, center: p.vec3("center") },
            speed: p.float("speed"),
            position: p.float("position").clamp(0.0, 1.0),
            ping_pong: p.int("loop_mode") == PING_PONG,
            persistence: p.float("persistence").max(0.0),
            fade: p.float("fade").max(0.0),
            head_width: p.float("head_width").max(0.0),
            head_color: p.color("head_color"),
            noise: p.float("noise").max(0.0),
        }
    }

    fn manual(&self) -> bool {
        self.speed <= 0.0
    }

    /// Strength of the highlight of a point the front left `behind` (share of the range) ago.
    fn highlight(&self, behind: f32) -> f32 {
        if self.head_width > 0.0 && behind <= self.head_width { 1.0 - behind / self.head_width } else { 0.0 }
    }

    /// Weight of a point swept `age` seconds ago.
    fn weight(&self, age: f32) -> f32 {
        if age <= self.persistence {
            1.0
        } else if self.fade > 0.0 {
            let t = ((age - self.persistence) / self.fade).clamp(0.0, 1.0);
            1.0 - t * t * (3.0 - 2.0 * t)
        } else {
            0.0
        }
    }

    /// Distance travelled by the front, in passes, since it last swept the coordinate `s` at
    /// the time `time`; `None` if it never did.
    fn passes_since(&self, s: f32, time: f32) -> Option<f32> {
        let travelled = f64::from(time) * f64::from(self.speed);
        let s = f64::from(s);
        if travelled.is_nan() || s.is_nan() || travelled < s {
            return None;
        }
        let since = if self.ping_pong {
            // Forward at `s`, backward at `2 - s`, every two passes.
            let w = travelled.rem_euclid(2.0);
            (w - s).rem_euclid(2.0).min((w - (2.0 - s)).rem_euclid(2.0))
        } else {
            (travelled - s).rem_euclid(1.0)
        };
        Some(since as f32)
    }

    /// (weight, highlight) of the coordinate `s`, with an automatic front.
    fn automatic(&self, s: f32, time: f32) -> (f32, f32) {
        let Some(passes) = self.passes_since(s, time) else { return (0.0, 0.0) };
        let h = self.highlight(passes);
        let weight = if h > 0.0 { 1.0 } else { self.weight(passes / self.speed) };
        (weight, h)
    }

    /// (weight, highlight) of the coordinate `s`, with a manual front remembered by `trail`.
    fn remembered(&self, s: f32, trail: &Trail) -> (f32, f32) {
        if s.is_nan() {
            return (0.0, 0.0);
        }
        let seen = trail.seen[bin(s)];
        if seen == f32::NEG_INFINITY {
            return (0.0, 0.0);
        }
        let mut behind = (trail.head - s) * trail.direction;
        if !self.ping_pong && behind < 0.0 {
            behind += 1.0;
        }
        let h = if behind >= 0.0 { self.highlight(behind) } else { 0.0 };
        let weight = if h > 0.0 { 1.0 } else { self.weight(trail.time - seen) };
        (weight, h)
    }
}

fn bin(s: f32) -> usize {
    (s.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize
}

/// Memory of a manual front.
#[derive(Debug, Clone)]
pub(crate) struct Trail {
    /// Time at which each part of the range was last swept.
    seen: Vec<f32>,
    head: f32,
    /// Direction of the last movement: 1 or -1.
    direction: f32,
    time: f32,
}

impl Trail {
    fn new(head: f32, time: f32) -> Self {
        let mut t = Self { seen: vec![f32::NEG_INFINITY; BINS], head, direction: 1.0, time };
        t.mark(0.0, head, time, time);
        t
    }

    /// The front moves to `head` at `time`. In a loop, a large jump backward is the wrap of a
    /// sawtooth: the front went on forward, through the end of the range.
    fn advance(&mut self, head: f32, time: f32, ping_pong: bool) {
        if time < self.time {
            *self = Self::new(head, time);
            return;
        }
        let delta = head - self.head;
        if !ping_pong && delta < -0.5 {
            let end = 1.0 - self.head;
            let middle = self.time + (time - self.time) * end / (end + head).max(f32::EPSILON);
            self.mark(self.head, 1.0, self.time, middle);
            self.mark(0.0, head, middle, time);
            self.direction = 1.0;
        } else {
            self.mark(self.head, head, self.time, time);
            if delta != 0.0 {
                self.direction = delta.signum();
            }
        }
        self.head = head;
        self.time = time;
    }

    /// Sweeps from `from` (at `start`) to `to` (at `end`).
    fn mark(&mut self, from: f32, to: f32, start: f32, end: f32) {
        let (a, b) = (bin(from), bin(to));
        let steps = a.abs_diff(b);
        for k in 0..=steps {
            let i = if b >= a { a + k } else { a - k };
            let t = if steps == 0 { 1.0 } else { k as f32 / steps as f32 };
            self.seen[i] = start + (end - start) * t;
        }
    }
}

/// Coordinate in `[0, 1]` of every point of `g` along the sweep (vertices, then splats).
pub(crate) fn coordinates(g: &Geometry, f: Frame) -> Vec<f32> {
    let c = f.center;
    let (b, d) = ((f.axis + 1) % 3, (f.axis + 2) % 3);
    let raw = move |p: [f32; 3]| match f.shape {
        SPHERE => ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt(),
        ROTATION => ((p[d] - c[d]).atan2(p[b] - c[b]) / TAU).rem_euclid(1.0),
        _ => p[f.axis],
    };
    let vertices: &[Vertex] = &g.mesh.vertices;
    let mut out = parallel_map(vertices, |_, v| raw(v.position));
    if let Some(s) = &g.splats {
        out.extend(parallel_map(&s.positions, |_, &p| raw(p)));
    }
    if f.shape == ROTATION {
        return out;
    }
    let (min, max) = out.iter().filter(|v| v.is_finite()).fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    // The sphere starts at its center, the plane at the lowest point.
    let low = if f.shape == SPHERE { 0.0 } else { min };
    let span = max - low;
    parallel_map(&out, |_, &v| if span > 0.0 { (v - low) / span } else { 0.0 })
}

/// The points of `g` revealed at `time`; `coords` are its [`coordinates`], `trail` the memory
/// of the manual front (unused with a speed).
pub(crate) fn sweep(g: &Geometry, s: &Sweep, coords: &[f32], trail: Option<&Trail>, time: f32) -> Geometry {
    let state = |i: usize| match trail {
        Some(t) if s.manual() => s.remembered(coords[i], t),
        _ => s.automatic(coords[i], time),
    };
    let noise_seed = point_hash(0x11DA, (time * NOISE_RATE).floor().max(0.0) as u64);
    let tint = [s.head_color[0], s.head_color[1], s.head_color[2]];
    let strength = s.head_color[3].clamp(0.0, 1.0);
    points::filter_style(
        g,
        |i, _| state(i).0,
        |i, p| {
            let h = state(i).1;
            let position = if s.noise > 0.0 {
                std::array::from_fn(|k| p[k] + (point_random(noise_seed, i as u64 * 3 + k as u64) * 2.0 - 1.0) * s.noise)
            } else {
                p
            };
            PointStyle { position, tint, amount: h * strength, boost: h * HEAD_BOOST }
        },
    )
}

#[derive(Default)]
struct PointsSweep {
    /// Coordinates of the last input: reused as long as neither it nor the frame changes.
    coords: Option<(Rc<Geometry>, Frame, Vec<f32>)>,
    trail: Option<(Frame, bool, Trail)>,
}

impl Producer for PointsSweep {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let s = Sweep::from_params(&ctx.params);
        if !self.coords.as_ref().is_some_and(|(g, f, _)| Rc::ptr_eq(g, input) && *f == s.frame) {
            self.coords = Some((input.clone(), s.frame, coordinates(input, s.frame)));
        }
        if s.manual() {
            match &mut self.trail {
                Some((f, p, t)) if *f == s.frame && *p == s.ping_pong => t.advance(s.position, ctx.time, s.ping_pong),
                _ => self.trail = Some((s.frame, s.ping_pong, Trail::new(s.position, ctx.time))),
            }
        } else {
            self.trail = None;
        }
        let coords = &self.coords.as_ref().expect("computed coordinates").2;
        Ok(sweep(input, &s, coords, self.trail.as_ref().map(|t| &t.2), ctx.time))
    }

    /// The front, the fading and the noise all follow the time.
    fn key(&self, ctx: &Context<'_>) -> u64 {
        ctx.time.to_bits() as u64
    }

    /// The sweep moves (and its trail follows it) on every frame.
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }
}

operator!("geometry.points_sweep", GeometryNode<PointsSweep>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Mesh;
    use crate::splats::SplatCloud;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// 101 points along Y, from 0 to 100.
    fn column() -> Geometry {
        let vertices = (0..=100).map(|i| Vertex { position: [0.0, i as f32, 0.0], ..Default::default() }).collect();
        Geometry::from_mesh(Mesh::points(vertices, None))
    }

    fn splat_column() -> Geometry {
        let mut s = SplatCloud::new(1);
        for i in 0..=100 {
            s.push([0.0, i as f32, 0.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[0.1; 9]);
        }
        Geometry::from_splats(s)
    }

    fn settings(shape: i32) -> Sweep {
        Sweep {
            frame: Frame { shape, axis: 1, center: [0.0; 3] },
            speed: 1.0,
            position: 0.0,
            ping_pong: false,
            persistence: 0.2,
            fade: 0.0,
            head_width: 0.0,
            head_color: [1.0, 0.0, 0.0, 1.0],
            noise: 0.0,
        }
    }

    fn run(g: &Geometry, s: &Sweep, time: f32) -> Geometry {
        sweep(g, s, &coordinates(g, s.frame), None, time)
    }

    fn heights(g: &Geometry) -> Vec<i32> {
        points::positions(g).iter().map(|p| p[1].round() as i32).collect()
    }

    fn range(g: &Geometry) -> (i32, i32, usize) {
        let h = heights(g);
        (h.iter().copied().min().unwrap_or(-1), h.iter().copied().max().unwrap_or(-1), h.len())
    }

    #[test]
    fn the_plane_reveals_points_then_removes_them() {
        for g in [column(), splat_column()] {
            let s = settings(0);
            assert_eq!(range(&run(&g, &s, 0.105)), (0, 10, 11), "nothing ahead of the front");
            assert_eq!(range(&run(&g, &s, 0.505)), (31, 50, 20), "older than the persistence: removed");
            // Second pass: the end of the previous one is still there.
            let h = heights(&run(&g, &s, 1.105));
            assert!(h.contains(&5) && h.contains(&95) && !h.contains(&50), "{h:?}");
        }
    }

    #[test]
    fn after_the_persistence_the_points_fade_with_their_alpha() {
        let s = Sweep { fade: 0.2, ..settings(0) };
        let out = run(&column(), &s, 0.505);
        assert_eq!(range(&out), (11, 50, 40));
        let alpha = |y: i32| out.mesh.color(heights(&out).iter().position(|&h| h == y).unwrap())[3];
        assert_eq!(alpha(40), 1.0);
        assert!(alpha(25) > 0.1 && alpha(25) < 0.9, "{}", alpha(25));
        assert!(alpha(15) < alpha(25));
        let splats = run(&splat_column(), &s, 0.505);
        let o = &splats.splats.as_ref().unwrap().opacities;
        assert!(o[0] < o[14] && o[o.len() - 1] == 0.8);
    }

    #[test]
    fn the_sphere_grows_from_its_center() {
        let mut s = settings(SPHERE);
        s.frame.center = [0.0, 50.0, 0.0];
        s.persistence = 10.0;
        let g = column();
        // Radius 0.205 of the farthest distance (50).
        assert_eq!(range(&run(&g, &s, 0.205)), (40, 60, 21));
        let splats = run(&splat_column(), &s, 0.205);
        assert_eq!(range(&splats), (40, 60, 21));
    }

    #[test]
    fn the_rotating_beam_reveals_by_angle() {
        // 360 points on a circle around Y.
        let vertices = (0..360)
            .map(|i| {
                let a = (i as f32 + 0.5).to_radians();
                Vertex { position: [a.sin(), 0.0, a.cos()], ..Default::default() }
            })
            .collect();
        let g = Geometry::from_mesh(Mesh::points(vertices, None));
        let mut s = settings(ROTATION);
        s.persistence = 0.1;
        assert_eq!(points::count(&run(&g, &s, 0.05)), 18);
        assert_eq!(points::count(&run(&g, &s, 0.5)), 36);
        // The beam turns around the axis: both clouds differ.
        assert_ne!(points::positions(&run(&g, &s, 0.3)), points::positions(&run(&g, &s, 0.8)));
    }

    #[test]
    fn ping_pong_comes_back() {
        let s = Sweep { ping_pong: true, persistence: 0.1, ..settings(0) };
        let g = column();
        assert_eq!(range(&run(&g, &s, 0.505)), (41, 50, 10));
        // On the way back, at 1.505 the front is at 0.495 and comes from above.
        assert_eq!(range(&run(&g, &s, 1.505)), (50, 59, 10));
        assert_eq!(range(&run(&g, &s, 2.505)), (41, 50, 10));
    }

    #[test]
    fn the_head_tints_and_brightens_the_points_near_the_front() {
        let s = Sweep { head_width: 0.1, persistence: 10.0, ..settings(0) };
        let g = points::fade(&column(), |_| 0.5);
        let out = run(&g, &s, 0.505);
        let (head, old) = (out.mesh.color(50), out.mesh.color(10));
        assert!(head[1] < 0.1 && head[0] == 1.0 && head[3] > 0.7, "{head:?}");
        assert_eq!(old, [1.0, 1.0, 1.0, 0.5]);
        let splats = run(&splat_column(), &s, 0.505);
        let cloud = splats.splats.as_ref().unwrap();
        assert!(cloud.is_consistent());
        assert!(cloud.linear_color(50)[1] < 0.05 && cloud.opacities[50] > 0.85);
        assert_eq!((cloud.opacities[10], cloud.rest_of(10)[0]), (0.8, 0.1));
    }

    #[test]
    fn a_manual_front_remembers_what_it_swept() {
        let s = Sweep { speed: 0.0, persistence: 1.0, ..settings(0) };
        let g = column();
        let coords = coordinates(&g, s.frame);
        let at = |t: &Trail| range(&sweep(&g, &s, &coords, Some(t), t.time));
        let mut trail = Trail::new(0.3, 0.0);
        assert_eq!(at(&trail), (0, 30, 31));
        trail.advance(0.6, 0.5, false);
        assert_eq!(at(&trail), (0, 60, 61));
        // Two seconds without moving: only the front is left.
        trail.advance(0.6, 2.5, false);
        assert_eq!(at(&trail), (60, 60, 1));
        // A sawtooth that wraps goes on forward, it does not sweep the whole range backward.
        trail.advance(0.9, 5.0, false);
        trail.advance(0.1, 5.5, false);
        let h = heights(&sweep(&g, &s, &coords, Some(&trail), trail.time));
        assert!(h.contains(&5) && h.contains(&95) && !h.contains(&50), "{h:?}");
        // Going back in time starts again.
        trail.advance(0.2, 1.0, false);
        assert_eq!(at(&trail), (0, 20, 21));
    }

    #[test]
    fn the_noise_is_bounded_deterministic_and_renewed() {
        let s = Sweep { noise: 0.1, persistence: 100.0, ..settings(0) };
        let g = column();
        let a = run(&g, &s, 2.0);
        assert_eq!(points::positions(&a), points::positions(&run(&g, &s, 2.0)));
        assert_ne!(points::positions(&a), points::positions(&run(&g, &s, 2.5)));
        assert!(a.mesh.vertices.iter().all(|v| v.position[0] != 0.0 && v.position[0].abs() <= 0.1));
    }

    #[test]
    fn the_node_follows_time_and_manual_position() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "geometry.sphere");
        let n = add_node(&mut g, "geometry.points_sweep");
        link(&mut g, source, n, "input");
        param(&mut g, n, "speed", ParamValue::Float(1.0));
        param(&mut g, n, "persistence", ParamValue::Float(10.0));
        e.evaluate(g.graph(), 0.25, &[n]).unwrap();
        let quarter = e.geometry(n).unwrap().vertex_count();
        e.evaluate(g.graph(), 0.75, &[n]).unwrap();
        assert!(e.geometry(n).unwrap().vertex_count() > quarter && quarter > 0);
        param(&mut g, n, "speed", ParamValue::Float(0.0));
        param(&mut g, n, "position", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        let all = e.geometry(source).unwrap().vertex_count();
        assert_eq!(e.geometry(n).unwrap().vertex_count(), all);
    }

    /// `cargo test --release -p projekt-engine --lib points_sweep::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million() {
        let vertices = (0..1_000_000).map(|i| Vertex { position: [point_random(1, i), point_random(2, i), 0.0], ..Default::default() }).collect();
        let cloud = Geometry::from_mesh(Mesh::points(vertices, None));
        let mut splats = SplatCloud::new(3);
        for i in 0..1_000_000 {
            splats.push([point_random(1, i), point_random(2, i), 0.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[0.0; 45]);
        }
        let s = Sweep { persistence: 0.5, fade: 0.5, head_width: 0.05, noise: 0.001, ..settings(0) };
        for (name, g) in [("points", cloud), ("splats (degree 3)", Geometry::from_splats(splats))] {
            let coords = coordinates(&g, s.frame);
            let start = std::time::Instant::now();
            for k in 0..20 {
                std::hint::black_box(sweep(&g, &s, &coords, None, 3.0 + k as f32 / 60.0));
            }
            println!("sweep 1M {name}: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
        }
    }
}
