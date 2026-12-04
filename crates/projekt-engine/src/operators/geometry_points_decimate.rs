//! `geometry.points_decimate`: keeps a subset of the points (point clouds, mesh vertices and
//! Gaussian splats alike, see [`crate::points`]).
//!
//! The mode and the value give the number of points to keep among all of them. The regular
//! choice spreads them evenly along the point order; the random one keeps the points whose
//! seeded hash is the smallest, so the sets are nested: raising an animated value only adds
//! points. Both are deterministic.

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::Geometry;
use crate::points::{self, parallel_map, point_hash};
use crate::{Context, operator};

/// Values of the `mode` parameter (0 is one point out of N).
const MODE_COUNT: i32 = 1;
const MODE_RATIO: i32 = 2;

/// Bits of a hash that select its bucket when looking for the random threshold.
const BUCKET_BITS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Decimation {
    pub mode: i32,
    /// N, number of points or proportion, according to the mode.
    pub value: f32,
    pub random: bool,
    pub seed: u64,
}

impl Decimation {
    /// Step N of the "one out of N" mode.
    fn step(self) -> usize {
        (self.value.round() as usize).max(1)
    }

    /// Number of points kept among `total`.
    fn kept(self, total: usize) -> usize {
        match self.mode {
            MODE_COUNT => (self.value.round().max(0.0) as usize).min(total),
            MODE_RATIO => (total as f64 * f64::from(self.value).clamp(0.0, 1.0)).round() as usize,
            _ => total.div_ceil(self.step()),
        }
    }
}

pub(crate) fn decimate(g: &Geometry, d: Decimation) -> Geometry {
    let total = points::count(g);
    let kept = d.kept(total);
    let keep = |yes: bool| if yes { 1.0 } else { 0.0 };
    if kept >= total {
        points::filter_fade(g, |_, _| 1.0)
    } else if kept == 0 {
        points::filter_fade(g, |_, _| 0.0)
    } else if d.random {
        let highest = random_threshold(total, kept, d.seed);
        points::filter_fade(g, |i, _| keep(point_hash(d.seed, i as u64) <= highest))
    } else if d.mode != MODE_COUNT && d.mode != MODE_RATIO {
        let step = d.step();
        points::filter_fade(g, |i, _| keep(i % step == 0))
    } else {
        // Exactly `kept` points, evenly spread, starting with the first one.
        let (k, n) = (kept as u64, total as u64);
        points::filter_fade(g, |i, _| keep((i as u64 * k) % n < k))
    }
}

/// The `kept`-th smallest hash of the indices `0..total` (`0 < kept <= total`). The hashes of a
/// seed are all different, so exactly `kept` indices are at or below it. A histogram of the high
/// bits avoids sorting all the hashes.
fn random_threshold(total: usize, kept: usize, seed: u64) -> u64 {
    // `parallel_map` needs a slice: the items are zero sized, only their index counts.
    let hashes = parallel_map(&vec![(); total], |i, _| point_hash(seed, i as u64));
    let bucket = |h: u64| (h >> (64 - BUCKET_BITS)) as usize;
    let mut sizes = vec![0u32; 1 << BUCKET_BITS];
    for &h in &hashes {
        sizes[bucket(h)] += 1;
    }
    let (mut target, mut below) = (0, 0);
    while below + (sizes[target] as usize) < kept {
        below += sizes[target] as usize;
        target += 1;
    }
    let mut inside: Vec<u64> = hashes.into_iter().filter(|&h| bucket(h) == target).collect();
    *inside.select_nth_unstable(kept - below - 1).1
}

#[derive(Default)]
struct Decimate;

impl Producer for Decimate {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let d = Decimation {
            mode: ctx.params.int("mode"),
            value: ctx.params.float("value"),
            random: ctx.params.bool("random"),
            seed: ctx.params.int("seed").max(0) as u64,
        };
        Ok(decimate(input, d))
    }
}

operator!("geometry.points_decimate", GeometryNode<Decimate>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::geometry::{Mesh, Vertex, cube};
    use crate::splats::SplatCloud;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn cloud(n: usize) -> Geometry {
        let vertices = (0..n).map(|i| Vertex { position: [i as f32, 0.0, 0.0], ..Default::default() }).collect();
        Geometry::from_mesh(Mesh::points(vertices, None))
    }

    fn splats(n: usize) -> Geometry {
        let mut s = SplatCloud::new(1);
        for i in 0..n {
            s.push([i as f32, 0.0, 0.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[i as f32; 9]);
        }
        Geometry::from_splats(s)
    }

    fn xs(g: &Geometry) -> Vec<f32> {
        points::positions(g).iter().map(|p| p[0]).collect()
    }

    fn rule(mode: i32, value: f32, random: bool) -> Decimation {
        Decimation { mode, value, random, seed: 5 }
    }

    #[test]
    fn regular_modes_keep_the_expected_points() {
        let g = cloud(10);
        assert_eq!(xs(&decimate(&g, rule(0, 3.0, false))), [0.0, 3.0, 6.0, 9.0]);
        assert_eq!(xs(&decimate(&g, rule(1, 4.0, false))), [0.0, 3.0, 5.0, 8.0]);
        assert_eq!(xs(&decimate(&g, rule(2, 0.5, false))), [0.0, 2.0, 4.0, 6.0, 8.0]);
        assert_eq!(points::count(&decimate(&g, rule(0, 0.0, false))), 10);
        assert_eq!(points::count(&decimate(&g, rule(1, 100.0, false))), 10);
        assert_eq!(points::count(&decimate(&g, rule(2, 0.0, true))), 0);
    }

    #[test]
    fn the_random_choice_is_exact_deterministic_seeded_and_nested() {
        let g = cloud(200_000);
        let small = xs(&decimate(&g, rule(1, 1000.0, true)));
        assert_eq!(small.len(), 1000);
        assert_eq!(small, xs(&decimate(&g, rule(1, 1000.0, true))));
        assert_ne!(small, xs(&decimate(&g, Decimation { seed: 6, ..rule(1, 1000.0, true) })));
        let bigger = xs(&decimate(&g, rule(2, 0.1, true)));
        assert_eq!(bigger.len(), 20_000);
        assert!(small.iter().all(|x| bigger.binary_search_by(|y| y.total_cmp(x)).is_ok()));
        assert_eq!(points::count(&decimate(&g, rule(0, 3.0, true))), 200_000usize.div_ceil(3));
    }

    #[test]
    fn splats_and_meshes_are_decimated_too() {
        let out = decimate(&splats(9), rule(0, 4.0, false));
        let s = out.splats.as_ref().unwrap();
        assert!(s.is_consistent());
        assert_eq!(xs(&out), [0.0, 4.0, 8.0]);
        assert_eq!(s.rest_of(1), [4.0; 9]);
        // Vertices then splats: one global order.
        let mixed = cloud(3).with_splats(splats(3).splats);
        let out = decimate(&mixed, rule(0, 2.0, false));
        assert_eq!((out.vertex_count(), out.splat_count()), (2, 1));
        let mesh = decimate(&Geometry::from_mesh(cube([1.0; 3], 1)), rule(1, 5.0, true));
        assert!(mesh.mesh.is_point_cloud());
        assert_eq!(mesh.vertex_count(), 5);
    }

    #[test]
    fn the_node_recomputes_only_when_something_changes() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let cube = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_decimate");
        link(&mut g, cube, n, "input");
        param(&mut g, n, "mode", ParamValue::Int(1));
        param(&mut g, n, "value", ParamValue::Float(7.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let first: Rc<Geometry> = e.geometry(n).unwrap().clone();
        assert_eq!(first.vertex_count(), 7);
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(Rc::ptr_eq(&first, e.geometry(n).unwrap()));
        param(&mut g, n, "value", ParamValue::Float(3.0));
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert_eq!(e.geometry(n).unwrap().vertex_count(), 3);
    }

    /// `cargo test --release -p projekt-engine --lib points_decimate::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million() {
        let mut s = SplatCloud::new(3);
        for i in 0..1_000_000 {
            s.push([i as f32, 0.0, 0.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[0.0; 45]);
        }
        for (name, g) in [("points", cloud(1_000_000)), ("splats (degree 3)", Geometry::from_splats(s))] {
            for random in [false, true] {
                let start = std::time::Instant::now();
                for _ in 0..20 {
                    std::hint::black_box(decimate(&g, rule(2, 0.5, random)));
                }
                println!("decimate 1M {name}, random {random}: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
            }
        }
    }
}
