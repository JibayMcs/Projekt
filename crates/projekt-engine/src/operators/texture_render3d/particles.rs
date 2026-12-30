//! Drawing of the GPU particles ([`crate::particles3d`]) in the scene pass of `texture.render3d`.
//!
//! One draw per object: six vertices per slot of the buffer, read in the vertex shader (the dead
//! ones are moved out of the image), and one instance per instance of the geometry. The quad
//! faces the camera POSITION, not its plane: a disc looks the same whatever its place in the
//! image, and the six faces of a panoramic render agree on their edges.
//!
//! Three variants: `Opaque` (points with alpha blending: depth written, alpha by dithering, drawn
//! before the splats), `Additive` and `Alpha` (blended without depth writes, after the splats, in
//! slot order: not sorted).
//!
//! The particles are unlit and cast no shadow. Of the material they take the color, the emission
//! and their textures (stretched over each quad) and, in Points mode, the size in pixels, the
//! roundness and the attenuation; its WGSL shader is ignored, with a warning on the node.

use std::rc::Rc;

use super::{Render3dConfig, SCENE_WGSL, with_emission};
use crate::bindings::{Binding, BindingKind};
use crate::geometry::{Geometry, Instance};
use crate::material::{Material, RenderMode};
use crate::particles3d::{PARTICLE_WGSL, ParticleCloud};
use crate::pass_cache::SlotList;
use crate::render3d::{Camera, Draw, Render3dPipeline, VertexLayout};
use crate::Context;

const DRAW_WGSL: &str = r#"
struct Look {
    // Color of the material, its alpha included.
    color: vec4<f32>,
    // rgb: emission, w: intensity
    emission: vec4<f32>,
    // x: color texture, y: emission texture, z: fade in, w: fade out
    options: vec4<f32>,
    // x: size at the end of the life, y: diameter in pixels (0: the size of each particle),
    // z: attenuation of the size in pixels, w: 1 if round
    size: vec4<f32>,
    // xyz: up direction of the camera, w: softness (0: hard edge)
    up: vec4<f32>,
};
@group(0) @binding(1) var<uniform> look: Look;
@group(0) @binding(2) var<storage, read> particles: array<Particle>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;
@group(0) @binding(4) var emission_tex: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Share of the light lost in the fog.
    @location(2) @interpolate(flat) haze: f32,
};
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

@vertex
fn vs(
    @location(0) m0: vec4<f32>,
    @location(1) m1: vec4<f32>,
    @location(2) m2: vec4<f32>,
    @location(3) m3: vec4<f32>,
    @location(4) c: vec4<f32>,
    @builtin(vertex_index) vi: u32,
) -> S {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    // Out of the image: dead particles.
    var o = S(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec2<f32>(0.0), vec4<f32>(0.0), 0.0);
    let p = particles[vi / 6u];
    if p.age >= p.life {
        return o;
    }
    let t = p.age / p.life;
    let wp = (mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(p.position, 1.0)).xyz;
    let to_eye = scene.camera.xyz - wp;
    let dist = max(length(to_eye), 1e-6);
    // World size of a pixel at the depth of the particle (`scene.up` holds the tangent of half
    // the field of view).
    let depth = max((scene.vp * vec4<f32>(wp, 1.0)).w, scene.viewport.z);
    let pixel = 2.0 * depth * length(scene.up.xyz) / scene.viewport.y;
    let volume = abs(dot(m0.xyz, cross(m1.xyz, m2.xyz)));
    var radius = 0.5 * p.size * pow(volume, 1.0 / 3.0) * mix(1.0, look.size.x, t);
    if look.size.y > 0.0 {
        radius = 0.5 * look.size.y / (1.0 + look.size.z * dist) * pixel;
    }
    var alpha = clamp((1.0 - t) / max(look.options.w, 1e-4), 0.0, 1.0);
    // Without fade in, a particle is visible from the instant of its birth.
    if look.options.z > 0.0 {
        alpha = alpha * clamp(t / look.options.z, 0.0, 1.0);
    }
    // Smaller than a pixel: drawn at that size, and fainter when blended, so that the far
    // particles neither flicker nor get brighter than they are.
    let smallest = MIN_RADIUS * pixel;
    if radius < smallest {
        if BLENDED {
            alpha = alpha * (radius * radius) / (smallest * smallest);
        }
        // A size of zero is invisible.
        radius = select(smallest, 0.0, radius <= 0.0);
    }

    let d = to_eye / dist;
    var side = cross(look.up.xyz, d);
    if dot(side, side) < 1e-6 {
        side = cross(vec3<f32>(0.31, 0.17, 0.94), d);
    }
    side = normalize(side);
    let corner = corners[vi % 6u];
    o.pos = scene.vp * vec4<f32>(wp + (side * corner.x + cross(d, side) * corner.y) * radius, 1.0);
    o.corner = corner;
    let own = particle_color(p) * c * look.color;
    o.color = vec4<f32>(own.rgb * look.emission.w, clamp(own.a * alpha, 0.0, 1.0));
    o.haze = 1.0 - exp(-scene.fog.w * dist);
    return o;
}

@fragment
fn fs(i: S) -> Output {
    let r = length(i.corner);
    if look.size.w > 0.5 && r > 1.0 { discard; }
    let uv = vec2<f32>(0.5 + 0.5 * i.corner.x, 0.5 - 0.5 * i.corner.y);
    var color = i.color;
    if look.options.x > 0.5 {
        color = color * textureSampleLevel(color_tex, smp, uv, 0.0);
    }
    var emission = look.emission.rgb;
    if look.options.y > 0.5 {
        emission = emission * textureSampleLevel(emission_tex, smp, uv, 0.0).rgb;
    }
    var alpha = clamp(color.a, 0.0, 1.0);
    if look.up.w > 0.0 {
        alpha = alpha * (1.0 - smoothstep(1.0 - look.up.w, 1.0, r));
    }
    var o: Output;
    /*BLENDING*/
    return o;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    Opaque,
    Additive,
    Alpha,
}

impl Variant {
    /// Final color, and value of the second target.
    fn blending(self) -> (&'static str, &'static str) {
        match self {
            // Same dithering as the points of a point cloud.
            Variant::Opaque => (
                r#"
    let dither = fract(52.9829189 * fract(dot(i.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    if alpha < 0.999 && alpha <= dither { discard; }
    o.color = vec4<f32>(mix(color.rgb + emission, scene.fog.rgb, i.haze), 1.0);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * (1.0 - i.haze), 1.0);",
            ),
            Variant::Additive => (
                r#"
    alpha = alpha * (1.0 - i.haze);
    o.color = vec4<f32>((color.rgb + emission) * alpha, alpha);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * alpha, alpha);",
            ),
            Variant::Alpha => (
                r#"
    o.color = vec4<f32>(mix(color.rgb + emission, scene.fog.rgb, i.haze) * alpha, alpha);
    /*EMISSION_VALUE*/"#,
                "o.emission = vec4<f32>(emission * (1.0 - i.haze) * alpha, alpha);",
            ),
        }
    }
}

fn source(variant: Variant, halo: bool) -> String {
    let (color, emission) = variant.blending();
    let blended = variant != Variant::Opaque;
    let source = format!("{SCENE_WGSL}{PARTICLE_WGSL}{DRAW_WGSL}")
        .replace("/*BLENDING*/", color)
        .replace("MIN_RADIUS", if blended { "0.75" } else { "0.5" })
        .replace("BLENDED", if blended { "true" } else { "false" });
    with_emission(&source, halo, emission)
}

/// The particles of one object of the scene.
pub(super) struct ParticleDraw {
    geometry: Rc<Geometry>,
    cloud: Rc<ParticleCloud>,
    pipeline: Rc<Render3dPipeline>,
    look: [f32; 20],
    color_tex: wgpu::TextureView,
    emission_tex: wgpu::TextureView,
    /// Drawn before the splats, with the meshes.
    pub opaque: bool,
}

/// Prepares the draws of the particles of `objects`. `base` gives the format, the samples, the
/// second target and the depth comparison of the pass.
pub(super) fn prepare(ctx: &mut Context<'_>, objects: &[Rc<Geometry>], base: &Render3dConfig, camera: &Camera) -> Result<Vec<ParticleDraw>, String> {
    let default_material = Material::default();
    let mut draws = Vec::new();
    for g in objects {
        let Some(cloud) = g.particles.as_ref().filter(|p| p.count > 0 && !g.instances.is_empty()) else { continue };
        let s = &cloud.style;
        let m = g.material.as_deref().unwrap_or(&default_material);
        let variant = match (s.additive, s.sprite) {
            (true, _) => Variant::Additive,
            (false, true) => Variant::Alpha,
            (false, false) => Variant::Opaque,
        };
        let opaque = variant == Variant::Opaque;
        let mut config = Render3dConfig::new(base.format);
        config.samples = base.samples;
        config.second_target = base.second_target;
        config.comparison = base.comparison;
        config.depth_write = opaque;
        config.additive = variant == Variant::Additive;
        config.alpha_over = config.additive;
        config.premultiplied = variant == Variant::Alpha;
        config.layouts = vec![VertexLayout {
            step: wgpu::VertexStepMode::Instance,
            stride: size_of::<Instance>() as u64,
            attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
        }];
        config.bindings = vec![
            BindingKind::Uniform,
            BindingKind::Uniform,
            BindingKind::Storage { read_only: true },
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::Sampler,
        ];
        let key = format!("render3d.particles.{variant:?}.{}.{}.{:?}", base.samples, base.second_target, base.comparison);
        let pipeline = ctx.pipeline_3d(&key, &config, || source(variant, base.second_target))?;
        let points = m.mode == RenderMode::Points;
        draws.push(ParticleDraw {
            geometry: g.clone(),
            cloud: cloud.clone(),
            pipeline,
            look: [
                m.color[0], m.color[1], m.color[2], m.color[3],
                m.emission[0], m.emission[1], m.emission[2], s.intensity,
                f32::from(m.color_texture.is_some()), f32::from(m.emission_texture.is_some()), s.fade_in, s.fade_out,
                s.size_end,
                if points { m.point_size.max(1.0) } else { 0.0 },
                m.point_attenuation.max(0.0),
                f32::from(!points || m.point_round),
                camera.up[0], camera.up[1], camera.up[2],
                if s.sprite && !points { s.softness } else { 0.0 },
            ],
            color_tex: m.color_texture.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            emission_tex: m.emission_texture.clone().unwrap_or_else(|| ctx.view_or_empty("")),
            opaque,
        });
    }
    Ok(draws)
}

impl ParticleDraw {
    pub(super) fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        slots: &mut SlotList,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
    ) {
        let bindings = [
            Binding::UniformBuffer(scene),
            Binding::Uniform(bytemuck::cast_slice(&self.look)),
            Binding::Storage(&self.cloud.buffer),
            Binding::Texture(&self.color_tex),
            Binding::Texture(&self.emission_tex),
            Binding::Sampler(sampler),
        ];
        let binding = self.pipeline.bind(slots, device, queue, &bindings);
        let draw = Draw {
            vertices: &[self.geometry.instance_buffer(device)],
            indices: None,
            vertex_count: self.cloud.count * 6,
            instance_count: self.geometry.instances.len() as u32,
        };
        self.pipeline.draw_bound(pass, &binding, &draw);
    }

    /// Most particles this draw can show.
    pub(super) fn capacity(&self) -> usize {
        self.cloud.capacity as usize * self.geometry.instances.len()
    }
}
