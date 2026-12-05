//! `geometry.points_scatter`: explosion (or implosion, with a negative distance) of the points
//! around a center (point clouds, mesh vertices and Gaussian splats alike, see
//! [`crate::points`]).
//!
//! The result depends on the parameters only, never on time: `amount` (0 intact, 1 fully
//! dispersed) is meant to be driven from outside, by audio for instance. Each point has its own
//! progress, delayed by a seeded random share of the amount, and its own reach. On the way it
//! can wander (turbulence, sampled along the amount), fall, and a splat can shrink and fade.
//! At amount 0 the input is passed through unchanged.
//!
//! The node does not move the points itself: its output shares the points of its input and
//! appends a [`Deformer::Scatter`] (see [`crate::deform`]), in O(1) per frame. A mesh with
//! triangles comes out as a point cloud of its vertices.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::deform::{Deformer, PointCloudCache, Scatter, unit};
use crate::geometry::Geometry;
use crate::{Context, Params, operator};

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
            seed: p.int("seed").max(0) as u32,
            gravity: p.float("gravity"),
            shrink: p.float("shrink").clamp(0.0, 1.0),
            fade: p.float("fade").clamp(0.0, 1.0),
        }
    }
}

/// Output of the node for `input`: the input itself at amount 0, else the input with one more
/// deformer. O(1) in the number of points (but for the first conversion of a mesh).
fn scatter_output(cache: &mut PointCloudCache, input: &Rc<Geometry>, s: &Scatter) -> Geometry {
    if s.amount <= 0.0 {
        return input.passed_through();
    }
    input.with_deformer(cache.of(&input.mesh), Deformer::Scatter(*s))
}

#[derive(Default)]
struct PointsScatter {
    points: PointCloudCache,
}

impl Producer for PointsScatter {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(scatter_output(&mut self.points, input, &Scatter::from_params(&ctx.params)))
    }
}

operator!("geometry.points_scatter", GeometryNode<PointsScatter>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::deform::motion::Mover;
    use crate::deform::motion::fixtures::{cloud, splats, time_one_million};
    use crate::deform::{SCATTER_AXIS as MODE_AXIS, SCATTER_RANDOM as MODE_RANDOM, scatter};
    use crate::geometry::cube;
    use crate::points;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// A shared copy of `g` (same points), as the node receives it.
    fn shared(g: &Geometry) -> Rc<Geometry> {
        let mut out = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).inheriting_from(g);
        out.shape = g.shape.clone();
        Rc::new(out)
    }

    /// The output of the node, baked.
    fn fresh(g: &Geometry, s: &Scatter) -> Rc<Geometry> {
        Rc::new(scatter_output(&mut PointCloudCache::default(), &shared(g), s)).baked()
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
        let s = Scatter { amount: 0.5, shrink: 1.0, fade: 1.0, ..full() };
        let out = fresh(&g, &s);
        assert_eq!(out.splats, scatter(&mut Mover::default(), &g, &s).splats, "the bake equals the direct scatter");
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
        assert!(e.geometry(n).unwrap().deformers.is_empty());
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
