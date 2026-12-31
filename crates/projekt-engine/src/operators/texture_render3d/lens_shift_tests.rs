//! Tests of the lens shift of the camera: a shifted image is the straight one slid by whole
//! pixels, whatever is drawn (meshes, points, splats, background, shadows).

use std::rc::Rc;

use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use super::Render3d;
use super::environment_tests::{environment, inputs};
use super::tests::render_scene;
use crate::geometry::{Geometry, Instance, Mesh, Vertex, cube, sphere, translation};
use crate::material::{Light, LightKind, Material, RenderMode};
use crate::render3d::Camera;
use crate::tests::*;

const SIZE: (i32, i32) = (128, 72);

/// Lit meshes, sprite points and splats of degree 1, spread well beyond the straight image.
fn scene() -> Vec<Rc<Geometry>> {
    let at = |p: [f32; 3]| Instance { matrix: translation(p), ..Instance::identity() };
    let places: Vec<Instance> = (0..9).map(|k| at([(k % 3) as f32 * 4.0 - 4.0, (k / 3) as f32 * 2.5 - 2.5, -1.0])).collect();
    let balls = Geometry::with_instances(Rc::new(sphere(0.7, 32, 16)), places).with_material(Material { color: [0.9, 0.5, 0.2, 1.0], ..Default::default() });
    let boxes = Geometry::with_instances(Rc::new(cube([0.6; 3], 1)), vec![at([-6.0, 1.0, 0.0]), at([6.0, -1.0, 0.5])]);
    let dots = (0..60)
        .map(|k| Vertex { position: [(k % 12) as f32 - 5.5, (k / 12) as f32 - 2.0, 0.6], normal: [0.0; 3], uv: [0.0; 2] })
        .collect();
    let dots = Geometry::from_mesh(Mesh::points(dots, None)).with_material(Material { mode: RenderMode::Points, point_size: 3.0, ..Default::default() });
    let mut splats = crate::splats::SplatCloud::new(1);
    let rest: Vec<f32> = (0..9).map(|k| 0.15 * (k as f32 * 1.3).sin()).collect();
    for k in 0..200 {
        let p = [(k % 20) as f32 * 0.8 - 7.6, (k / 20) as f32 * 0.7 - 3.2, 1.0 + (k % 3) as f32 * 0.3];
        splats.push(p, [0.2, 0.08, 0.05], [0.9, 0.1, 0.3, 0.2], 0.7, [0.4, (k % 7) as f32 * 0.1 - 0.3, -0.2], &rest);
    }
    let splats = Geometry::from_mesh(Mesh::points(Vec::new(), None)).with_splats(Some(Rc::new(splats)));
    [balls, boxes, dots, splats].map(Rc::new).to_vec()
}

fn camera() -> Camera {
    Camera::orbit([0.2, 0.1, 0.0], 6.0, 12.0, 8.0, 45.0, 128.0 / 72.0).rolled(5.0)
}

#[test]
fn a_shifted_image_is_the_straight_one_slid() {
    let Some(e) = engine() else { return };
    let sky = environment(&e, 64, 32, [0.1, 0.3, 1.0], [1.0, 0.2, 0.05]);
    let sun = Light { kind: LightKind::Directional, color: [1.0; 3], direction: [-0.4, -1.0, -0.7], ..Default::default() };
    let render = |camera: Camera| {
        render_scene(&e, &mut Render3d::default(), &scene(), std::slice::from_ref(&sun), &camera, 1, &inputs(&sky, 1), |s| s.fog = [0.2, 0.3, 0.4, 0.03])
    };
    // The second pair compares images that are both far from the axis of the lens.
    for (from, to) in [([0.0, 0.0], [0.25, 0.125]), ([0.0, 0.0], [-0.125, -0.5]), ([0.5, 0.5], [0.75, 0.25])] {
        let a = render(camera().shifted(from[0], from[1]));
        let b = render(camera().shifted(to[0], to[1]));
        let slide = (((to[0] - from[0]) * SIZE.0 as f32) as i32, ((to[1] - from[1]) * SIZE.1 as f32) as i32);
        let (mut compared, mut off) = (0, 0);
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                let (ax, ay) = (x + slide.0, y - slide.1);
                // The splats whose center is far out of an image are culled: not near its edges.
                if !(8..SIZE.0 - 8).contains(&ax) || !(8..SIZE.1 - 8).contains(&ay) || !(8..SIZE.0 - 8).contains(&x) || !(8..SIZE.1 - 8).contains(&y) {
                    continue;
                }
                compared += 1;
                let (p, q) = (a.get_pixel(ax as u32, ay as u32).0, b.get_pixel(x as u32, y as u32).0);
                off += usize::from((0..3).any(|k| p[k].abs_diff(q[k]) > 6));
            }
        }
        assert!(compared > 1500 && off * 100 < compared, "{from:?} to {to:?}: {off} of {compared} pixels differ");
    }
}

/// The occlusion computed with the shift of the render looks like the one of the straight image,
/// and not without it.
#[test]
fn the_ssao_follows_the_shift_of_the_render() {
    let Some(mut e) = engine() else { return };
    e.set_resolution(128, 72);
    let mut g = History::new(Graph::new());
    let float = |g: &mut History, n: NodeId, name: &str, v: f32| param(g, n, name, ParamValue::Float(v));
    let floor = add_node(&mut g, "geometry.cube");
    let wall = add_node(&mut g, "geometry.cube");
    for (n, size) in [(floor, [12.0, 0.1, 8.0]), (wall, [12.0, 8.0, 0.1])] {
        for (name, v) in ["size_x", "size_y", "size_z"].into_iter().zip(size) {
            float(&mut g, n, name, v);
        }
    }
    let place = add_node(&mut g, "geometry.transform");
    link(&mut g, wall, place, "input");
    float(&mut g, place, "position_y", 4.0);
    float(&mut g, place, "position_z", -4.0);
    let r = add_node(&mut g, "texture.render3d");
    param(&mut g, r, "msaa", ParamValue::Int(0));
    link(&mut g, floor, r, "object1");
    link(&mut g, place, r, "object2");
    let ao = add_node(&mut g, "texture.ssao");
    g.apply(Command::Connect { from: (r, "depth".into()), to: (ao, "depth".into()) }).unwrap();
    for (name, v) in [("azimuth", 0.0), ("elevation", 25.0), ("distance", 10.0), ("halo", 0.0)] {
        float(&mut g, r, name, v);
    }
    for n in [r, ao] {
        float(&mut g, n, "near", 1.0);
        float(&mut g, n, "far", 30.0);
    }
    float(&mut g, ao, "radius", 1.5);
    param(&mut g, ao, "samples", ParamValue::Int(32));
    let mut image = |g: &History, time: f32| {
        e.evaluate(g.graph(), time, &[ao]).unwrap();
        assert_eq!((e.error(r), e.error(ao)), (None, None));
        e.read_rgba8(ao).unwrap()
    };
    let straight = image(&g, 0.0);
    float(&mut g, r, "shift_y", 0.5);
    let ignored = image(&g, 0.1);
    float(&mut g, ao, "shift_y", 0.5);
    let followed = image(&g, 0.2);
    // The rows 40 to 66 of the shifted image are the rows 4 to 30 of the straight one.
    let gap = |img: &image::RgbaImage| -> u32 {
        (40..66).flat_map(|y| (8..120).map(move |x| (x, y))).map(|(x, y)| u32::from(img.get_pixel(x, y).0[0].abs_diff(straight.get_pixel(x, y - 36).0[0]))).sum()
    };
    let (good, bad) = (gap(&followed), gap(&ignored));
    assert!(good * 2 < bad, "followed {good}, ignored {bad}");
}
