//! Tests of the cast shadows of `texture.render3d`: a reference image of a cube on a plane
//! lit by a shadow casting sun, a scene without shadows rendered exactly as before the shadows
//! existed, the spot lights, the per object flags and the cost of the shadow passes.
//!
//! The references live in `assets/tests/`. `PROJEKT_UPDATE_REFERENCES=1` rewrites them from the
//! current render instead of comparing (then check the new images before committing them).

use std::path::PathBuf;

use crate::Engine;
use crate::tests::*;
use projekt_graph::{Graph, History, NodeId, ParamValue};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 72;

fn reference_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/tests").join(name)
}

/// Pixels of `image` farther than `tolerance` (on any channel) from the reference `name`, or
/// `None` when the reference was just rewritten (`PROJEKT_UPDATE_REFERENCES=1`).
fn differences_from_reference(image: &image::RgbaImage, name: &str, tolerance: u8) -> Option<usize> {
    let path = reference_path(name);
    if std::env::var("PROJEKT_UPDATE_REFERENCES").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image.save(&path).unwrap();
        eprintln!("reference rewritten: {}", path.display());
        return None;
    }
    let reference = image::open(&path).unwrap_or_else(|e| panic!("reference {}: {e}", path.display())).to_rgba8();
    assert_eq!(reference.dimensions(), image.dimensions(), "size of the reference {name}");
    Some(
        reference
            .pixels()
            .zip(image.pixels())
            .filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > tolerance))
            .count(),
    )
}

pub(super) struct Scene {
    pub render: NodeId,
    pub cube_material: NodeId,
    pub plane_material: NodeId,
    pub sun: NodeId,
    pub lamp: NodeId,
}

/// A unit cube resting on a 6 x 6 plane, an ambient light, a sun from the upper left and a point
/// light, seen from above at three quarters. Only parameters that existed before the shadows:
/// the scene renders the same with and without them.
pub(super) fn cube_on_plane(g: &mut History) -> Scene {
    let plane = add_node(g, "geometry.plane");
    param(g, plane, "width", ParamValue::Float(6.0));
    param(g, plane, "depth", ParamValue::Float(6.0));
    let plane_material = add_node(g, "geometry.material");
    link(g, plane, plane_material, "geometry");
    param(g, plane_material, "color", ParamValue::Color([0.8, 0.8, 0.8, 1.0]));
    param(g, plane_material, "roughness", ParamValue::Float(1.0));

    let cube = add_node(g, "geometry.cube");
    let lift = add_node(g, "geometry.transform");
    link(g, cube, lift, "input");
    param(g, lift, "position_y", ParamValue::Float(0.5));
    let cube_material = add_node(g, "geometry.material");
    link(g, lift, cube_material, "geometry");
    param(g, cube_material, "color", ParamValue::Color([0.9, 0.3, 0.2, 1.0]));
    param(g, cube_material, "roughness", ParamValue::Float(0.3));

    let ambient = add_node(g, "geometry.light");
    param(g, ambient, "type", ParamValue::Int(0));
    param(g, ambient, "intensity", ParamValue::Float(0.15));
    let sun = add_node(g, "geometry.light");
    param(g, sun, "type", ParamValue::Int(1));
    param(g, sun, "direction", ParamValue::Vec3([-0.6, -1.0, -0.3]));
    param(g, sun, "intensity", ParamValue::Float(0.9));
    let lamp = add_node(g, "geometry.light");
    param(g, lamp, "type", ParamValue::Int(2));
    param(g, lamp, "position", ParamValue::Vec3([-2.0, 1.5, 2.0]));
    param(g, lamp, "color", ParamValue::Color([0.3, 0.4, 1.0, 1.0]));
    param(g, lamp, "range", ParamValue::Float(3.0));

    let render = add_node(g, "texture.render3d");
    param(g, render, "halo", ParamValue::Float(0.0));
    param(g, render, "azimuth", ParamValue::Float(30.0));
    param(g, render, "elevation", ParamValue::Float(35.0));
    param(g, render, "distance", ParamValue::Float(7.0));
    param(g, render, "background", ParamValue::Color([0.05, 0.05, 0.08, 1.0]));
    link(g, plane_material, render, "object1");
    link(g, cube_material, render, "object2");
    link(g, ambient, render, "light1");
    link(g, sun, render, "light2");
    link(g, lamp, render, "light3");
    Scene { render, cube_material, plane_material, sun, lamp }
}

fn render(e: &mut Engine, g: &History, node: NodeId, time: f32) -> image::RgbaImage {
    e.evaluate(g.graph(), time, &[node]).unwrap();
    assert_eq!(e.error(node), None);
    e.read_rgba8(node).unwrap()
}

fn scene_engine() -> Option<TestEngine> {
    let mut e = engine()?;
    e.set_resolution(WIDTH, HEIGHT);
    Some(e)
}

/// The lights do not cast shadows by default: a scene of before the shadows renders exactly as
/// it did (the reference was rendered by the code without shadows), with and without MSAA.
#[test]
fn a_scene_without_shadows_renders_exactly_as_before() {
    let Some(mut e) = scene_engine() else { return };
    // The references come from a hardware adapter: a software rasterizer (lavapipe in CI)
    // rounds some edge pixels differently, so the exact comparison only holds on hardware.
    if crate::headless::adapter_is_software() {
        eprintln!("exact reference not checked: software adapter");
        return;
    }
    for (msaa, name) in [(0, "render3d_no_shadows.png"), (1, "render3d_no_shadows_msaa.png")] {
        let mut g = History::new(Graph::new());
        let scene = cube_on_plane(&mut g);
        param(&mut g, scene.render, "msaa", ParamValue::Int(msaa));
        let image = render(&mut e, &g, scene.render, 0.0);
        if let Some(different) = differences_from_reference(&image, name, 0) {
            assert_eq!(different, 0, "{name}: pixels differ from the render without shadows");
        }
    }
}

/// Pixels of `b` darker than `a` by more than `by` (on the sum of the channels).
fn darker(a: &image::RgbaImage, b: &image::RgbaImage, by: i32) -> usize {
    let sum = |p: &image::Rgba<u8>| p.0[..3].iter().map(|&c| i32::from(c)).sum::<i32>();
    a.pixels().zip(b.pixels()).filter(|(x, y)| sum(x) - sum(y) > by).count()
}

/// Pixels that differ by more than `tolerance` on a channel.
fn differing(a: &image::RgbaImage, b: &image::RgbaImage, tolerance: u8) -> usize {
    a.pixels().zip(b.pixels()).filter(|(x, y)| x.0.iter().zip(y.0).any(|(p, q)| p.abs_diff(q) > tolerance)).count()
}

/// A cube on a plane, the sun casting its shadow: compared to a reference image (tolerant: the
/// GPUs round differently), and darker than the same scene without shadows where the shadow is.
#[test]
fn the_cube_casts_its_shadow_on_the_plane() {
    let Some(mut e) = scene_engine() else { return };
    let mut g = History::new(Graph::new());
    let scene = cube_on_plane(&mut g);
    // From behind the cube: its shadow falls towards the camera.
    param(&mut g, scene.sun, "direction", ParamValue::Vec3([-0.5, -1.0, 0.9]));
    let without = render(&mut e, &g, scene.render, 0.0);
    param(&mut g, scene.sun, "cast_shadows", ParamValue::Bool(true));
    let with = render(&mut e, &g, scene.render, 0.0);
    let shadowed = darker(&without, &with, 60);
    assert!(shadowed > 100, "the shadow of the cube darkens the plane: {shadowed} pixels");
    assert_eq!(darker(&with, &without, 3), 0, "a shadow never brightens");
    if let Some(different) = differences_from_reference(&with, "render3d_shadow_cube_on_plane.png", 12) {
        let allowed = (WIDTH * HEIGHT) as usize / 100;
        assert!(different <= allowed, "{different} pixels differ from the reference (at most {allowed})");
    }
}

/// An object that does not cast leaves no shadow; an object that does not receive is not darkened.
#[test]
fn the_material_chooses_what_casts_and_what_receives() {
    let Some(mut e) = scene_engine() else { return };
    let mut g = History::new(Graph::new());
    let scene = cube_on_plane(&mut g);
    // The plane casts nothing: the cube is the only caster.
    param(&mut g, scene.plane_material, "cast_shadows", ParamValue::Bool(false));
    let without = render(&mut e, &g, scene.render, 0.0);
    param(&mut g, scene.sun, "cast_shadows", ParamValue::Bool(true));
    let with = render(&mut e, &g, scene.render, 0.0);
    assert!(darker(&without, &with, 60) > 10, "the cube casts a shadow");
    for (material, flag) in [(scene.cube_material, "cast_shadows"), (scene.plane_material, "receive_shadows")] {
        param(&mut g, material, flag, ParamValue::Bool(false));
        let image = render(&mut e, &g, scene.render, 0.0);
        assert_eq!(darker(&without, &image, 6), 0, "{flag} off: no shadow on the plane");
        assert!(differing(&without, &image, 2) <= 4, "{flag} off: the scene renders as without shadows");
        param(&mut g, material, flag, ParamValue::Bool(true));
    }
}

/// A spot lights a disc of the plane under it, and the cube in its cone casts a shadow there.
#[test]
fn a_spot_light_lights_its_cone_and_casts_shadows() {
    let Some(mut e) = scene_engine() else { return };
    let mut g = History::new(Graph::new());
    let scene = cube_on_plane(&mut g);
    // The spot replaces the point light, the sun is turned off.
    param(&mut g, scene.sun, "intensity", ParamValue::Float(0.0));
    let without_spot = render(&mut e, &g, scene.render, 0.0);
    param(&mut g, scene.lamp, "type", ParamValue::Int(3));
    // Behind the cube: its shadow falls towards the camera.
    param(&mut g, scene.lamp, "position", ParamValue::Vec3([-1.0, 4.0, -1.5]));
    param(&mut g, scene.lamp, "direction", ParamValue::Vec3([0.25, -1.0, 0.4]));
    param(&mut g, scene.lamp, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
    param(&mut g, scene.lamp, "range", ParamValue::Float(20.0));
    param(&mut g, scene.lamp, "spot_angle", ParamValue::Float(25.0));
    let lighted = render(&mut e, &g, scene.render, 0.0);
    let in_cone = darker(&lighted, &without_spot, 60);
    let total = (WIDTH * HEIGHT) as usize;
    assert!(in_cone > 300 && in_cone < total / 2, "the spot lights a part of the scene only: {in_cone} pixels");
    param(&mut g, scene.lamp, "cast_shadows", ParamValue::Bool(true));
    let shadowed = render(&mut e, &g, scene.render, 0.0);
    let shade = darker(&lighted, &shadowed, 60);
    assert!(shade > 50, "the cube shades the cone: {shade} pixels");
    assert_eq!(darker(&shadowed, &lighted, 3), 0, "a shadow never brightens");
}

mod direct {
    //! Renders of geometries built in code, through a renderer kept between frames.
    use std::rc::Rc;

    use super::super::Render3d;
    use super::super::tests::render_geometries_with;
    use super::differing;
    use crate::deform::{Deformer, Wave, WaveShape};
    use crate::geometry::{Geometry, Instance, cube, plane, translation};
    use crate::material::{Light, LightKind, Material, ShadowSettings};
    use crate::render3d::Camera;
    use crate::tests::*;

    fn camera() -> Camera {
        Camera::orbit([0.0, 0.5, 0.0], 7.0, 30.0, 35.0, 45.0, 128.0 / 72.0)
    }

    fn lights(direction: [f32; 3]) -> Vec<Light> {
        let shadow = ShadowSettings { cast: true, ..Default::default() };
        vec![
            Light { kind: LightKind::Ambient, color: [0.15; 3], ..Default::default() },
            Light { kind: LightKind::Directional, color: [0.9; 3], direction, shadow, ..Default::default() },
        ]
    }

    const SUN: [f32; 3] = [-0.6, -1.0, -0.3];

    fn instance(position: [f32; 3]) -> Instance {
        Instance { matrix: translation(position), ..Instance::identity() }
    }

    fn ground() -> Rc<Geometry> {
        Rc::new(Geometry::with_instances(Rc::new(plane(6.0, 6.0, 8, 8)), vec![Instance::identity()]))
    }

    fn cubes(positions: &[[f32; 3]]) -> Rc<Geometry> {
        Rc::new(Geometry::with_instances(Rc::new(cube([1.0; 3], 1)), positions.iter().map(|&p| instance(p)).collect::<Vec<_>>()))
    }

    fn draw(renderer: &mut Render3d, e: &crate::Engine, objects: &[Rc<Geometry>], lights: &[Light]) -> image::RgbaImage {
        render_geometries_with(e, renderer, objects, lights, &camera(), 1)
    }

    /// The copies of an instanced object cast the shadows of as many separate objects.
    #[test]
    fn instances_cast_one_shadow_each() {
        let Some(e) = engine() else { return };
        let positions = [[-1.5, 0.5, 0.0], [0.0, 0.5, 1.0], [1.5, 0.5, -0.5]];
        let instanced = draw(&mut Render3d::default(), &e, &[ground(), cubes(&positions)], &lights(SUN));
        let separate: Vec<Rc<Geometry>> = std::iter::once(ground()).chain(positions.iter().map(|p| cubes(&[*p]))).collect();
        let apart = draw(&mut Render3d::default(), &e, &separate, &lights(SUN));
        assert!(differing(&instanced, &apart, 2) <= 4, "{} pixels differ", differing(&instanced, &apart, 2));
        let alone = draw(&mut Render3d::default(), &e, &[ground(), cubes(&positions[..1])], &lights(SUN));
        assert!(differing(&instanced, &alone, 20) > 100, "the other copies cast shadows too");
    }

    /// A material shader changes the colors, not the shadow: the caster runs the same vertex
    /// shader, its shadow is that of the plain object.
    #[test]
    fn a_material_shader_casts_the_shadow_of_its_geometry() {
        let Some(e) = engine() else { return };
        let plain = draw(&mut Render3d::default(), &e, &[ground(), cubes(&[[0.0, 0.5, 0.0]])], &lights(SUN));
        let shaded = cubes(&[[0.0, 0.5, 0.0]]);
        let material = Material { shader: Some("fn material(s: Surface) -> Surface {\n    var t = s;\n    return t;\n}".into()), ..Default::default() };
        let shaded = Rc::new(shaded.with_material(material));
        let image = draw(&mut Render3d::default(), &e, &[ground(), shaded], &lights(SUN));
        assert!(differing(&plain, &image, 2) <= 4, "{} pixels differ", differing(&plain, &image, 2));
    }

    /// A deformer run in the vertex shader moves the shadow with the object: a wave that shifts
    /// every vertex by 1.5 along X casts the shadow of the cube placed there by its instance.
    #[test]
    fn gpu_deformers_move_the_shadow() {
        let Some(e) = engine() else { return };
        let shift = Deformer::Wave(Wave {
            shape: WaveShape::Plane,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            direction: [1.0, 0.0, 0.0],
            wavelength: 1.0e6,
            phase: std::f32::consts::FRAC_PI_2,
            speed: 0.0,
            amplitude: 1.5,
            attenuation: 0.0,
            impulse: false,
            ring_width: 1.0,
            time: 0.0,
        });
        let base = cubes(&[[0.0, 0.5, 0.0]]);
        let deformed = Rc::new(base.with_deformer(base.mesh.clone(), shift));
        let moved = draw(&mut Render3d::default(), &e, &[ground(), deformed], &lights(SUN));
        let placed = draw(&mut Render3d::default(), &e, &[ground(), cubes(&[[1.5, 0.5, 0.0]])], &lights(SUN));
        let unmoved = draw(&mut Render3d::default(), &e, &[ground(), base], &lights(SUN));
        assert!(differing(&moved, &placed, 4) <= 12, "{} pixels differ", differing(&moved, &placed, 4));
        assert!(differing(&moved, &unmoved, 20) > 100, "the deformer moves the cube and its shadow");
    }

    /// The maps are drawn once, then kept while the lights and the casters do not change.
    #[test]
    fn the_shadow_maps_are_drawn_again_only_when_something_changes() {
        let Some(e) = engine() else { return };
        let mut renderer = Render3d::default();
        let objects = [ground(), cubes(&[[0.0, 0.5, 0.0]])];
        let first = draw(&mut renderer, &e, &objects, &lights(SUN));
        assert_eq!(renderer.shadows.passes_drawn, 1);
        let again = draw(&mut renderer, &e, &objects, &lights(SUN));
        assert_eq!(renderer.shadows.passes_drawn, 0, "nothing changed: the map is kept");
        assert_eq!(differing(&first, &again, 0), 0, "the kept map gives the same image");
        draw(&mut renderer, &e, &objects, &lights([-0.5, -1.0, -0.3]));
        assert_eq!(renderer.shadows.passes_drawn, 1, "the light turned: drawn again");
        let moved = [objects[0].clone(), cubes(&[[0.5, 0.5, 0.0]])];
        draw(&mut renderer, &e, &moved, &lights([-0.5, -1.0, -0.3]));
        assert_eq!(renderer.shadows.passes_drawn, 1, "another caster: drawn again");
        draw(&mut renderer, &e, &moved, &lights([-0.5, -1.0, -0.3]));
        assert_eq!(renderer.shadows.passes_drawn, 0);
        let maps = renderer.shadows.maps.iter().flatten().count();
        let no_shadow = vec![Light { kind: LightKind::Directional, color: [1.0; 3], direction: SUN, ..Default::default() }];
        draw(&mut renderer, &e, &moved, &no_shadow);
        assert_eq!((maps, renderer.shadows.maps.iter().flatten().count()), (1, 0), "the maps are freed without shadows");
    }
}

/// Cost of the shadow passes in 1080p: a sun and a spot, 2048 texel maps, a hundred instanced
/// cubes, the sun turning on every frame (the maps are drawn again each time). No budget on a
/// software adapter.
#[test]
fn shadow_cost_in_1080p() {
    use std::time::Duration;
    let Some(mut e) = exclusive_engine() else { return };
    if !e.gpu_timing_available() {
        eprintln!("test skipped: GPU timing queries unavailable");
        return;
    }
    e.set_resolution(1920, 1080);
    let mut g = History::new(Graph::new());
    let scene = cube_on_plane(&mut g);
    let cube = add_node(&mut g, "geometry.cube");
    param(&mut g, cube, "size_x", ParamValue::Float(0.2));
    param(&mut g, cube, "size_y", ParamValue::Float(0.2));
    param(&mut g, cube, "size_z", ParamValue::Float(0.2));
    let copies = add_node(&mut g, "geometry.instances");
    link(&mut g, cube, copies, "input");
    param(&mut g, copies, "grid_x", ParamValue::Int(10));
    param(&mut g, copies, "grid_z", ParamValue::Int(10));
    param(&mut g, copies, "spacing", ParamValue::Float(0.5));
    link(&mut g, copies, scene.render, "object3");
    for light in [scene.sun, scene.lamp] {
        param(&mut g, light, "cast_shadows", ParamValue::Bool(true));
        param(&mut g, light, "shadow_resolution", ParamValue::Int(2));
    }
    param(&mut g, scene.lamp, "type", ParamValue::Int(3));
    param(&mut g, scene.lamp, "position", ParamValue::Vec3([0.0, 4.0, 0.0]));
    param(&mut g, scene.lamp, "direction", ParamValue::Vec3([0.0, -1.0, 0.0]));
    let o = add_node(&mut g, "output.screen");
    link(&mut g, scene.render, o, "input");
    for i in 0..30 {
        param(&mut g, scene.sun, "direction", ParamValue::Vec3([-0.6 + i as f32 * 0.001, -1.0, -0.3]));
        e.evaluate(g.graph(), 0.0, &[o]).unwrap();
        let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
    }
    // The last frame too draws the maps again.
    param(&mut g, scene.sun, "direction", ParamValue::Vec3([-0.5, -1.0, -0.3]));
    e.evaluate(g.graph(), 0.0, &[o]).unwrap();
    assert_eq!(e.error(scene.render), None);
    let cost = e.gpu_cost(scene.render).expect("render cost measured");
    eprintln!("texture.render3d with two shadow maps in 1920x1080: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
    if crate::headless::adapter_is_software() {
        eprintln!("budget not checked: software adapter");
        return;
    }
    assert!(cost < Duration::from_millis(16), "shadows too slow in 1080p: {cost:?}");
}

/// The cube carried by one particle instead: lit the same, and it casts its shadow.
#[test]
fn a_mesh_per_particle_casts_and_receives_shadows() {
    let Some(mut e) = engine() else { return };
    e.set_resolution(WIDTH, HEIGHT);
    let mut g = History::new(Graph::new());
    let scene = cube_on_plane(&mut g);
    param(&mut g, scene.sun, "cast_shadows", ParamValue::Bool(true));
    let mut render = |g: &History, time: f32| {
        e.evaluate(g.graph(), time, &[scene.render]).unwrap();
        assert_eq!(e.error(scene.render), None);
        e.read_rgba8(scene.render).unwrap()
    };
    let direct = render(&g, 0.0);

    let cube = add_node(&mut g, "geometry.cube");
    let particles = add_node(&mut g, "geometry.particles");
    for (p, v) in [("rate", 0.0), ("burst", 1.0), ("life", 100.0), ("life_random", 0.0), ("speed", 0.0), ("gravity_y", 0.0), ("noise_strength", 0.0), ("size", 1.0), ("size_random", 0.0), ("size_end", 1.0), ("fade_in", 0.0), ("fade_out", 0.0)] {
        param(&mut g, particles, p, ParamValue::Float(v));
    }
    param(&mut g, particles, "burst_count", ParamValue::Int(1));
    param(&mut g, particles, "shape", ParamValue::Int(0));
    param(&mut g, particles, "color", ParamValue::Color([1.0; 4]));
    link(&mut g, cube, particles, "instance");
    let lift = add_node(&mut g, "geometry.transform");
    link(&mut g, particles, lift, "input");
    param(&mut g, lift, "position_y", ParamValue::Float(0.5));
    // The material of the cube, on the particles.
    let material = add_node(&mut g, "geometry.material");
    link(&mut g, lift, material, "geometry");
    param(&mut g, material, "color", ParamValue::Color([0.9, 0.3, 0.2, 1.0]));
    param(&mut g, material, "roughness", ParamValue::Float(0.3));
    unlink(&mut g, scene.cube_material, scene.render, "object2");
    link(&mut g, material, scene.render, "object2");

    let carried = render(&g, 0.1);
    let differs = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 24)).count()
    };
    // The maps are fitted to another box: the edges of the shadow may move by a texel.
    assert!(differs(&direct, &carried) < 80, "{} pixels differ from the cube", differs(&direct, &carried));
    param(&mut g, scene.sun, "cast_shadows", ParamValue::Bool(false));
    let flat = render(&g, 0.2);
    assert!(differs(&carried, &flat) > 15, "{} pixels in the shadow", differs(&carried, &flat));
    // Shadows, environment and gradient at once: the most textures of the particle pipeline.
    param(&mut g, scene.sun, "cast_shadows", ParamValue::Bool(true));
    let sky = add_node(&mut g, "texture.gradient");
    link(&mut g, sky, scene.render, "environment");
    link(&mut g, sky, particles, "gradient");
    render(&g, 0.3);
}
