//! `geometry.points_noise`: animated 3D displacement of the points (point clouds, mesh
//! vertices and Gaussian splats alike, see [`crate::points`]).
//!
//! The noise is either a curl noise (a divergence-free field: the points swirl without
//! clumping) or a plain value noise (one independent channel per axis), summed over a few
//! octaves (see [`PointsNoise`]). The work is in the local space of the mesh.
//!
//! The node does not move the points itself: its output shares the points of its input and
//! appends a [`Deformer::Noise`] at the current time (see [`crate::deform`]), in O(1) per frame.
//! A mesh with triangles comes out as a point cloud of its vertices (converted once while the
//! input stays the same). Without any displacement the input is passed through unchanged.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::deform::{Deformer, NOISE_MAX_OCTAVES, PointCloudCache, PointsNoise};
use crate::geometry::Geometry;
use crate::{Context, Params, operator};

/// Value of the `mode` parameter for the plain value noise (0 is the curl noise).
const MODE_VALUE: i32 = 1;

impl PointsNoise {
    fn from_params(p: &Params<'_>) -> Self {
        Self {
            curl: p.int("mode") != MODE_VALUE,
            amplitude: p.float("amplitude"),
            frequency: p.float("frequency"),
            speed: p.float("speed"),
            seed: p.int("seed").max(0) as u32,
            axis_amount: p.vec3("axis_amount"),
            octaves: p.int("octaves").clamp(1, NOISE_MAX_OCTAVES as i32) as usize,
        }
    }
}

/// Output of the node for `input`: the input itself without displacement, else the input with
/// one more deformer. O(1) in the number of points (but for the first conversion of a mesh).
fn noise_output(cache: &mut PointCloudCache, input: &Rc<Geometry>, n: &PointsNoise, time: f32) -> Geometry {
    if n.is_identity() {
        return input.passed_through();
    }
    input.with_deformer(cache.of(&input.mesh), Deformer::Noise { noise: *n, time })
}

#[derive(Default)]
struct NoiseNode {
    points: PointCloudCache,
}

impl Producer for NoiseNode {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(noise_output(&mut self.points, input, &PointsNoise::from_params(&ctx.params), ctx.time))
    }

    fn key(&self, ctx: &Context<'_>) -> u64 {
        if PointsNoise::from_params(&ctx.params).is_animated() { u64::from(ctx.time.to_bits()) } else { 0 }
    }

    fn time_dependent(&self, params: &Params<'_>) -> bool {
        PointsNoise::from_params(params).is_animated()
    }
}

operator!("geometry.points_noise", GeometryNode<NoiseNode>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::deform::displace;
    use crate::deform::motion::Mover;
    use crate::deform::motion::fixtures::{cloud, splats, time_one_million};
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
    fn fresh(g: &Geometry, n: &PointsNoise, time: f32) -> Rc<Geometry> {
        Rc::new(noise_output(&mut PointCloudCache::default(), &shared(g), n, time)).baked()
    }

    fn noise() -> PointsNoise {
        PointsNoise { curl: true, amplitude: 0.5, frequency: 1.3, speed: 1.0, seed: 4, axis_amount: [1.0; 3], octaves: 2 }
    }

    #[test]
    fn a_zero_amplitude_leaves_the_geometry_unchanged() {
        let mesh = Geometry::from_mesh(cube([1.0; 3], 1));
        for n in [PointsNoise { amplitude: 0.0, ..noise() }, PointsNoise { axis_amount: [0.0; 3], ..noise() }] {
            let out = fresh(&mesh, &n, 3.0);
            assert!(Rc::ptr_eq(&out.mesh, &mesh.mesh), "the triangles are kept");
            assert!(!n.is_animated());
        }
    }

    #[test]
    fn points_and_splats_move_alike_and_with_time() {
        for curl in [true, false] {
            let n = PointsNoise { curl, ..noise() };
            let (c, s) = (cloud(500), splats(500, 1));
            let at_zero = points::positions(&fresh(&c, &n, 0.0));
            assert_ne!(at_zero, points::positions(&c));
            assert_eq!(at_zero, points::positions(&fresh(&s, &n, 0.0)));
            assert_eq!(at_zero, points::positions(&fresh(&c, &n, 0.0)), "deterministic");
            assert_ne!(at_zero, points::positions(&fresh(&c, &n, 0.5)));
            assert_ne!(at_zero, points::positions(&fresh(&c, &PointsNoise { seed: 5, ..n }, 0.0)));
            assert_ne!(at_zero, points::positions(&fresh(&c, &PointsNoise { octaves: 4, ..n }, 0.0)));
            let out = fresh(&s, &n, 0.0);
            let (a, b) = (out.splats.as_ref().unwrap(), s.splats.as_ref().unwrap());
            assert!(a.is_consistent());
            assert_eq!((&a.scales, &a.opacities, &a.rest), (&b.scales, &b.opacities, &b.rest));
        }
    }

    #[test]
    fn the_displacement_is_bounded_and_follows_the_axis_amounts() {
        let n = PointsNoise { curl: false, axis_amount: [0.0, 2.0, 0.0], octaves: 4, ..noise() };
        let c = cloud(2000);
        for (a, b) in points::positions(&fresh(&c, &n, 1.0)).iter().zip(points::positions(&c)) {
            assert_eq!((a[0], a[2]), (b[0], b[2]));
            assert!((a[1] - b[1]).abs() <= 1.0001);
        }
    }

    #[test]
    fn the_baked_deformer_equals_the_direct_displacement() {
        let mut g = splats(300, 1);
        g.mesh = cloud(500).mesh;
        let input = shared(&g);
        for n in [noise(), PointsNoise { curl: false, octaves: 4, ..noise() }] {
            let out = Rc::new(noise_output(&mut PointCloudCache::default(), &input, &n, 0.8));
            assert!(Rc::ptr_eq(&out.mesh, &input.mesh) && Rc::ptr_eq(out.splats.as_ref().unwrap(), input.splats.as_ref().unwrap()));
            assert_eq!(out.deformers.len(), 1);
            let direct = displace(&mut Mover::default(), &g, &n, 0.8);
            let baked = out.baked();
            assert_eq!(points::positions(&baked), points::positions(&direct));
            assert_eq!(baked.splats, direct.splats);
        }
    }

    #[test]
    fn a_mesh_is_moved_as_its_vertices() {
        let mesh = Geometry::from_mesh(cube([1.0; 3], 2));
        let out = fresh(&mesh, &noise(), 0.0);
        assert!(out.mesh.is_point_cloud());
        // The raw output is already a point cloud, converted once for the same input.
        let (mut cache, input) = (PointCloudCache::default(), shared(&mesh));
        let a = noise_output(&mut cache, &input, &noise(), 0.0);
        let b = noise_output(&mut cache, &input, &noise(), 1.0);
        assert!(a.mesh.is_point_cloud() && Rc::ptr_eq(&a.mesh, &b.mesh));
        assert_eq!(out.vertex_count(), mesh.vertex_count());
        assert_ne!(points::positions(&out), points::positions(&mesh));
    }

    #[test]
    fn the_node_is_recomputed_over_time_only_with_a_speed() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let cube = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_noise");
        link(&mut g, cube, n, "input");
        param(&mut g, n, "speed", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let first: Rc<Geometry> = e.geometry(n).unwrap().clone();
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(Rc::ptr_eq(&first, e.geometry(n).unwrap()));
        param(&mut g, n, "speed", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        let moving = points::positions(&e.geometry(n).unwrap().baked());
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert_ne!(moving, points::positions(&e.geometry(n).unwrap().baked()));
    }

    #[test]
    fn a_crop_after_the_noise_sees_the_moved_points() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let cube = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_noise");
        let crop = add_node(&mut g, "geometry.points_crop");
        link(&mut g, cube, n, "input");
        link(&mut g, n, crop, "input");
        param(&mut g, n, "amplitude", ParamValue::Float(0.4));
        param(&mut g, crop, "size", ParamValue::Vec3([100.0; 3]));
        e.evaluate(g.graph(), 0.5, &[crop]).unwrap();
        assert_eq!(e.error(crop), None);
        let moved = points::positions(&e.geometry(n).unwrap().baked());
        assert_ne!(moved, points::positions(e.geometry(cube).unwrap()));
        assert_eq!(points::positions(e.geometry(crop).unwrap()), moved);
    }

    /// `cargo test --release -p projekt-engine --lib points_noise::tests::node_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn node_cost_on_one_million_points_is_constant() {
        for (kind, g) in [("points", shared(&cloud(1_000_000))), ("splats", shared(&splats(1_000_000, 3))), ("mesh", shared(&Geometry::from_mesh(crate::geometry::sphere(1.0, 1000, 1000))))] {
            let mut cache = PointCloudCache::default();
            let mut last = noise_output(&mut cache, &g, &noise(), 0.0);
            let runs = 1000;
            let start = std::time::Instant::now();
            for frame in 0..runs {
                last = std::hint::black_box(noise_output(&mut cache, &g, &noise(), frame as f32 / 60.0));
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
            println!("points_noise node, 1M {kind}: {ms:.4} ms per frame");
            assert_eq!(last.deformers.len(), 1);
            assert!(ms < 0.5, "{ms} ms per frame");
        }
    }

    /// Cost of the bake (the CPU displacement itself).
    /// `cargo test --release -p projekt-engine --lib points_noise::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million() {
        for curl in [true, false] {
            for octaves in [1, 4] {
                let n = PointsNoise { curl, octaves, ..noise() };
                time_one_million(&format!("points_noise, curl {curl}, {octaves} octave(s)"), |m, g| displace(m, g, &n, 1.0));
            }
        }
    }
}
