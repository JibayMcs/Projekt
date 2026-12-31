//! Tests of the image based lighting of `texture.render3d` (see `environment.rs`): renders of
//! geometries built in code, through a renderer kept between frames.

use std::collections::BTreeMap;
use std::rc::Rc;

use projekt_graph::TextureFormat;

use super::tests::render_scene;
use super::{Render3d, Settings, object_source};
use crate::geometry::{Geometry, Instance, cube, sphere, translation};
use crate::material::{Light, LightKind, Material, RenderMode, ShaderKind};
use crate::operator::{Input, NodeTexture};
use crate::render3d::Camera;
use crate::tests::*;

const SKY: [f32; 3] = [0.1, 0.3, 1.0];
const GROUND: [f32; 3] = [1.0, 0.2, 0.05];

/// Equirectangular environment of `w` x `h` texels: `top` above the horizon, `bottom` below.
pub(super) fn environment(e: &crate::Engine, w: u32, h: u32, top: [f32; 3], bottom: [f32; 3]) -> NodeTexture {
    let texture = e.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("test.environment"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let texels: Vec<u16> = (0..w * h)
        .flat_map(|k| {
            let c = if k / w < h / 2 { top } else { bottom };
            [c[0], c[1], c[2], 1.0].map(crate::splat_render::f32_to_f16)
        })
        .collect();
    e.queue().write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * w), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    let view = texture.create_view(&Default::default());
    NodeTexture { texture, view, width: w, height: h, format: TextureFormat::Rgba16Float }
}

pub(super) fn inputs(environment: &NodeTexture, version: u64) -> BTreeMap<String, Input> {
    let input = Input { texture: Some(environment.clone()), version, ..Default::default() };
    BTreeMap::from([("environment".to_string(), input)])
}

fn camera(azimuth: f32) -> Camera {
    Camera::orbit([0.0; 3], 4.0, azimuth, 0.0, 45.0, 128.0 / 72.0)
}

fn ball(material: Material) -> Rc<Geometry> {
    Rc::new(Geometry::with_instances(Rc::new(sphere(1.0, 64, 32)), vec![Instance::identity()]).with_material(material))
}

fn rgb(img: &image::RgbaImage, x: u32, y: u32) -> [i32; 3] {
    let p = img.get_pixel(x, y).0;
    [p[0] as i32, p[1] as i32, p[2] as i32]
}

/// Without an environment, the object module has none of its code: the scenes render as before.
/// And an environment of intensity 0 without its background leaves every pixel of a lit scene
/// as it is without the environment (lights, roughness, metal and instances included).
#[test]
fn without_environment_the_render_is_unchanged() {
    for mode in [RenderMode::Surface, RenderMode::Wireframe, RenderMode::Points] {
        for kind in [ShaderKind::Surface, ShaderKind::Color] {
            let source = object_source(None, kind, mode, true);
            assert!(!source.contains("env_") && !source.contains("environment_uv"), "{mode:?} {kind:?}");
            assert!(!source.contains("/*"), "a marker is left in the module ({mode:?} {kind:?})");
        }
    }

    let Some(e) = engine() else { return };
    let lights = [
        Light { kind: LightKind::Ambient, color: [0.2; 3], ..Default::default() },
        Light { kind: LightKind::Directional, color: [0.9, 0.85, 0.8], direction: [-0.4, -0.7, -0.6], ..Default::default() },
        Light { kind: LightKind::Point, color: [0.0, 0.6, 0.9], position: [2.0, 1.0, 2.0], range: 3.0, ..Default::default() },
    ];
    let cubes = Geometry::with_instances(
        Rc::new(cube([0.6; 3], 1)),
        vec![
            Instance { matrix: translation([-1.6, 0.0, 0.0]), ..Instance::identity() },
            Instance { matrix: translation([1.6, 0.3, 0.0]), ..Instance::identity() },
        ],
    );
    let objects = [
        ball(Material { color: [0.8, 0.5, 0.3, 1.0], roughness: 0.2, metallic: 0.7, ..Default::default() }),
        Rc::new(cubes.with_material(Material { color: [0.3, 0.9, 0.4, 1.0], roughness: 0.8, ..Default::default() })),
    ];
    let without = render_scene(&e, &mut Render3d::default(), &objects, &lights, &camera(20.0), 1, &Default::default(), |_| {});
    let sky = environment(&e, 64, 32, SKY, GROUND);
    let unlit = render_scene(&e, &mut Render3d::default(), &objects, &lights, &camera(20.0), 1, &inputs(&sky, 1), |s: &mut Settings| {
        s.environment = 0.0;
        s.environment_background = false;
    });
    assert!(without.pixels().filter(|p| p.0 != [0, 0, 0, 255]).count() > 1000, "the scene is drawn");
    let differing = without.pixels().zip(unlit.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "{differing} pixels differ");
}

/// A mirror sphere shows the sky on its upper half and the ground on its lower half, the
/// background shows the environment (or the background color once hidden), and a metal tints
/// its reflections with its color.
#[test]
fn a_metallic_sphere_reflects_the_environment() {
    let Some(e) = engine() else { return };
    let sky = environment(&e, 64, 32, SKY, GROUND);
    let mirror = ball(Material { color: [1.0; 4], roughness: 0.0, metallic: 1.0, ..Default::default() });
    let img = render_scene(&e, &mut Render3d::default(), &[mirror], &[], &camera(0.0), 1, &inputs(&sky, 1), |_| {});
    // Rows 36 +- 12: the normal leans 35 degrees up or down, the reflection 70 degrees.
    let (up, down) = (rgb(&img, 64, 24), rgb(&img, 64, 48));
    assert!(up[2] > up[0] + 100, "the upper half reflects the sky: {up:?}");
    assert!(down[0] > down[2] + 100, "the lower half reflects the ground: {down:?}");
    // A metal mirror reflects almost all the light: the sky blue comes back nearly whole.
    assert!(up[2] > 200, "{up:?}");
    assert!(rgb(&img, 2, 2)[2] > 200 && rgb(&img, 2, 2)[0] < 60, "the sky is the background: {:?}", rgb(&img, 2, 2));
    assert!(rgb(&img, 2, 69)[0] > 200, "the ground below the horizon: {:?}", rgb(&img, 2, 69));

    // Hidden background: the background color, the reflections stay.
    let hidden = render_scene(&e, &mut Render3d::default(), &[ball(Material { color: [1.0; 4], roughness: 0.0, metallic: 1.0, ..Default::default() })], &[], &camera(0.0), 1, &inputs(&sky, 1), |s: &mut Settings| s.environment_background = false);
    assert_eq!(rgb(&hidden, 2, 2), [0, 0, 0]);
    assert_eq!(rgb(&hidden, 64, 24), up);

    // A gold metal: the blue of the sky is mostly absorbed.
    let gold = ball(Material { color: [1.0, 0.8, 0.1, 1.0], roughness: 0.0, metallic: 1.0, ..Default::default() });
    let img = render_scene(&e, &mut Render3d::default(), &[gold], &[], &camera(0.0), 1, &inputs(&sky, 1), |_| {});
    assert!(rgb(&img, 64, 24)[2] < up[2] / 3, "gold tints the sky: {:?}", rgb(&img, 64, 24));
}

/// The roughness spreads the reflection: across the horizon of a rough metal sphere the colors
/// change more slowly than on a mirror. A matte dielectric is lit by the irradiance: bluish on
/// top, reddish below.
#[test]
fn roughness_blurs_the_reflection_and_diffuse_follows_the_irradiance() {
    let Some(e) = engine() else { return };
    let sky = environment(&e, 64, 32, SKY, GROUND);
    let contrast = |roughness: f32| {
        let m = Material { color: [1.0; 4], roughness, metallic: 1.0, ..Default::default() };
        let img = render_scene(&e, &mut Render3d::default(), &[ball(m)], &[], &camera(0.0), 1, &inputs(&sky, 1), |_| {});
        // Just above and just below the middle row (the reflection crosses the horizon there).
        let (a, b) = (rgb(&img, 64, 33), rgb(&img, 64, 39));
        (a[2] - a[0]) - (b[2] - b[0])
    };
    let (sharp, rough) = (contrast(0.0), contrast(0.8));
    assert!(sharp > rough + 60, "mirror {sharp}, rough {rough}");

    let matte = ball(Material { color: [1.0; 4], roughness: 1.0, metallic: 0.0, ..Default::default() });
    let img = render_scene(&e, &mut Render3d::default(), &[matte], &[], &camera(0.0), 1, &inputs(&sky, 1), |_| {});
    let (top, bottom) = (rgb(&img, 64, 18), rgb(&img, 64, 54));
    assert!(top[2] > top[0] && bottom[0] > bottom[2], "top {top:?}, bottom {bottom:?}");
    assert!(top[2] > 60 && bottom[0] > 60, "top {top:?}, bottom {bottom:?}");
}

/// The rotation turns the environment around the vertical axis, for the background and the
/// lighting alike.
#[test]
fn the_rotation_turns_the_environment() {
    let Some(e) = engine() else { return };
    // Left half of the panorama (azimuth < 0) red, right half blue, at every height.
    let texture = e.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("test.halves"),
        size: wgpu::Extent3d { width: 64, height: 32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let texels: Vec<u16> = (0..64 * 32)
        .flat_map(|k| {
            let x = k % 64;
            // Quarters: 0 red, 1 green, 2 blue, 3 white (the camera looks at u = 0.5).
            let c = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]][(x / 16) as usize];
            [c[0], c[1], c[2], 1.0].map(crate::splat_render::f32_to_f16)
        })
        .collect();
    e.queue().write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * 64), rows_per_image: Some(32) },
        wgpu::Extent3d { width: 64, height: 32, depth_or_array_layers: 1 },
    );
    let view = texture.create_view(&Default::default());
    let quarters = NodeTexture { texture, view, width: 64, height: 32, format: TextureFormat::Rgba16Float };
    let center = |rotation: f32| {
        let img = render_scene(&e, &mut Render3d::default(), &[], &[], &camera(0.0), 1, &inputs(&quarters, 1), |s: &mut Settings| {
            s.environment_rotation = rotation.to_radians();
        });
        rgb(&img, 40, 36)
    };
    let still = center(0.0);
    let turned = center(90.0);
    assert_ne!(still, turned, "the background turns with the rotation");
    assert_eq!(center(360.0), still);
}

/// The lighting maps are computed once, then again only when the environment texture or its
/// version changes; the camera moving does not compute them again.
#[test]
fn the_maps_are_computed_only_when_the_environment_changes() {
    let Some(e) = engine() else { return };
    let sky = environment(&e, 64, 32, SKY, GROUND);
    let other = environment(&e, 64, 32, GROUND, SKY);
    let objects = [ball(Material { roughness: 0.3, metallic: 1.0, ..Default::default() })];
    let mut renderer = Render3d::default();
    let draw = |renderer: &mut Render3d, azimuth: f32, env: &NodeTexture, version: u64| {
        render_scene(&e, renderer, &objects, &[], &camera(azimuth), 1, &inputs(env, version), |_| {})
    };
    let first = draw(&mut renderer, 0.0, &sky, 3);
    assert_eq!(renderer.environment.computed, 1);
    for azimuth in [10.0, 20.0, 30.0] {
        draw(&mut renderer, azimuth, &sky, 3);
    }
    assert_eq!(renderer.environment.computed, 1, "the camera moved, not the environment");
    assert_eq!(draw(&mut renderer, 0.0, &sky, 3), first, "the kept maps light the scene as before");
    draw(&mut renderer, 0.0, &sky, 4);
    assert_eq!(renderer.environment.computed, 2, "a new version of the input");
    let flipped = draw(&mut renderer, 0.0, &other, 4);
    assert_eq!(renderer.environment.computed, 3, "another texture");
    assert_ne!(flipped, first);
    let with_maps = renderer.environment.bytes();
    render_scene(&e, &mut renderer, &objects, &[], &camera(0.0), 1, &Default::default(), |_| {});
    assert!(renderer.environment.bytes() < with_maps, "the maps are freed without an environment");
}
