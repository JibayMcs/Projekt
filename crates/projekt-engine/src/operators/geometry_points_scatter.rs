//! `geometry.points_scatter`: explosion (or implosion, with a negative distance) of the points
//! around a center (point clouds, mesh vertices and Gaussian splats alike, see
//! [`crate::points`]).
//!
//! The result depends on the parameters only, never on time: `amount` (0 intact, 1 fully
//! dispersed) is meant to be driven from outside, by audio for instance. Each point has its own
//! progress, delayed by a seeded random share of the amount, and its own reach. On the way it
//! can wander (turbulence, sampled along the amount), fall, and a splat can shrink and fade.
//! At amount 0 the input is passed through unchanged.

use std::f32::consts::TAU;

use super::geometry_common::{GeometryNode, Producer};
use super::geometry_points_motion::{BLOCK, Block, Lanes, Mover, columns, pass_through, value_noise};
use crate::geometry::Geometry;
use crate::points::point_hash;
use crate::{Context, Params, operator};

/// Values of the `mode` parameter (0 is radial from the center).
const MODE_AXIS: i32 = 1;
const MODE_RANDOM: i32 = 2;

/// Noise cells travelled by the turbulence from amount 0 to amount 1.
const TURBULENCE_TRAVEL: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Scatter {
    pub amount: f32,
    /// Distance travelled at amount 1; negative: toward the center.
    pub distance: f32,
    pub mode: i32,
    pub center: [f32; 3],
    /// Direction of the axis mode: each point leaves on its side of the plane through the center.
    pub axis: [f32; 3],
    /// Strength of the wandering, relative to the distance.
    pub turbulence: f32,
    pub turbulence_scale: f32,
    /// Spread of the start of the points over the amount, in `[0, 1]`.
    pub delay: f32,
    /// Spread of the reach of the points, in `[0, 1]`.
    pub spread: f32,
    pub seed: u64,
    /// Distance fallen along -Y at amount 1.
    pub gravity: f32,
    /// Loss of splat scale and of alpha at amount 1, in `[0, 1]`.
    pub shrink: f32,
    pub fade: f32,
}

impl Scatter {
    fn from_params(p: &Params<'_>) -> Self {
        Self {
            amount: p.float("amount").clamp(0.0, 1.0),
            distance: p.float("distance"),
            mode: p.int("mode"),
            center: p.vec3("center"),
            axis: unit(p.vec3("axis")).unwrap_or([0.0, 1.0, 0.0]),
            turbulence: p.float("turbulence"),
            turbulence_scale: p.float("turbulence_scale"),
            delay: p.float("delay").clamp(0.0, 1.0),
            spread: p.float("spread").clamp(0.0, 1.0),
            seed: p.int("seed").max(0) as u64,
            gravity: p.float("gravity"),
            shrink: p.float("shrink").clamp(0.0, 1.0),
            fade: p.float("fade").clamp(0.0, 1.0),
        }
    }

    /// Progress of a point of hash `h` (its low 16 bits delay it): 0 until its start, 1 at
    /// amount 1.
    #[inline]
    fn progress(&self, h: u64) -> f32 {
        let start = self.delay * random(h, 0);
        ((self.amount - start) / (1.0 - start)).clamp(0.0, 1.0)
    }

    /// New positions of the block of points that starts at point `first`.
    #[inline]
    fn moved(&self, first: usize, block: &Block) -> Block {
        let progress: [(u64, f32); BLOCK] = std::array::from_fn(|i| {
            let h = point_hash(self.seed, (first + i) as u64);
            (h, self.progress(h))
        });
        // The noise of the turbulence is sampled for the whole block at once, along the
        // progress of each point.
        let turbulence = (self.turbulence != 0.0).then(|| {
            let p = columns(block);
            let travel = Lanes(progress.map(|(_, t)| t * TURBULENCE_TRAVEL));
            let at = std::array::from_fn(|a| p[a] * Lanes::splat(self.turbulence_scale) + travel);
            value_noise(&at, self.seed as u32).value
        });
        std::array::from_fn(|i| {
            let (h, t) = progress[i];
            if t <= 0.0 {
                return block[i];
            }
            let mut q = self.thrown(block[i], h, t);
            if let Some(noise) = &turbulence {
                let strength = t * self.distance.abs() * self.turbulence;
                for a in 0..3 {
                    q[a] += noise[a].0[i] * strength;
                }
            }
            q
        })
    }

    /// Position of the point at `p`, of hash `h` and progress `t`, without the turbulence.
    #[inline]
    fn thrown(&self, p: [f32; 3], h: u64, t: f32) -> [f32; 3] {
        let from_center: [f32; 3] = std::array::from_fn(|k| p[k] - self.center[k]);
        let direction = match self.mode {
            MODE_AXIS => {
                let side: f32 = (0..3).map(|k| from_center[k] * self.axis[k]).sum();
                if side < 0.0 { self.axis.map(|a| -a) } else { self.axis }
            }
            MODE_RANDOM => random_direction(h),
            // A point on the center has no radial direction: it gets a random one.
            _ => unit(from_center).unwrap_or_else(|| random_direction(h)),
        };
        let reach = t * self.distance * (1.0 - self.spread * random(h, 1));
        let mut q: [f32; 3] = std::array::from_fn(|k| p[k] + direction[k] * reach);
        // Constant acceleration.
        q[1] -= self.gravity * t * t;
        q
    }
}

/// The `slot`-th (0 to 3) 16-bit random number of a point hash, in `[0, 1)`.
#[inline]
fn random(h: u64, slot: u32) -> f32 {
    ((h >> (16 * slot)) & 0xFFFF) as f32 / 65536.0
}

/// Uniform direction on the sphere from the two high random numbers of a point hash.
#[inline]
fn random_direction(h: u64) -> [f32; 3] {
    let y = 2.0 * random(h, 2) - 1.0;
    let r = (1.0 - y * y).max(0.0).sqrt();
    let (sin, cos) = (TAU * random(h, 3)).sin_cos();
    [r * cos, y, r * sin]
}

/// Unit vector along `v`, `None` for a (nearly) zero vector.
#[inline]
fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (n > 1e-9).then(|| v.map(|x| x / n))
}

pub(crate) fn scatter(mover: &mut Mover, g: &Geometry, s: &Scatter) -> Geometry {
    if s.amount <= 0.0 {
        return pass_through(g);
    }
    mover.move_points(g, s.shrink, s.fade, |first, block| s.moved(first, block), |i| s.progress(point_hash(s.seed, i as u64)))
}

#[derive(Default)]
struct PointsScatter {
    mover: Mover,
}

impl Producer for PointsScatter {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(scatter(&mut self.mover, input, &Scatter::from_params(&ctx.params)))
    }
}

operator!("geometry.points_scatter", GeometryNode<PointsScatter>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::geometry_points_motion::fixtures::{cloud, splats, time_one_million};
    use super::*;
    use crate::geometry::cube;
    use crate::points;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn fresh(g: &Geometry, s: &Scatter) -> Geometry {
        scatter(&mut Mover::default(), g, s)
    }

    fn full() -> Scatter {
        Scatter {
            amount: 1.0,
            distance: 2.0,
            mode: 0,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            turbulence: 0.0,
            turbulence_scale: 1.0,
            delay: 0.0,
            spread: 0.0,
            seed: 3,
            gravity: 0.0,
            shrink: 0.0,
            fade: 0.0,
        }
    }

    fn length(v: [f32; 3]) -> f32 {
        v.iter().map(|x| x * x).sum::<f32>().sqrt()
    }

    fn offsets(g: &Geometry, s: &Scatter) -> Vec<[f32; 3]> {
        points::positions(&fresh(g, s))
            .iter()
            .zip(points::positions(g))
            .map(|(a, b)| std::array::from_fn(|k| a[k] - b[k]))
            .collect()
    }

    #[test]
    fn amount_zero_leaves_the_geometry_unchanged() {
        let s = Scatter { amount: 0.0, turbulence: 1.0, gravity: 5.0, shrink: 1.0, fade: 1.0, ..full() };
        let mesh = Geometry::from_mesh(cube([1.0; 3], 1));
        assert!(Rc::ptr_eq(&fresh(&mesh, &s).mesh, &mesh.mesh), "the triangles are kept");
        let g = splats(10, 1);
        assert!(Rc::ptr_eq(fresh(&g, &s).splats.as_ref().unwrap(), g.splats.as_ref().unwrap()));
    }

    #[test]
    fn the_radial_mode_pushes_points_and_splats_away_from_the_center() {
        let s = Scatter { center: [0.1, 0.2, 0.3], ..full() };
        let c = cloud(300);
        let out = points::positions(&fresh(&c, &s));
        assert_eq!(out, points::positions(&fresh(&splats(300, 0), &s)));
        let radius = |p: [f32; 3]| length(std::array::from_fn(|k| p[k] - s.center[k]));
        for (a, b) in out.iter().zip(points::positions(&c)) {
            assert!((radius(*a) - radius(b) - 2.0).abs() < 1e-4);
        }
        // Implosion.
        let inward = Scatter { distance: -0.1, ..s };
        for (a, b) in points::positions(&fresh(&c, &inward)).iter().zip(points::positions(&c)) {
            assert!(radius(*a) < radius(b));
        }
    }

    #[test]
    fn the_axis_and_random_modes_move_by_the_distance() {
        let c = cloud(300);
        for (o, p) in offsets(&c, &Scatter { mode: MODE_AXIS, ..full() }).iter().zip(points::positions(&c)) {
            assert_eq!((o[0], o[2]), (0.0, 0.0));
            assert!((o[1] - if p[1] < 0.0 { -2.0 } else { 2.0 }).abs() < 1e-5);
        }
        let random = Scatter { mode: MODE_RANDOM, ..full() };
        let a = offsets(&c, &random);
        assert!(a.iter().all(|&o| (length(o) - 2.0).abs() < 1e-4));
        assert_eq!(a, offsets(&c, &random), "deterministic");
        assert_ne!(a, offsets(&c, &Scatter { seed: 4, ..random }));
        // A point on the center still leaves.
        let centered = Scatter { center: points::positions(&c)[0], ..full() };
        assert!((length(offsets(&c, &centered)[0]) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn delay_and_spread_vary_between_points_and_all_arrive() {
        let c = cloud(2000);
        let delayed = Scatter { delay: 0.8, ..full() };
        let half: Vec<f32> = offsets(&c, &Scatter { amount: 0.4, ..delayed }).into_iter().map(length).collect();
        assert!(half.contains(&0.0), "some points have not started");
        assert!(half.iter().any(|&d| d > 0.5));
        assert!(offsets(&c, &delayed).into_iter().all(|o| (length(o) - 2.0).abs() < 1e-4));
        let reach: Vec<f32> = offsets(&c, &Scatter { spread: 0.5, ..full() }).into_iter().map(length).collect();
        assert!(reach.iter().all(|&d| (0.999..=2.001).contains(&d)));
        assert!(reach.iter().any(|&d| d < 1.2) && reach.iter().any(|&d| d > 1.8));
    }

    #[test]
    fn gravity_turbulence_shrink_and_fade() {
        let c = cloud(100);
        let fall = Scatter { amount: 0.5, distance: 0.0, gravity: 4.0, ..full() };
        assert!(offsets(&c, &fall).iter().all(|o| (o[1] + 1.0).abs() < 1e-5 && o[0] == 0.0));
        assert_ne!(offsets(&c, &full()), offsets(&c, &Scatter { turbulence: 0.5, ..full() }));

        let g = splats(10, 1);
        let out = fresh(&g, &Scatter { amount: 0.5, shrink: 1.0, fade: 1.0, ..full() });
        let (a, b) = (out.splats.as_ref().unwrap(), g.splats.as_ref().unwrap());
        assert!(a.is_consistent());
        assert_eq!(a.scales[3], b.scales[3].map(|x| x * 0.5));
        assert!((a.opacities[3] - 0.4).abs() < 1e-6);
        assert_eq!(a.rest, b.rest);

        let mesh = fresh(&Geometry::from_mesh(cube([1.0; 3], 1)), &Scatter { fade: 1.0, ..full() });
        assert!(mesh.mesh.is_point_cloud());
        assert!(mesh.mesh.vertex_colors().unwrap().iter().all(|c| c[3] == 0.0));
    }

    #[test]
    fn the_node_follows_its_amount_and_ignores_time() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let cube = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_scatter");
        link(&mut g, cube, n, "input");
        param(&mut g, n, "amount", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let first: Rc<Geometry> = e.geometry(n).unwrap().clone();
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(Rc::ptr_eq(&first, e.geometry(n).unwrap()));
        param(&mut g, n, "amount", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert!(!e.geometry(n).unwrap().mesh.is_point_cloud(), "intact at amount 0");
    }

    /// `cargo test --release -p projekt-engine --lib points_scatter::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million() {
        let base = Scatter { amount: 0.6, delay: 0.5, spread: 0.5, gravity: 1.0, ..full() };
        let heavy = Scatter { turbulence: 0.5, shrink: 0.5, fade: 0.5, ..base };
        for (name, s) in [("radial", base), ("radial, all options", heavy), ("random, all options", Scatter { mode: MODE_RANDOM, ..heavy })] {
            time_one_million(&format!("points_scatter, {name}"), |m, g| scatter(m, g, &s));
        }
    }
}
