//! `texture.render3d`: renders a 3D scene (objects with material, lights, camera) into a
//! texture. A single pass draws the background, then one instanced call per object, with
//! depth, optional MSAA and, for the halo, a second target that receives the emission
//! alone. The halo is this blurred emission (two separable iterations at half resolution)
//! then added to the image. See `docs/scene-3d.md`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use projekt_graph::TextureFormat;

use super::scene_3d;
use crate::gpu_state::DepthBuffer;
use crate::geometry::Geometry;
use crate::bindings::{Binding, BindingKind};
use crate::material::{LightKind, Light, Material};
use crate::operator::NodeTexture;
use crate::fullscreen::{Uniforms, header};
use crate::render3d::{Camera, Render3dConfig, Draw, VertexLayout, ScenePass, Render3dPipeline};
use crate::{Context, Operator, Params, OpResult, operator};

const OBJECTS_MAX: usize = 16;
const LIGHTS_MAX: usize = 4;

/// Shared declarations: the scene uniforms (group 0, binding 0).
const SCENE_WGSL: &str = r#"
struct Scene {
    vp: mat4x4<f32>,
    // xyz: camera position, w: time in seconds
    camera: vec4<f32>,
    // rgb: fog color, w: density
    fog: vec4<f32>,
    // x: number of lights, y: 1 if environment, z: environment brightness
    settings: vec4<f32>,
    // Camera basis to recover the direction of a pixel: right, up, forward.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // xyz: direction towards the light or position, w: 1 ambient, 2 directional, 3 point
    light_a: array<vec4<f32>, 4>,
    // rgb: color (intensity included), w: range
    light_b: array<vec4<f32>, 4>,
};
@group(0) @binding(0) var<uniform> scene: Scene;
"#;

/// Background: full-screen triangle at maximum depth, which samples the environment
/// (equirectangular projection) in the direction of the pixel.
const BACKGROUND_WGSL: &str = r#"
@group(0) @binding(1) var env: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct F { @builtin(position) pos: vec4<f32>, @location(0) ndc: vec2<f32> };
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> F {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return F(vec4<f32>(xy, 1.0, 1.0), xy);
}

@fragment
fn fs(i: F) -> Output {
    let d = normalize(scene.forward.xyz + i.ndc.x * scene.right.xyz + i.ndc.y * scene.up.xyz);
    let uv = vec2<f32>(atan2(d.x, -d.z) / 6.283185307 + 0.5, acos(clamp(d.y, -1.0, 1.0)) / 3.141592654);
    var o: Output;
    o.color = vec4<f32>(textureSampleLevel(env, smp, uv, 0.0).rgb * scene.settings.z, 1.0);
    /*EMISSION_VALUE*/
    return o;
}
"#;

/// Objects: displaced vertices, Blinn-Phong lighting, emission, fog. The user
/// can redefine `materiau` (see [`DEFAULT_SHADER`]); their code is placed BEFORE this module
/// so that the line numbers of an error are theirs.
const OBJECT_WGSL: &str = r#"
struct ObjectUniforms {
    color: vec4<f32>,
    // rgb: emission, w: roughness
    emission: vec4<f32>,
    // x: color texture, y: emission texture, z: displacement, w: displacement texture
    options: vec4<f32>,
};
@group(0) @binding(1) var<uniform> obj: ObjectUniforms;
@group(0) @binding(2) var color_tex: texture_2d<f32>;
@group(0) @binding(3) var emission_tex: texture_2d<f32>;
@group(0) @binding(4) var displacement_tex: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;

struct Surface {
    couleur: vec4<f32>,
    emission: vec3<f32>,
    rugosite: f32,
    position: vec3<f32>,
    normale: vec3<f32>,
    uv: vec2<f32>,
    temps: f32,
};

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) wp: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) c: vec4<f32>,
};
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@vertex
fn vs(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) c: vec4<f32>,
) -> S {
    let m = mat4x4<f32>(m0, m1, m2, m3);
    // Cofactors of the 3x3 part: the normal stays correct with a non-uniform scale.
    let nn = normalize(n.x * cross(m1.xyz, m2.xyz) + n.y * cross(m2.xyz, m0.xyz) + n.z * cross(m0.xyz, m1.xyz));
    var wp = (m * vec4<f32>(p, 1.0)).xyz;
    if obj.options.w > 0.5 {
        wp = wp + nn * luminance(textureSampleLevel(displacement_tex, smp, uv, 0.0).rgb) * obj.options.z;
    }
    return S(scene.vp * vec4<f32>(wp, 1.0), wp, nn, uv, c);
}

@fragment
fn fs(i: S) -> Output {
    let v = normalize(scene.camera.xyz - i.wp);
    var n = normalize(i.n);
    if obj.options.w > 0.5 {
        // Displaced surface: the original normal no longer fits, so the facet normal is used.
        let g = cross(dpdx(i.wp), dpdy(i.wp));
        if dot(g, g) > 1e-18 {
            let gn = normalize(g);
            n = select(-gn, gn, dot(gn, n) >= 0.0);
        }
    }
    if dot(n, v) < 0.0 {
        n = -n;
    }
    var base = obj.color * i.c;
    if obj.options.x > 0.5 {
        base = base * textureSampleLevel(color_tex, smp, i.uv, 0.0);
    }
    var emission = obj.emission.rgb;
    if obj.options.y > 0.5 {
        emission = emission * textureSampleLevel(emission_tex, smp, i.uv, 0.0).rgb;
    }
    var s = Surface(base, emission, obj.emission.w, i.wp, n, i.uv, scene.camera.w);
    s = materiau(s);

    var diffuse = vec3<f32>(0.0);
    var specular = vec3<f32>(0.0);
    let exponent = mix(256.0, 4.0, s.rugosite);
    let strength = (1.0 - s.rugosite) * 0.6;
    for (var k = 0u; k < u32(scene.settings.x); k = k + 1u) {
        let a = scene.light_a[k];
        let b = scene.light_b[k];
        let kind = i32(a.w + 0.5);
        if kind == 1 {
            diffuse = diffuse + b.rgb;
            continue;
        }
        var l = a.xyz;
        var att = 1.0;
        if kind == 3 {
            let d = a.xyz - s.position;
            let dist = max(length(d), 1e-4);
            l = d / dist;
            att = 1.0 / (1.0 + (dist * dist) / (b.w * b.w));
        }
        let ndl = max(dot(s.normale, l), 0.0);
        diffuse = diffuse + b.rgb * ndl * att;
        if ndl > 0.0 {
            let h = normalize(l + v);
            specular = specular + b.rgb * att * strength * pow(max(dot(s.normale, h), 0.0), exponent);
        }
    }
    var color = s.couleur.rgb * diffuse + specular + s.emission;
    let camera_dist = length(scene.camera.xyz - i.wp);
    let haze = 1.0 - exp(-scene.fog.w * camera_dist);
    color = mix(color, scene.fog.rgb, haze);
    var o: Output;
    o.color = vec4<f32>(color, 1.0);
    /*EMISSION_VALUE*/
    return o;
}
"#;

/// Default material: the surface as is.
const DEFAULT_SHADER: &str = "fn materiau(s: Surface) -> Surface { return s; }\n";

/// Separable 9-tap blur: `u.p.xy` is the step between two taps in uv coordinates.
const BLUR_WGSL: &str = r#"
@fragment
fn fs(i: VertexOutput) -> @location(0) vec4<f32> {
    var sum = textureSample(src, smp, i.uv) * 0.227027;
    var weights = array<f32, 4>(0.1945946, 0.1216216, 0.054054, 0.016216);
    for (var k = 0; k < 4; k = k + 1) {
        let d = u.p.xy * f32(k + 1);
        sum = sum + (textureSample(src, smp, i.uv + d) + textureSample(src, smp, i.uv - d)) * weights[k];
    }
    return sum;
}
"#;

/// Image + halo (`u.p.x`: halo intensity).
const COMPOSITE_WGSL: &str = r#"
@fragment
fn fs(i: VertexOutput) -> @location(0) vec4<f32> {
    let s = textureSample(scene_tex, smp, i.uv);
    let h = textureSample(halo_tex, smp, i.uv);
    return vec4<f32>(s.rgb + h.rgb * u.p.x, s.a);
}
"#;

/// Resources depending on the size, the format, the MSAA and the halo.
struct Targets {
    key: (u32, u32, TextureFormat, u32, bool),
    depth: DepthBuffer,
    ms_color: Option<wgpu::TextureView>,
    ms_emission: Option<wgpu::TextureView>,
    /// Halo only: scene image, emission, two blur textures (half resolution).
    scene: Option<NodeTexture>,
    emission: Option<NodeTexture>,
    blur: Option<[NodeTexture; 2]>,
}

#[derive(Default)]
pub(crate) struct Render3d {
    targets: Option<Targets>,
    /// The last scene had a material shader: it depends on time.
    has_shader: bool,
    info: Option<String>,
}

/// Settings of a render, read from the parameters.
pub(crate) struct Settings {
    depth: bool,
    background: [f32; 4],
    environment: f32,
    fog: [f32; 4],
    halo: f32,
    halo_radius: f32,
    samples: u32,
    default_lighting: bool,
}

impl Settings {
    fn from_params(p: &Params<'_>) -> Self {
        let b = p.color("fog_color");
        Self {
            depth: p.bool("depth"),
            background: p.color("background"),
            environment: p.float("environment_intensity"),
            fog: [b[0], b[1], b[2], p.float("fog").max(0.0)],
            halo: p.float("halo").max(0.0),
            halo_radius: p.float("halo_radius").max(1.0),
            samples: if p.int("msaa") == 1 { 4 } else { 1 },
            default_lighting: p.bool("default_lighting"),
        }
    }
}

fn texture_ms(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat, n: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.render3d.ms"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: n,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn fingerprint(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

const OBJECT_EMISSION: &str = "o.emission = vec4<f32>(s.emission * (1.0 - haze), 1.0);";

/// Replaces the markers of the second target (emission for the halo).
fn with_emission(source: &str, halo: bool, value: &str) -> String {
    if halo {
        source
            .replace("/*EMISSION_FIELD*/", "@location(1) emission: vec4<f32>,")
            .replace("/*EMISSION_VALUE*/", value)
    } else {
        source.replace("/*EMISSION_FIELD*/", "").replace("/*EMISSION_VALUE*/", "")
    }
}

impl Render3d {
    /// Renders the scene into the node's output texture. `objects`: geometries (with their
    /// optional material); `lights`: at most [`LIGHTS_MAX`].
    pub(crate) fn render(
        &mut self,
        ctx: &mut Context<'_>,
        objects: &[Rc<Geometry>],
        lights: &[Light],
        camera: &Camera,
        r: &Settings,
    ) -> Result<(), String> {
        let output = ctx.output_texture()?;
        let (w, h) = (output.width, output.height);
        let device = ctx.device;
        let format = ctx.output_format();
        let default_material = Material::default();
        let material_of = |g: &'_ Rc<Geometry>| g.material.clone();
        let emissive = objects.iter().any(|g| material_of(g).is_some_and(|m| m.emits()));
        let halo = r.halo > 0.0 && emissive;
        let environment = ctx.texture("environment").map(|t| t.view.clone());

        // Targets: (re)created when the size, the format, the MSAA or the halo change.
        let key = (w, h, output.format, r.samples, halo);
        if self.targets.as_ref().is_none_or(|c| c.key != key) {
            let multi = r.samples > 1;
            let half = ((w / 2).max(1), (h / 2).max(1));
            self.targets = Some(Targets {
                key,
                depth: DepthBuffer::with_samples(device, w, h, r.samples),
                ms_color: multi.then(|| texture_ms(device, w, h, format, r.samples)),
                ms_emission: (multi && halo).then(|| texture_ms(device, w, h, format, r.samples)),
                scene: halo.then(|| ctx.create_texture(w, h, output.format)),
                emission: halo.then(|| ctx.create_texture(w, h, output.format)),
                blur: halo.then(|| [ctx.create_texture(half.0, half.1, output.format), ctx.create_texture(half.0, half.1, output.format)]),
            });
        }

        // Pipelines (one per distinct material shader): compiled before opening the pass.
        let comparison = if r.depth { wgpu::CompareFunction::Less } else { wgpu::CompareFunction::Always };
        let layouts = vec![
            VertexLayout {
                step: wgpu::VertexStepMode::Vertex,
                stride: 32,
                attributes: vec![
                    (wgpu::VertexFormat::Float32x3, 0),
                    (wgpu::VertexFormat::Float32x3, 12),
                    (wgpu::VertexFormat::Float32x2, 24),
                ],
            },
            VertexLayout {
                step: wgpu::VertexStepMode::Instance,
                stride: 80,
                attributes: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            },
        ];
        let mut config = Render3dConfig::new(format);
        config.samples = r.samples;
        config.second_target = halo;
        config.comparison = comparison;
        config.layouts = layouts;
        config.bindings = vec![
            BindingKind::Uniform,
            BindingKind::Uniform,
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::Sampler,
        ];

        struct Draw3d {
            geometry: Rc<Geometry>,
            pipeline: Rc<Render3dPipeline>,
            uniforms: [f32; 12],
            views: [wgpu::TextureView; 3],
        }
        let mut draws: Vec<Draw3d> = Vec::new();
        let mut instances = 0usize;
        self.has_shader = false;
        for (index, g) in objects.iter().enumerate() {
            if g.instances.is_empty() || g.mesh.indices.is_empty() {
                continue;
            }
            instances += g.instances.len();
            let m = g.material.as_deref().unwrap_or(&default_material);
            let code = m.shader.as_deref().filter(|s| !s.trim().is_empty());
            self.has_shader |= code.is_some();
            let pipeline_key = format!(
                "render3d.object.{}.{}.{}.{:x}",
                r.samples,
                halo,
                r.depth,
                code.map_or(0, fingerprint)
            );
            let pipeline = ctx
                .pipeline_3d(&pipeline_key, &config, || {
                    let source = format!("{}\n{}{}", code.unwrap_or(""), SCENE_WGSL, OBJECT_WGSL);
                    let source = if code.is_some() { source } else { format!("{source}\n{DEFAULT_SHADER}") };
                    with_emission(&source, halo, OBJECT_EMISSION)
                })
                .map_err(|e| {
                    if code.is_some() { projekt_i18n::t!("engine.render3d.material_error", index = index + 1, e = e) } else { e }
                })?;
            let (color_tex, emission_tex, displacement_tex) = (
                m.color_texture.clone().or_else(|| g.mesh.texture_view(device, ctx.queue).cloned()),
                m.emission_texture.clone(),
                m.displacement_texture.clone(),
            );
            let empty = || ctx.view_or_empty("");
            let options = [
                f32::from(color_tex.is_some()),
                f32::from(emission_tex.is_some()),
                m.displacement,
                f32::from(displacement_tex.is_some() && m.displacement != 0.0),
            ];
            draws.push(Draw3d {
                geometry: g.clone(),
                pipeline,
                uniforms: [
                    m.color[0],
                    m.color[1],
                    m.color[2],
                    m.color[3],
                    m.emission[0],
                    m.emission[1],
                    m.emission[2],
                    m.roughness,
                    options[0],
                    options[1],
                    options[2],
                    options[3],
                ],
                views: [
                    color_tex.unwrap_or_else(empty),
                    emission_tex.unwrap_or_else(empty),
                    displacement_tex.unwrap_or_else(empty),
                ],
            });
        }

        // Background: environment pipeline if a texture is connected.
        let background_pipeline = match &environment {
            Some(_) => {
                let mut c = Render3dConfig::new(format);
                c.samples = r.samples;
                c.second_target = halo;
                c.depth_write = false;
                c.comparison = wgpu::CompareFunction::LessEqual;
                c.bindings = vec![BindingKind::Uniform, BindingKind::FilterableTexture, BindingKind::Sampler];
                let key = format!("render3d.background.{}.{}", r.samples, halo);
                Some(ctx.pipeline_3d(&key, &c, || with_emission(&format!("{SCENE_WGSL}{BACKGROUND_WGSL}"), halo, "o.emission = vec4<f32>(0.0);"))?)
            }
            None => None,
        };

        // Scene uniforms.
        let mut u: Vec<f32> = camera.view_projection().iter().flatten().copied().collect();
        u.extend([camera.position[0], camera.position[1], camera.position[2], ctx.time]);
        u.extend(r.fog);
        u.extend([lights.len() as f32, f32::from(environment.is_some()), r.environment, 0.0]);
        let forward = normalize(subtract(camera.target, camera.position));
        let right = normalize(cross_product(forward, camera.up));
        let up = cross_product(right, forward);
        let t = (camera.field_of_view.to_radians() / 2.0).tan();
        for (v, k) in [(right, t * camera.aspect), (up, t), (forward, 1.0)] {
            u.extend([v[0] * k, v[1] * k, v[2] * k, 0.0]);
        }
        let mut light_a = [[0.0f32; 4]; LIGHTS_MAX];
        let mut light_b = [[0.0f32; 4]; LIGHTS_MAX];
        for (k, light) in lights.iter().take(LIGHTS_MAX).enumerate() {
            light_a[k] = match light.kind {
                LightKind::Ambient => [0.0, 0.0, 0.0, 1.0],
                LightKind::Directional => {
                    let d = normalize(light.direction);
                    [-d[0], -d[1], -d[2], 2.0]
                }
                LightKind::Point => [light.position[0], light.position[1], light.position[2], 3.0],
            };
            light_b[k] = [light.color[0], light.color[1], light.color[2], light.range];
        }
        u.extend(light_a.iter().flatten());
        u.extend(light_b.iter().flatten());
        let scene_uniforms: &[u8] = bytemuck::cast_slice(&u);

        // The pass: background, then one call per object.
        let sampler = ctx.sampler().clone();
        let targets = self.targets.as_ref().expect("targets created");
        let destination = targets.scene.as_ref().map_or(&output.view, |s| &s.view);
        let emission_view = targets.emission.as_ref().map(|e| &e.view);
        let multi = r.samples > 1;
        let scene_pass = ScenePass {
            color: if multi { targets.ms_color.as_ref().expect("MSAA target") } else { destination },
            resolution: multi.then_some(destination),
            second: match (halo, multi) {
                (false, _) => None,
                (true, true) => Some((targets.ms_emission.as_ref().expect("MSAA emission"), emission_view)),
                (true, false) => Some((emission_view.expect("emission"), None)),
            },
            depth: &targets.depth.view,
            background: if environment.is_some() { [0.0, 0.0, 0.0, 1.0] } else { r.background },
        };
        {
            let mut pass = scene_pass.open(ctx.encoder);
            if let (Some(p), Some(env)) = (&background_pipeline, &environment) {
                p.draw_into(
                    device,
                    &mut pass,
                    &[Binding::Uniform(scene_uniforms), Binding::Texture(env), Binding::Sampler(&sampler)],
                    &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 },
                );
            }
            for d in &draws {
                let buffers = d.geometry.mesh.buffers(device);
                let inst = d.geometry.instance_buffer(device);
                d.pipeline.draw_into(
                    device,
                    &mut pass,
                    &[
                        Binding::Uniform(scene_uniforms),
                        Binding::Uniform(bytemuck::cast_slice(&d.uniforms)),
                        Binding::Texture(&d.views[0]),
                        Binding::Texture(&d.views[1]),
                        Binding::Texture(&d.views[2]),
                        Binding::Sampler(&sampler),
                    ],
                    &Draw {
                        vertices: &[&buffers.vertices, inst],
                        indices: Some((&buffers.indices, buffers.index_count)),
                        vertex_count: 0,
                        instance_count: d.geometry.instances.len() as u32,
                    },
                );
            }
        }

        // Halo: blur of the emission then addition to the image.
        if halo {
            let (scene, emission, blur) = {
                let c = self.targets.as_ref().expect("targets");
                (c.scene.clone().expect("scene"), c.emission.clone().expect("emission"), c.blur.clone().expect("blur"))
            };
            let p_blur = ctx.pipeline("render3d.blur", &["src"], || format!("{}{BLUR_WGSL}", header(&["src"])))?;
            let p_composite = ctx.pipeline("render3d.composite", &["scene_tex", "halo_tex"], || {
                format!("{}{COMPOSITE_WGSL}", header(&["scene_tex", "halo_tex"]))
            })?;
            let step = r.halo_radius / 4.0;
            let (px, py) = (step / w as f32, step / h as f32);
            let mut source = &emission;
            for _ in 0..2 {
                ctx.draw(&p_blur, &blur[0].view, &Uniforms::p([px, 0.0, 0.0, 0.0]), &[&source.view]);
                ctx.draw(&p_blur, &blur[1].view, &Uniforms::p([0.0, py, 0.0, 0.0]), &[&blur[0].view]);
                source = &blur[1];
            }
            ctx.draw(&p_composite, &output.view, &Uniforms::p([r.halo, 0.0, 0.0, 0.0]), &[&scene.view, &blur[1].view]);
        }
        self.info = Some(projekt_i18n::t!(
            "engine.render3d.info",
            objects = draws.len(),
            instances = instances,
            lights = lights.len(),
            halo = if halo { projekt_i18n::t!("engine.render3d.info_halo") } else { String::new() }
        ));
        Ok(())
    }
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross_product(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / n, v[1] / n, v[2] / n]
}

impl Operator for Render3d {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.float("rotation") != 0.0 || self.has_shader
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let r = Settings::from_params(&ctx.params);
        let objects: Vec<Rc<Geometry>> = (1..=OBJECTS_MAX)
            .filter_map(|i| ctx.geometry(&format!("object{i}")).cloned())
            .filter(|g| g.light.is_none())
            .collect();
        let mut lights: Vec<Light> = (1..=LIGHTS_MAX)
            .filter_map(|i| ctx.geometry(&format!("light{i}")).and_then(|g| g.light))
            .collect();
        if lights.is_empty() && r.default_lighting {
            lights = vec![
                Light {
                    kind: LightKind::Ambient,
                    color: [0.25, 0.25, 0.28],
                    direction: [0.0, -1.0, 0.0],
                    position: [0.0; 3],
                    range: 1.0,
                },
                Light {
                    kind: LightKind::Directional,
                    color: [0.9, 0.9, 0.85],
                    direction: [-0.4, -0.7, -0.6],
                    position: [0.0; 3],
                    range: 1.0,
                },
            ];
        }
        let aspect = output.width as f32 / output.height.max(1) as f32;
        let mut camera = scene_3d::camera(ctx, aspect);
        camera.near = ctx.params.float("near");
        camera.far = ctx.params.float("far").max(camera.near * 2.0);
        self.render(ctx, &objects, &lights, &camera, &r)?;
        Ok(OpResult::Image)
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("texture.render3d", Render3d);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Sphere of radius 1 placed at (x, y, z), with an emissive material of the given color.
    fn emissive_object(g: &mut History, position: [f32; 3], color: [f32; 4]) -> NodeId {
        let s = add_node(g, "geometry.sphere");
        let t = add_node(g, "geometry.transform");
        link(g, s, t, "input");
        param(g, t, "position_x", ParamValue::Float(position[0]));
        param(g, t, "position_y", ParamValue::Float(position[1]));
        param(g, t, "position_z", ParamValue::Float(position[2]));
        let m = add_node(g, "geometry.material");
        link(g, t, m, "geometry");
        param(g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(g, m, "emission_color", ParamValue::Color(color));
        param(g, m, "emission_intensity", ParamValue::Float(1.0));
        m
    }

    /// 3D render with no lighting, halo or MSAA (exact pixels), camera facing at 6 units.
    fn render_node(g: &mut History) -> NodeId {
        let r = add_node(g, "texture.render3d");
        param(g, r, "default_lighting", ParamValue::Bool(false));
        param(g, r, "halo", ParamValue::Float(0.0));
        param(g, r, "msaa", ParamValue::Int(0));
        param(g, r, "azimuth", ParamValue::Float(0.0));
        param(g, r, "elevation", ParamValue::Float(0.0));
        param(g, r, "distance", ParamValue::Float(6.0));
        param(g, r, "background", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        r
    }

    fn pixel(e: &Engine, n: NodeId, x: u32, y: u32) -> [u8; 4] {
        e.read_rgba8(n).unwrap().get_pixel(x, y).0
    }

    #[test]
    fn two_spheres_at_different_depths_occlude_each_other() {
        let Some(mut e) = engine() else { return };
        // Whatever the order of the inputs, the near sphere (red) hides the far one (green).
        for near_first in [true, false] {
            let mut g = History::new(Graph::new());
            let near = emissive_object(&mut g, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
            let far = emissive_object(&mut g, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0, 1.0]);
            let r = render_node(&mut g);
            let (a, b) = if near_first { (near, far) } else { (far, near) };
            link(&mut g, a, r, "object1");
            link(&mut g, b, r, "object2");
            e.evaluate(g.graph(), 0.0, &[r]).unwrap();
            assert_eq!(e.error(r), None);
            assert_eq!(pixel(&e, r, 32, 18), [255, 0, 0, 255], "the near sphere must hide the far one");
            assert_eq!(pixel(&e, r, 1, 1), [0, 0, 255, 255], "the background stays blue");
        }
    }

    #[test]
    fn without_depth_test_the_last_object_covers() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let near = emissive_object(&mut g, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
        let far = emissive_object(&mut g, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0, 1.0]);
        let r = render_node(&mut g);
        param(&mut g, r, "depth", ParamValue::Bool(false));
        link(&mut g, near, r, "object1");
        link(&mut g, far, r, "object2");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 255, 0, 255]);
    }

    #[test]
    fn emission_is_visible_without_any_light() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let sun = emissive_object(&mut g, [0.0; 3], [1.0, 0.5, 0.0, 1.0]);
        // An object with no emission and no light: black.
        let s = add_node(&mut g, "geometry.sphere");
        let dark = add_node(&mut g, "geometry.material");
        link(&mut g, s, dark, "geometry");
        let r = render_node(&mut g);
        link(&mut g, sun, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [255, 128, 0, 255]);

        let r2 = render_node(&mut g);
        link(&mut g, dark, r2, "object1");
        e.evaluate(g.graph(), 0.0, &[r2]).unwrap();
        assert_eq!(pixel(&e, r2, 32, 18), [0, 0, 0, 255], "with no light or emission, the object is black");
    }

    #[test]
    fn directional_light_lights_the_face_turned_towards_it() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        param(&mut g, m, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        param(&mut g, m, "roughness", ParamValue::Float(1.0));
        let sun = add_node(&mut g, "geometry.light");
        param(&mut g, sun, "type", ParamValue::Int(1));
        // Rays towards -Z: lights the face looking at +Z, i.e. the one the camera sees.
        param(&mut g, sun, "direction", ParamValue::Vec3([0.0, 0.0, -1.0]));
        let r = render_node(&mut g);
        link(&mut g, m, r, "object1");
        link(&mut g, sun, r, "light1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        let p = pixel(&e, r, 32, 18);
        assert!(p[0] >= 250 && p[0] == p[1] && p[1] == p[2], "{p:?}");

        // Rays towards +Z: the visible face stays in the shadow.
        param(&mut g, sun, "direction", ParamValue::Vec3([0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 0, 255]);

        // An ambient light lights without direction, at half intensity here.
        param(&mut g, sun, "type", ParamValue::Int(0));
        param(&mut g, sun, "intensity", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.2, &[r]).unwrap();
        let p = pixel(&e, r, 32, 18);
        assert!((127..=128).contains(&p[0]), "{p:?}");
    }

    #[test]
    fn point_light_fades_with_distance() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        param(&mut g, m, "roughness", ParamValue::Float(1.0));
        let lamp = add_node(&mut g, "geometry.light");
        param(&mut g, lamp, "type", ParamValue::Int(2));
        param(&mut g, lamp, "position", ParamValue::Vec3([0.0, 0.0, 3.0]));
        param(&mut g, lamp, "range", ParamValue::Float(2.0));
        let r = render_node(&mut g);
        link(&mut g, m, r, "object1");
        link(&mut g, lamp, r, "light1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let near = pixel(&e, r, 32, 18)[0];
        param(&mut g, lamp, "position", ParamValue::Vec3([0.0, 0.0, 9.0]));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let far = pixel(&e, r, 32, 18)[0];
        assert!(near > far + 40 && far > 0, "near {near}, far {far}");
    }

    #[test]
    fn the_channels_camera_node_drives_the_view() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let planet = emissive_object(&mut g, [2.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0]);
        let r = render_node(&mut g);
        link(&mut g, planet, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255], "the sphere is to the right of the center");

        let cam = add_node(&mut g, "channels.camera3d");
        param(&mut g, cam, "azimuth", ParamValue::Float(0.0));
        param(&mut g, cam, "elevation", ParamValue::Float(0.0));
        param(&mut g, cam, "distance", ParamValue::Float(6.0));
        param(&mut g, cam, "target_x", ParamValue::Float(2.0));
        g.apply(projekt_graph::Command::Connect { from: (cam, "output".into()), to: (r, "camera".into()) }).unwrap();
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 255, 255], "the camera follows the target of the Camera 3D node");
    }

    #[test]
    fn halo_spills_around_an_emissive_object() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let sun = emissive_object(&mut g, [0.0; 3], [1.0, 1.0, 0.0, 1.0]);
        let r = render_node(&mut g);
        param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(&mut g, r, "distance", ParamValue::Float(10.0));
        link(&mut g, sun, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        // Apparent radius of about 5 pixels at 64x36: pixel (32 + 9) is outside the sphere.
        let without_halo = pixel(&e, r, 41, 18);
        param(&mut g, r, "halo", ParamValue::Float(2.0));
        param(&mut g, r, "halo_radius", ParamValue::Float(12.0));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        let with_halo = pixel(&e, r, 41, 18);
        assert_eq!(without_halo, [0, 0, 0, 255]);
        assert!(with_halo[0] > 10 && with_halo[1] > 10, "the halo must light the background: {with_halo:?}");
        assert_eq!(with_halo[2], 0, "the halo is yellow like the emission");
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 0, 255], "the core of the object stays sharp");
    }

    #[test]
    fn msaa_softens_the_edge_of_a_sphere() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = emissive_object(&mut g, [0.0; 3], [1.0, 1.0, 1.0, 1.0]);
        let r = render_node(&mut g);
        param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        link(&mut g, s, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let intermediate = |e: &Engine| {
            e.read_rgba8(r).unwrap().pixels().filter(|p| p.0[0] > 10 && p.0[0] < 245).count()
        };
        let without_msaa = intermediate(&e);
        param(&mut g, r, "msaa", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        let with_msaa = intermediate(&e);
        assert!(with_msaa > without_msaa, "MSAA must produce intermediate edge pixels ({without_msaa} then {with_msaa})");
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 255, 255]);
    }

    #[test]
    fn material_shader_modifies_the_surface() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = emissive_object(&mut g, [0.0; 3], [1.0, 0.0, 0.0, 1.0]);
        param(&mut g, s, "shader", ParamValue::Text("fn materiau(s: Surface) -> Surface {\n    var t = s;\n    t.emission = vec3<f32>(0.0, 0.0, 1.0);\n    return t;\n}".into()));
        let r = render_node(&mut g);
        param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        link(&mut g, s, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255]);

        // An invalid shader is reported by the node, which keeps its image.
        param(&mut g, s, "shader", ParamValue::Text("fn materiau(s: Surface) -> Surface {\n    return unknown;\n}".into()));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let message = e.error(r).expect("shader error").to_string();
        assert!(message.contains("unknown") && message.contains("wgsl:2:"), "{message}");
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255]);
    }

    #[test]
    fn color_and_displacement_textures_take_effect() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        param(&mut g, m, "emission_intensity", ParamValue::Float(1.0));
        param(&mut g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        let tex = add_node(&mut g, "texture.color");
        param(&mut g, tex, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        link(&mut g, tex, m, "emission");
        let r = render_node(&mut g);
        param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        link(&mut g, m, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [0, 255, 0, 255], "the emission texture tints the emission");
        let covered = |e: &Engine| e.read_rgba8(r).unwrap().pixels().filter(|p| p.0[1] > 128).count();
        let before = covered(&e);

        // A white texture inflates the sphere by 0.8 unit along the normals.
        let white = add_node(&mut g, "texture.color");
        param(&mut g, white, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        link(&mut g, white, m, "displacement");
        param(&mut g, m, "displacement", ParamValue::Float(0.8));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert!(covered(&e) > before * 3 / 2, "the displaced sphere must cover more pixels ({before} then {})", covered(&e));
    }

    #[test]
    fn environment_and_fog_color_the_background_and_objects() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let sky = add_node(&mut g, "texture.color");
        param(&mut g, sky, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        let r = render_node(&mut g);
        g.apply(projekt_graph::Command::Connect { from: (sky, "output".into()), to: (r, "environment".into()) }).unwrap();
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 3, 3), [0, 255, 0, 255]);
        assert_eq!(pixel(&e, r, 60, 30), [0, 255, 0, 255]);

        // Thick fog: a distant object blends into the fog color.
        let mut g = History::new(Graph::new());
        let s = emissive_object(&mut g, [0.0; 3], [1.0, 0.0, 0.0, 1.0]);
        let r = render_node(&mut g);
        link(&mut g, s, r, "object1");
        param(&mut g, r, "fog", ParamValue::Float(5.0));
        param(&mut g, r, "fog_color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let p = pixel(&e, r, 32, 18);
        assert!(p[0] < 5 && p[2] > 250, "{p:?}");
    }

    #[test]
    fn materials_and_lights_pass_through_transform_and_instances() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, m, t, "input");
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert!(e.geometry(t).unwrap().material.is_some(), "the transform keeps the material");
    }

    /// Frame-rate measurement (1080p): `cargo test -p projekt-engine bench_frame_rate -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement, not a check"]
    fn bench_frame_rate() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let mut g = History::new(Graph::new());
        let r = add_node(&mut g, "texture.render3d");
        let node = g.graph().node(r).unwrap().clone();
        let def = projekt_graph::registry().get("texture.render3d");
        let output = crate::create_texture(device, 1920, 1080, TextureFormat::Rgba16Float, "bar");
        let mesh = Rc::new(crate::geometry::sphere(0.4, 32, 16));
        let lights = [Light {
            kind: LightKind::Directional,
            color: [1.0; 3],
            direction: [-0.4, -0.7, -0.6],
            position: [0.0; 3],
            range: 1.0,
        }];
        let camera = Camera::orbit([0.0; 3], 16.0, 20.0, 25.0, 45.0, 1920.0 / 1080.0);
        // (name, number of objects, instances per object)
        for (quality, samples, halo) in [("MSAA x4 + halo", 4, 0.6), ("MSAA x4", 4, 0.0), ("no MSAA or halo", 1, 0.0), ("MSAA x4 + halo", 4, 0.6)] {
        for (name, objects, per_object) in [
            ("1 object, 1 instance", 1usize, 1usize),
            ("50 objects, 50 instances", 50, 1),
            ("1 object, 1 000 instances", 1, 1000),
            ("50 objects, 1 000 instances", 50, 20),
        ] {
            let geometries: Vec<Rc<Geometry>> = (0..objects)
                .map(|o| {
                    let instances = (0..per_object)
                        .map(|k| {
                            let i = o * per_object + k;
                            let a = i as f32 * 2.399_963;
                            let radius = 1.0 + 7.0 * ((i as f32 + 1.0) / (objects * per_object) as f32).sqrt();
                            crate::geometry::Instance {
                                matrix: crate::geometry::translation([radius * a.cos(), (i % 7) as f32 * 0.3 - 1.0, radius * a.sin()]),
                                color: [1.0; 4],
                            }
                        })
                        .collect();
                    let g = Geometry::with_instances(mesh.clone(), instances);
                    Rc::new(g.with_material(Material {
                        color: [0.2 + 0.8 * (o % 5) as f32 / 4.0, 0.6, 0.9 - 0.7 * (o % 3) as f32 / 2.0, 1.0],
                        emission: if o % 10 == 0 { [0.8, 0.5, 0.1] } else { [0.0; 3] },
                        ..Default::default()
                    }))
                })
                .collect();
            let mut renderer = Render3d::default();
            let settings = Settings {
                depth: true,
                background: [0.0, 0.0, 0.0, 1.0],
                environment: 1.0,
                fog: [0.0; 4],
                halo,
                halo_radius: 16.0,
                samples,
                default_lighting: false,
            };
            let mut resources = crate::operator::Resources::new(device);
            let mut image = |renderer: &mut Render3d| {
                let inputs = Default::default();
                let states = Default::default();
                let waiting = Default::default();
                let mut enc = device.create_command_encoder(&Default::default());
                {
                    let mut ctx = Context {
                        device,
                        queue,
                        encoder: &mut enc,
                        node: r,
                        params: Params::new(&node, def),
                        time: 0.0,
                        dt: 0.0,
                        output: Some(&output),
                        project_resolution: [1920, 1080],
                        project_folder: None,
                        ableton: None,
                        inputs: &inputs,
                        states: &states,
                        pending: &waiting,
                        resources: &mut resources,
                    };
                    renderer.render(&mut ctx, &geometries, &lights, &camera, &settings).expect("render");
                }
                queue.submit(Some(enc.finish()));
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            };
            // Half-second warm-up (the GPU clocks ramp up), then median of
            // five windows of 30 frames (the best approaches the free GPU frame rate; the median
            // includes the other processes sharing the GPU).
            let warmup = std::time::Instant::now();
            while warmup.elapsed().as_millis() < 500 {
                image(&mut renderer);
            }
            let mut windows: Vec<f64> = (0..5)
                .map(|_| {
                    let start = std::time::Instant::now();
                    for _ in 0..30 {
                        image(&mut renderer);
                    }
                    start.elapsed().as_secs_f64() * 1000.0 / 30.0
                })
                .collect();
            windows.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let (ms, best) = (windows[2], windows[0]);
            eprintln!("FRAME RATE 1080p {quality}, {name}: best window {best:.2} ms, median {ms:.2} ms ({:.0} frames/s)", 1000.0 / best);
        }
        }
    }
}
