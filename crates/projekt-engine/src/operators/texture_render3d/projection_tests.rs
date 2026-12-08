//! Tests of the panoramic projections of `texture.render3d`: a scene of colored landmarks around
//! the camera, each of which must land at its place in the image.

use std::rc::Rc;

use projekt_graph::{Graph, History, NodeId, ParamValue, TextureFormat};

use super::tests::{render_scene, splat};
use super::{Render3d, Role, Settings, face_cameras, face_size, role_bytes};
use crate::Engine;
use crate::geometry::Geometry;
use crate::operators::texture_projection::{CUBE_FACES, Projection};
use crate::render3d::Camera;
use crate::tests::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const NOTHING: [u8; 4] = [0, 0, 0, 0];

/// Positions and colors of the landmarks around the origin: in front (-Z), right, behind, left,
/// above and below.
const LANDMARKS: [([f32; 3], [u8; 4]); 6] = [
    ([0.0, 0.0, -5.0], RED),
    ([5.0, 0.0, 0.0], GREEN),
    ([0.0, 0.0, 5.0], BLUE),
    ([-5.0, 0.0, 0.0], YELLOW),
    ([0.0, 5.0, 0.0], MAGENTA),
    ([0.0, -5.0, 0.0], CYAN),
];

/// A render of the landmarks seen from the origin, looking towards -Z, without lights nor halo.
fn landmarks(g: &mut History, projection: Projection) -> NodeId {
    let r = add_node(g, "texture.render3d");
    for (name, value) in [("azimuth", 0.0), ("elevation", 0.0), ("distance", 1.0), ("target_z", -1.0), ("halo", 0.0)] {
        param(g, r, name, ParamValue::Float(value));
    }
    param(g, r, "projection", ParamValue::Int(projection as i32));
    param(g, r, "default_lighting", ParamValue::Bool(false));
    param(g, r, "msaa", ParamValue::Int(0));
    param(g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
    for (i, (position, color)) in LANDMARKS.iter().enumerate() {
        let s = add_node(g, "geometry.sphere");
        let t = add_node(g, "geometry.transform");
        link(g, s, t, "input");
        for (name, value) in ["position_x", "position_y", "position_z"].iter().zip(position) {
            param(g, t, name, ParamValue::Float(*value));
        }
        let m = add_node(g, "geometry.material");
        link(g, t, m, "geometry");
        param(g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(g, m, "emission_color", ParamValue::Color(color.map(|c| f32::from(c) / 255.0)));
        param(g, m, "emission_intensity", ParamValue::Float(1.0));
        link(g, m, r, &format!("object{}", i + 1));
    }
    r
}

fn check(e: &Engine, node: NodeId, expected: &[(u32, u32, [u8; 4])]) {
    assert_eq!(e.error(node), None);
    let image = e.read_rgba8(node).unwrap();
    for &(x, y, color) in expected {
        // The reprojection filters the faces: small landmarks are slightly softened.
        let found = image.get_pixel(x, y).0;
        let close = found.iter().zip(color).all(|(&a, b)| a.abs_diff(b) <= 24);
        assert!(close, "pixel ({x},{y}): {found:?} instead of {color:?}");
    }
}

#[test]
fn the_equirectangular_render_places_every_landmark() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let r = landmarks(&mut g, Projection::Equirectangular);
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    check(
        &e,
        r,
        &[
            (32, 18, RED),
            (48, 18, GREEN),
            // Behind: both edges of the image.
            (0, 18, BLUE),
            (63, 18, BLUE),
            (16, 18, YELLOW),
            (32, 0, MAGENTA),
            (5, 0, MAGENTA),
            (32, 35, CYAN),
            (40, 18, BLACK),
        ],
    );
}

#[test]
fn the_fisheye_render_follows_its_angle() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let r = landmarks(&mut g, Projection::Fisheye);
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    // 180 degrees: the sides on the rim of the circle of radius 18, the back out of sight.
    check(&e, r, &[(32, 18, RED), (49, 18, GREEN), (14, 18, YELLOW), (32, 0, MAGENTA), (32, 35, CYAN), (2, 2, NOTHING), (60, 18, NOTHING)]);
    // 360 degrees: the sides at half the radius, the back all around the rim.
    param(&mut g, r, "fisheye_angle", ParamValue::Float(360.0));
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    check(&e, r, &[(32, 18, RED), (41, 18, GREEN), (23, 18, YELLOW), (32, 9, MAGENTA), (32, 27, CYAN), (49, 18, BLUE), (32, 0, BLUE)]);
}

#[test]
fn the_cubemap_cross_render_has_one_face_per_cell() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let r = landmarks(&mut g, Projection::CubemapCross);
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    // 64 x 36: cells of 12 pixels, the cross starting at x = 8.
    check(
        &e,
        r,
        &[(26, 18, RED), (38, 18, GREEN), (50, 18, BLUE), (14, 18, YELLOW), (26, 6, MAGENTA), (26, 30, CYAN), (2, 18, NOTHING), (50, 2, NOTHING)],
    );
}

/// Halo and MSAA go through the faces too, and going back to the perspective gives the same
/// image as before the panorama.
#[test]
fn halo_and_msaa_work_and_the_perspective_is_unchanged_afterwards() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let r = landmarks(&mut g, Projection::Perspective);
    param(&mut g, r, "halo", ParamValue::Float(0.6));
    param(&mut g, r, "msaa", ParamValue::Int(1));
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    let before = e.read_rgba8(r).unwrap();
    param(&mut g, r, "projection", ParamValue::Int(Projection::Equirectangular as i32));
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    assert_eq!(e.error(r), None);
    let panorama = e.read_rgba8(r).unwrap();
    // The halos of the other landmarks tint the front one a little.
    let front = panorama.get_pixel(32, 18).0;
    assert!(front[0] > 230 && front[1] < 40 && front[2] < 40, "{front:?}");
    assert!(panorama.get_pixel(36, 18).0[0] > 0, "the halo spills around the front landmark");
    param(&mut g, r, "projection", ParamValue::Int(Projection::Perspective as i32));
    e.evaluate(g.graph(), 0.0, &[r]).unwrap();
    assert_eq!(e.read_rgba8(r).unwrap(), before);
}

#[test]
fn the_face_cameras_look_along_the_faces_of_the_camera() {
    // Camera on +X looking towards -X: its right is -Z.
    let camera = Camera::orbit([0.0; 3], 3.0, 90.0, 0.0, 45.0, 2.0);
    let expected = [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    for (face, direction) in face_cameras(&camera).iter().zip(expected) {
        assert_eq!((face.position, face.field_of_view, face.aspect), (camera.position, 90.0, 1.0));
        for k in 0..3 {
            assert!((face.target[k] - face.position[k] - direction[k]).abs() < 1e-5, "{face:?} {direction:?}");
        }
    }
    assert_eq!(face_cameras(&camera).len(), CUBE_FACES.len());
}

#[test]
fn the_face_cameras_follow_the_roll() {
    // Banked by 90 degrees: the up of the front face is the right of the level camera (+X).
    let camera = Camera::orbit([0.0; 3], 3.0, 0.0, 0.0, 45.0, 2.0);
    assert_eq!(camera.rolled(0.0), camera);
    let front = face_cameras(&camera.rolled(90.0))[0];
    for k in 0..3 {
        assert!((front.target[k] - front.position[k] - [0.0, 0.0, -1.0][k]).abs() < 1e-5, "{front:?}");
        assert!((front.up[k] - [1.0, 0.0, 0.0][k]).abs() < 1e-5, "{front:?}");
    }
}

#[test]
fn the_faces_follow_the_output_size() {
    let pi = std::f32::consts::PI;
    assert_eq!(face_size(Projection::CubemapCross, 2048, 1536, pi, 8192), 512);
    assert_eq!(face_size(Projection::Equirectangular, 2048, 1024, pi, 8192), 652);
    assert_eq!(face_size(Projection::Fisheye, 1024, 1024, pi, 8192), 652);
    assert_eq!(face_size(Projection::Equirectangular, 8192, 4096, pi, 2048), 2048);
    // A face without halo: depth, image and distances.
    assert_eq!(role_bytes((64, 64, TextureFormat::Rgba8, 1, false), Role::Face), 64 * 64 * (4 + 4 + 8));
    assert_eq!(role_bytes((64, 64, TextureFormat::Rgba8, 1, false), Role::Panorama), 0);
}

/// The splats are sorted and drawn per face: one behind the camera shows on the edges of the
/// equirectangular image, and a still view is not sorted again.
#[test]
fn splats_are_drawn_on_the_face_that_sees_them() {
    let Some(e) = engine() else { return };
    let cloud = splat([0.0, 0.0, 6.0], 0.6, 1.0, [1.0, 0.0, 0.0]);
    let objects = [Rc::new(Geometry::from_splats(cloud))];
    let camera = Camera::orbit([0.0, 0.0, -1.0], 1.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
    let mut renderer = Render3d::default();
    let mut render = || {
        let image = render_scene(&e, &mut renderer, &objects, &[], &camera, 1, &Default::default(), |s: &mut Settings| {
            s.projection = Projection::Equirectangular;
        });
        (image, renderer.splats.sorts)
    };
    let (image, sorts) = render();
    assert!(image.get_pixel(0, 36).0[0] > 200 && image.get_pixel(127, 36).0[0] > 200, "behind: both edges");
    assert!(image.get_pixel(64, 36).0[0] < 20, "nothing in front");
    assert_eq!(render().1, sorts, "a still view is not sorted again");
}
