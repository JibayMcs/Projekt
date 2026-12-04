//! `geometry.points_noise`: animated 3D displacement of the points (point clouds, mesh
//! vertices and Gaussian splats alike, see [`crate::points`]).
//!
//! The noise is either a curl noise (a divergence-free field: the points swirl without
//! clumping) or a plain value noise (one independent channel per axis), summed over a few
//! octaves. Time slides the sampled domain, along another direction for each octave so that
//! the field changes shape instead of merely scrolling. The work is in the local space of the
//! mesh. Without any displacement the input is passed through unchanged.

use super::geometry_common::{GeometryNode, Producer};
use super::geometry_points_motion::{Block, Lanes, Mover, columns, pass_through, value_noise};
use crate::geometry::Geometry;
use crate::{Context, Params, operator};

/// Value of the `mode` parameter for the plain value noise (0 is the curl noise).
const MODE_VALUE: i32 = 1;

const MAX_OCTAVES: usize = 4;

/// Brings the curl to about the range of the value noise.
const CURL_GAIN: f32 = 0.5;

/// Direction in which each octave slides with time (unit vectors).
const DRIFT: [[f32; 3]; MAX_OCTAVES] =
    [[0.267, 0.535, 0.802], [-0.802, 0.267, 0.535], [0.535, -0.802, 0.267], [-0.577, -0.577, -0.577]];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PointsNoise {
    pub curl: bool,
    pub amplitude: f32,
    pub frequency: f32,
    /// Noise cells per second.
    pub speed: f32,
    pub seed: u32,
    /// Share of the displacement kept on each axis.
    pub axis_amount: [f32; 3],
    pub octaves: usize,
}

impl PointsNoise {
    fn from_params(p: &Params<'_>) -> Self {
        Self {
            curl: p.int("mode") != MODE_VALUE,
            amplitude: p.float("amplitude"),
            frequency: p.float("frequency"),
            speed: p.float("speed"),
            seed: p.int("seed").max(0) as u32,
            axis_amount: p.vec3("axis_amount"),
            octaves: p.int("octaves").clamp(1, MAX_OCTAVES as i32) as usize,
        }
    }

    /// True if no point moves.
    fn is_identity(&self) -> bool {
        self.amplitude == 0.0 || self.axis_amount == [0.0; 3]
    }

    /// True if the result changes with time.
    fn is_animated(&self) -> bool {
        !self.is_identity() && self.speed != 0.0
    }

    /// New positions of a block of points. Each octave doubles the frequency and halves the
    /// weight; the weights add up to 1.
    #[inline]
    fn moved(&self, block: &Block, travel: f32) -> Block {
        let p = columns(block);
        let k = Lanes::splat;
        let mut sum = [k(0.0); 3];
        let (mut frequency, mut weight, mut total) = (self.frequency, 1.0f32, 0.0f32);
        for (octave, drift) in DRIFT.iter().enumerate().take(self.octaves) {
            let q = std::array::from_fn(|a| p[a] * k(frequency) + k(drift[a] * travel));
            let noise = value_noise(&q, self.seed.wrapping_add(octave as u32 * 7919));
            let v = if self.curl { noise.curl().map(|c| c * k(CURL_GAIN)) } else { noise.value };
            for a in 0..3 {
                sum[a] = sum[a] + v[a] * k(weight);
            }
            total += weight;
            frequency *= 2.0;
            weight *= 0.5;
        }
        let gain = self.amplitude / total;
        let moved: [Lanes; 3] = std::array::from_fn(|a| p[a] + sum[a] * k(gain * self.axis_amount[a]));
        std::array::from_fn(|i| std::array::from_fn(|a| moved[a].0[i]))
    }
}

pub(crate) fn displace(mover: &mut Mover, g: &Geometry, n: &PointsNoise, time: f32) -> Geometry {
    if n.is_identity() {
        return pass_through(g);
    }
    let travel = time * n.speed;
    mover.move_points(g, 0.0, 0.0, |_, block| n.moved(block, travel), |_| 0.0)
}

#[derive(Default)]
struct NoiseNode {
    mover: Mover,
}

impl Producer for NoiseNode {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(displace(&mut self.mover, input, &PointsNoise::from_params(&ctx.params), ctx.time))
    }

    fn key(&self, ctx: &Context<'_>) -> u64 {
        if PointsNoise::from_params(&ctx.params).is_animated() { u64::from(ctx.time.to_bits()) } else { 0 }
    }
}

operator!("geometry.points_noise", GeometryNode<NoiseNode>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::geometry_points_motion::fixtures::{cloud, splats, time_one_million};
    use super::*;
    use crate::geometry::cube;
    use crate::points;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn fresh(g: &Geometry, n: &PointsNoise, time: f32) -> Geometry {
        displace(&mut Mover::default(), g, n, time)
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
    fn a_mesh_is_moved_as_its_vertices() {
        let mesh = Geometry::from_mesh(cube([1.0; 3], 2));
        let out = fresh(&mesh, &noise(), 0.0);
        assert!(out.mesh.is_point_cloud());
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
        let moving = points::positions(e.geometry(n).unwrap());
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert_ne!(moving, points::positions(e.geometry(n).unwrap()));
    }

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
