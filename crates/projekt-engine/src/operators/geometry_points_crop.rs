//! `geometry.points_crop`: keeps the points inside (or outside) a box, a sphere, a vertical
//! cylinder or a half-space (point clouds, mesh vertices and Gaussian splats alike, see
//! [`crate::points`]).
//!
//! The shape lives in the local space of the mesh; a splat is judged by its center. With a soft
//! edge, the alpha goes from 0 on the boundary to its value at `fade_width` inside the kept
//! side (smoothstep): nothing appears beyond the boundary.

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, rotation_x, rotation_y, rotation_z};
use crate::points;
use crate::render3d::multiply;
use crate::{Context, Params, operator};

/// Values of the `shape` parameter (0 is the box).
const SPHERE: i32 = 1;
const CYLINDER: i32 = 2;
const PLANE: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Volume {
    /// `axes`: unit directions of the box in the space of the mesh.
    Box { axes: [[f32; 3]; 3], half: [f32; 3] },
    Sphere { radius: f32 },
    /// Along Y.
    Cylinder { radius: f32, half_height: f32 },
    /// The side the unit `normal` points to.
    HalfSpace { normal: [f32; 3] },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Crop {
    pub volume: Volume,
    /// Center of the volume, or a point of the plane.
    pub center: [f32; 3],
    pub invert: bool,
    /// Width of the soft edge; 0 or less: hard cut.
    pub fade_width: f32,
}

impl Crop {
    pub(crate) fn from_params(p: &Params<'_>) -> Self {
        let radius = p.float("radius").max(0.0);
        let half = p.vec3("size").map(|v| v.abs() * 0.5);
        let volume = match p.int("shape") {
            SPHERE => Volume::Sphere { radius },
            CYLINDER => Volume::Cylinder { radius, half_height: half[1] },
            PLANE => Volume::HalfSpace { normal: unit(p.vec3("normal")) },
            _ => Volume::Box { axes: box_axes(p.vec3("rotation")), half },
        };
        Self {
            volume,
            center: p.vec3("center"),
            invert: p.bool("invert"),
            fade_width: if p.bool("soft") { p.float("fade_width") } else { 0.0 },
        }
    }

    /// Signed distance of `p` to the boundary of the kept region: negative inside it.
    fn distance(&self, p: [f32; 3]) -> f32 {
        let q: [f32; 3] = std::array::from_fn(|k| p[k] - self.center[k]);
        let d = match self.volume {
            Volume::Box { axes, half } => {
                let e: [f32; 3] = std::array::from_fn(|k| dot(axes[k], q).abs() - half[k]);
                let outside = e.map(|v| v.max(0.0));
                dot(outside, outside).sqrt() + e[0].max(e[1]).max(e[2]).min(0.0)
            }
            Volume::Sphere { radius } => dot(q, q).sqrt() - radius,
            Volume::Cylinder { radius, half_height } => {
                let side = (q[0] * q[0] + q[2] * q[2]).sqrt() - radius;
                let cap = q[1].abs() - half_height;
                let (a, b) = (side.max(0.0), cap.max(0.0));
                (a * a + b * b).sqrt() + side.max(cap).min(0.0)
            }
            Volume::HalfSpace { normal } => -dot(normal, q),
        };
        if self.invert { -d } else { d }
    }

    /// Weight of a point: 0 removes it, 1 keeps it as it is, in between fades it.
    fn weight(&self, p: [f32; 3]) -> f32 {
        let d = self.distance(p);
        if self.fade_width > 0.0 {
            // A NaN distance gives a NaN weight, which removes the point.
            let t = if d.is_nan() { 0.0 } else { (-d / self.fade_width).clamp(0.0, 1.0) };
            t * t * (3.0 - 2.0 * t)
        } else if d <= 0.0 {
            1.0
        } else {
            0.0
        }
    }
}

pub(crate) fn crop(g: &Geometry, c: &Crop) -> Geometry {
    points::filter_fade(g, |_, p| c.weight(p))
}

/// Axes of a box turned by `degrees` around X, then Y, then Z (like `geometry.transform`).
fn box_axes(degrees: [f32; 3]) -> [[f32; 3]; 3] {
    let m = multiply(&rotation_z(degrees[2]), &multiply(&rotation_y(degrees[1]), &rotation_x(degrees[0])));
    std::array::from_fn(|k| [m[k][0], m[k][1], m[k][2]])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Unit vector along `v` (up for a zero vector).
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = dot(v, v).sqrt();
    if n > 1e-12 { v.map(|x| x / n) } else { [0.0, 1.0, 0.0] }
}

#[derive(Default)]
struct PointsCrop;

impl Producer for PointsCrop {
    const INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(crop(input, &Crop::from_params(&ctx.params)))
    }
}

operator!("geometry.points_crop", GeometryNode<PointsCrop>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Mesh, Vertex};
    use crate::splats::SplatCloud;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    const POINTS: [[f32; 3]; 5] = [[0.0, 0.0, 0.0], [0.9, 0.0, 0.0], [0.0, 2.0, 0.0], [0.8, 0.0, 0.8], [-3.0, 0.0, 0.0]];

    fn cloud() -> Geometry {
        let vertices = POINTS.iter().map(|&position| Vertex { position, ..Default::default() }).collect();
        Geometry::from_mesh(Mesh::points(vertices, None))
    }

    fn splats() -> Geometry {
        let mut s = SplatCloud::new(0);
        for p in POINTS {
            s.push(p, [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[]);
        }
        Geometry::from_splats(s)
    }

    fn hard(volume: Volume) -> Crop {
        Crop { volume, center: [0.0; 3], invert: false, fade_width: 0.0 }
    }

    /// Indices of the points of `POINTS` kept, checked to be the same on points and splats.
    fn kept(c: &Crop) -> Vec<usize> {
        let out = points::positions(&crop(&cloud(), c));
        assert_eq!(out, points::positions(&crop(&splats(), c)));
        out.iter().map(|p| POINTS.iter().position(|q| q == p).unwrap()).collect()
    }

    #[test]
    fn each_shape_keeps_its_inside_and_invert_the_rest() {
        let unrotated = box_axes([0.0; 3]);
        let shapes = [
            (Volume::Box { axes: unrotated, half: [1.0; 3] }, vec![0, 1, 3]),
            (Volume::Sphere { radius: 1.0 }, vec![0, 1]),
            (Volume::Cylinder { radius: 1.0, half_height: 3.0 }, vec![0, 1, 2]),
            (Volume::HalfSpace { normal: [1.0, 0.0, 0.0] }, vec![0, 1, 2, 3]),
        ];
        for (volume, inside) in shapes {
            assert_eq!(kept(&hard(volume)), inside, "{volume:?}");
            let outside = kept(&Crop { invert: true, ..hard(volume) });
            assert!((0..POINTS.len()).all(|i| inside.contains(&i) || outside.contains(&i)), "{volume:?}");
            // Only the points exactly on the boundary belong to both sides.
            assert!(outside.iter().all(|i| !inside.contains(i) || hard(volume).distance(POINTS[*i]) == 0.0), "{volume:?}");
        }
        let moved = Crop { center: [-3.0, 0.0, 0.0], ..hard(Volume::Sphere { radius: 0.5 }) };
        assert_eq!(kept(&moved), [4]);
    }

    #[test]
    fn the_box_rotates() {
        // A thin box along X, turned by 90 degrees around Z, lies along Y.
        let c = hard(Volume::Box { axes: box_axes([0.0, 0.0, 90.0]), half: [2.5, 0.1, 0.1] });
        assert_eq!(kept(&c), [0, 2]);
        // Turned by -45 degrees around Y, along the (1, 0, 1) diagonal.
        let c = hard(Volume::Box { axes: box_axes([0.0, -45.0, 0.0]), half: [1.5, 0.1, 0.1] });
        assert_eq!(kept(&c), [0, 3]);
    }

    #[test]
    fn the_soft_edge_fades_alpha_and_opacity() {
        let c = Crop { fade_width: 0.2, ..hard(Volume::Sphere { radius: 1.0 }) };
        // Point 1 is 0.1 inside: half way through the fade.
        let out = crop(&cloud(), &c);
        let colors = out.mesh.vertex_colors().unwrap();
        assert_eq!((out.vertex_count(), colors[0][3]), (2, 1.0));
        assert!((colors[1][3] - 0.5).abs() < 1e-5);
        let s = crop(&splats(), &c).splats.unwrap();
        assert_eq!((s.len(), s.opacities[0]), (2, 0.8));
        assert!((s.opacities[1] - 0.4).abs() < 1e-5);
        // Inverted, the fade is on the outer side.
        let out = crop(&cloud(), &Crop { invert: true, center: [-0.1, 0.0, 0.0], ..c });
        assert_eq!(out.vertex_count(), 3);
        assert_eq!(out.mesh.color(1)[3], 1.0);
        let near = crop(&cloud(), &Crop { invert: true, center: [-0.2, 0.0, 0.0], ..c });
        assert!((near.mesh.color(0)[3] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn the_node_crops_a_mesh_into_points() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_crop");
        link(&mut g, source, n, "input");
        param(&mut g, n, "shape", ParamValue::Int(PLANE));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let first = e.geometry(n).unwrap().clone();
        assert!(first.mesh.is_point_cloud());
        assert!(first.vertex_count() > 0);
        assert!(points::positions(&first).iter().all(|p| p[1] >= 0.0));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(std::rc::Rc::ptr_eq(&first, e.geometry(n).unwrap()));
        param(&mut g, n, "center", ParamValue::Vec3([0.0, 10.0, 0.0]));
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert_eq!(e.geometry(n).unwrap().vertex_count(), 0);
    }

    /// `cargo test --release -p projekt-engine --lib points_crop::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million() {
        let at = |i: usize| std::array::from_fn(|k| points::point_random(k as u64, i as u64) * 2.0 - 1.0);
        let vertices = (0..1_000_000).map(|i| Vertex { position: at(i), ..Default::default() }).collect();
        let mut s = SplatCloud::new(3);
        for i in 0..1_000_000 {
            s.push(at(i), [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[0.0; 45]);
        }
        let inputs = [("points", Geometry::from_mesh(Mesh::points(vertices, None))), ("splats (degree 3)", Geometry::from_splats(s))];
        let c = Crop { fade_width: 0.2, ..hard(Volume::Box { axes: box_axes([10.0, 20.0, 30.0]), half: [0.8; 3] }) };
        for (name, g) in inputs {
            let start = std::time::Instant::now();
            for _ in 0..20 {
                std::hint::black_box(crop(&g, &c));
            }
            println!("crop 1M {name}: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
        }
    }
}
