//! Image based lighting of `texture.render3d`: the maps derived from the equirectangular
//! texture connected to the `environment` input, and the WGSL that reads them.
//!
//! From the environment, a few render passes (recorded once, then again only when the texture or
//! its upstream version changes) derive:
//! - the radiance: a 512 x 256 copy with a full mip chain (finite, positive values), the source of
//!   the other maps;
//! - the diffuse irradiance: 32 x 16, the cosine weighted integral of the radiance around each
//!   normal, divided by pi (a uniform white environment gives 1);
//! - the specular map prefiltered by roughness: 256 x 128 with [`SPECULAR_LEVELS`] mips, mip `k`
//!   holding the GGX lobe of roughness `k / (SPECULAR_LEVELS - 1)` around the mirror direction
//!   (filtered importance sampling of the radiance mips);
//! - the BRDF lookup table of the split sum (scale and bias of F0, by `n.v` and roughness), made
//!   once per renderer: it does not depend on the environment.
//!
//! The object fragment shader then adds `kd * albedo * irradiance + prefiltered * (F * A + B)`,
//! times the intensity. The rotation turns the environment around the vertical axis at lookup
//! time: the maps are not computed again when it moves.

use crate::bindings::{Binding, BindingKind};
use crate::operator::NodeTexture;
use crate::render3d::{Draw, Render3dConfig, Render3dPipeline, Target3d};
use crate::Context;

/// Format of all the maps.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const RADIANCE_SIZE: (u32, u32) = (512, 256);
const IRRADIANCE_SIZE: (u32, u32) = (32, 16);
const SPECULAR_SIZE: (u32, u32) = (256, 128);
/// Mips of the prefiltered specular map: roughness 0, 0.2, 0.4, 0.6, 0.8 and 1.
pub(super) const SPECULAR_LEVELS: u32 = 6;
const BRDF_SIZE: u32 = 64;
/// Largest value kept from the environment (the largest finite half float is 65504).
const MAX_RADIANCE: f32 = 60000.0;

/// Equirectangular mapping shared by the precomputations and the render: `u` turns with the
/// azimuth `atan2(x, -z)`, `v` goes from the zenith (+Y, 0) to the nadir (-Y, 1). Same as the
/// background of the render.
const EQUIRECT_WGSL: &str = r#"
const PI: f32 = 3.141592654;

fn equirect_uv(d: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(atan2(d.x, -d.z) / (2.0 * PI) + 0.5, acos(clamp(d.y, -1.0, 1.0)) / PI);
}

fn equirect_direction(uv: vec2<f32>) -> vec3<f32> {
    let phi = (uv.x - 0.5) * 2.0 * PI;
    let theta = uv.y * PI;
    return vec3<f32>(sin(theta) * sin(phi), cos(theta), -sin(theta) * cos(phi));
}
"#;

/// Full-screen triangle and the uniforms of the precomputation passes (`u.p.xy`: size of the
/// target in pixels, `u.p.z` and `u.p.w`: pass settings).
const PASS_WGSL: &str = r#"
struct U { p: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return vec4<f32>(xy, 0.0, 1.0);
}
"#;

/// GGX helpers of the specular prefilter and of the BRDF table.
const GGX_WGSL: &str = r#"
fn hammersley(i: u32, n: u32) -> vec2<f32> {
    return vec2<f32>(f32(i) / f32(n), f32(reverseBits(i)) * 2.3283064365386963e-10);
}

// Half vector of GGX importance sampling around `n`, for `a` = roughness squared.
fn importance_ggx(xi: vec2<f32>, n: vec3<f32>, a: f32) -> vec3<f32> {
    let phi = 2.0 * PI * xi.x;
    let cos_theta = sqrt((1.0 - xi.y) / (1.0 + (a * a - 1.0) * xi.y));
    let sin_theta = sqrt(1.0 - cos_theta * cos_theta);
    let h = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tx = normalize(cross(up, n));
    let ty = cross(n, tx);
    return normalize(tx * h.x + ty * h.y + n * h.z);
}

fn ggx_distribution(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}
"#;

/// Copy of the source into the radiance map: 4 x 4 samples per texel (a big source is not
/// aliased), non finite and negative values removed. `u.p.z`: largest value kept.
const COPY_WGSL: &str = r#"
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 4; j = j + 1) {
        for (var i = 0; i < 4; i = i + 1) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / 4.0 - 0.5;
            let c = textureSampleLevel(src, smp, (pos.xy + offset) / u.p.xy, 0.0).rgb;
            sum = sum + clamp(select(vec3<f32>(0.0), c, c == c), vec3<f32>(0.0), vec3<f32>(u.p.z));
        }
    }
    return vec4<f32>(sum / 16.0, 1.0);
}
"#;

/// One mip of the radiance from the one above: a bilinear sample at the center of each 2 x 2
/// block is their mean.
const DOWNSAMPLE_WGSL: &str = r#"
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(src, smp, pos.xy / u.p.xy, 0.0).rgb, 1.0);
}
"#;

/// Diffuse irradiance divided by pi: the sum over every texel of radiance mip `u.p.z`, weighted
/// by the cosine and the solid angle of the texel.
const IRRADIANCE_WGSL: &str = r#"
@group(0) @binding(1) var radiance: texture_2d<f32>;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let n = equirect_direction(pos.xy / u.p.xy);
    let level = i32(u.p.z);
    let size = textureDimensions(radiance, level);
    let d_phi = 2.0 * PI / f32(size.x);
    let d_theta = PI / f32(size.y);
    var sum = vec3<f32>(0.0);
    for (var y = 0u; y < size.y; y = y + 1u) {
        let theta = (f32(y) + 0.5) * d_theta;
        let solid_angle = d_phi * d_theta * sin(theta);
        for (var x = 0u; x < size.x; x = x + 1u) {
            let d = equirect_direction((vec2<f32>(f32(x), f32(y)) + 0.5) / vec2<f32>(size));
            let w = max(dot(n, d), 0.0) * solid_angle;
            if w > 0.0 {
                sum = sum + textureLoad(radiance, vec2<u32>(x, y), level).rgb * w;
            }
        }
    }
    return vec4<f32>(sum / PI, 1.0);
}
"#;

/// Radiance prefiltered by the GGX lobe of roughness `u.p.z` (mirror direction = normal = view).
/// `u.p.w`: width of radiance mip 0. Each sample reads the radiance mip whose texels cover its
/// share of the lobe (filtered importance sampling), so 64 samples are enough.
const SPECULAR_WGSL: &str = r#"
@group(0) @binding(1) var radiance: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

const SAMPLES: u32 = 64u;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / u.p.xy;
    let roughness = u.p.z;
    if roughness <= 0.0 {
        return vec4<f32>(textureSampleLevel(radiance, smp, uv, 0.0).rgb, 1.0);
    }
    let n = equirect_direction(uv);
    let a = roughness * roughness;
    let texel_solid_angle = 4.0 * PI / (u.p.w * u.p.w * 0.5);
    let top = f32(textureNumLevels(radiance) - 1u);
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var i = 0u; i < SAMPLES; i = i + 1u) {
        let h = importance_ggx(hammersley(i, SAMPLES), n, a);
        let l = normalize(2.0 * dot(n, h) * h - n);
        let nl = dot(n, l);
        if nl > 0.0 {
            let nh = max(dot(n, h), 0.0);
            // n = v: the pdf of l is D(h) n.h / (4 v.h) = D(h) / 4.
            let pdf = ggx_distribution(nh, a) * 0.25 + 1e-4;
            let sample_solid_angle = 1.0 / (f32(SAMPLES) * pdf);
            let level = clamp(0.5 * log2(sample_solid_angle / texel_solid_angle) + 1.0, 0.0, top);
            sum = sum + textureSampleLevel(radiance, smp, equirect_uv(l), level).rgb * nl;
            weight = weight + nl;
        }
    }
    return vec4<f32>(sum / max(weight, 1e-4), 1.0);
}
"#;

/// Split sum BRDF table: red the scale and green the bias of F0, for `n.v` along x and the
/// roughness along y (Smith GGX visibility with the IBL `k` = roughness squared / 2).
const BRDF_WGSL: &str = r#"
const SAMPLES: u32 = 256u;

fn geometry_schlick(nx: f32, k: f32) -> f32 {
    return nx / (nx * (1.0 - k) + k);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / u.p.xy;
    let nv = max(uv.x, 1e-3);
    let roughness = uv.y;
    let a = roughness * roughness;
    let k = a / 2.0;
    let v = vec3<f32>(sqrt(1.0 - nv * nv), 0.0, nv);
    let n = vec3<f32>(0.0, 0.0, 1.0);
    var scale = 0.0;
    var bias = 0.0;
    for (var i = 0u; i < SAMPLES; i = i + 1u) {
        let h = importance_ggx(hammersley(i, SAMPLES), n, max(a, 1e-4));
        let l = normalize(2.0 * dot(v, h) * h - v);
        let nl = max(l.z, 0.0);
        let nh = max(h.z, 0.0);
        let vh = max(dot(v, h), 0.0);
        if nl > 0.0 {
            let g = geometry_schlick(nv, k) * geometry_schlick(nl, k);
            let visibility = g * vh / max(nh * nv, 1e-6);
            let fresnel = pow(1.0 - vh, 5.0);
            scale = scale + (1.0 - fresnel) * visibility;
            bias = bias + fresnel * visibility;
        }
    }
    return vec4<f32>(scale / f32(SAMPLES), bias / f32(SAMPLES), 0.0, 1.0);
}
"#;

/// Declarations of the object module when an environment lights the scene (bindings 16 to 19,
/// after those of the shadows). `scene.settings.w` is the rotation of the environment in radians.
pub(super) const OBJECT_ENVIRONMENT_WGSL: &str = r#"
@group(0) @binding(16) var env_irradiance: texture_2d<f32>;
@group(0) @binding(17) var env_specular: texture_2d<f32>;
@group(0) @binding(18) var env_brdf: texture_2d<f32>;
@group(0) @binding(19) var env_smp: sampler;
"#;

/// Direction of the environment seen along `d` once it is turned by `scene.settings.w` around
/// +Y, and its equirectangular coordinates. Shared by the background and the objects.
pub(super) const ENVIRONMENT_UV_WGSL: &str = r#"
fn environment_uv(d: vec3<f32>) -> vec2<f32> {
    let c = cos(scene.settings.w);
    let s = sin(scene.settings.w);
    let r = vec3<f32>(c * d.x + s * d.z, d.y, c * d.z - s * d.x);
    return vec2<f32>(atan2(r.x, -r.z) / 6.283185307 + 0.5, acos(clamp(r.y, -1.0, 1.0)) / 3.141592654);
}
"#;

/// Image based lighting added to `color` in the object fragment shader (after the lights,
/// before the render mode variants and the fog). `metal` and `unlit` come from the shader.
pub(super) const OBJECT_ENVIRONMENT_LIGHT_WGSL: &str = r#"
    if !unlit {
        let rough = clamp(s.rugosite, 0.0, 1.0);
        let nv = clamp(dot(s.normale, v), 1e-4, 1.0);
        let f0 = mix(vec3<f32>(0.04), s.couleur.rgb, metal);
        let fresnel = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0);
        let kd = (vec3<f32>(1.0) - fresnel) * (1.0 - metal);
        let irradiance = textureSampleLevel(env_irradiance, env_smp, environment_uv(s.normale), 0.0).rgb;
        let reflected = reflect(-v, s.normale);
        let top = f32(textureNumLevels(env_specular) - 1u);
        let prefiltered = textureSampleLevel(env_specular, env_smp, environment_uv(reflected), rough * top).rgb;
        let lut = clamp(vec2<f32>(nv, rough), vec2<f32>(0.5 / 64.0), vec2<f32>(1.0 - 0.5 / 64.0));
        let ab = textureSampleLevel(env_brdf, env_smp, lut, 0.0).rg;
        color = color + (kd * s.couleur.rgb * irradiance + prefiltered * (fresnel * ab.x + ab.y)) * scene.settings.z;
    }
"#;

/// Binding kinds of [`OBJECT_ENVIRONMENT_WGSL`].
pub(super) const OBJECT_BINDINGS: [BindingKind; 4] =
    [BindingKind::FilterableTexture, BindingKind::FilterableTexture, BindingKind::FilterableTexture, BindingKind::Sampler];

/// What the maps were computed from.
struct SourceKey {
    texture: wgpu::Texture,
    version: u64,
}

struct Maps {
    radiance: wgpu::Texture,
    irradiance: wgpu::Texture,
    irradiance_view: wgpu::TextureView,
    specular: wgpu::Texture,
    specular_view: wgpu::TextureView,
}

/// The lighting maps of an environment, kept between frames.
#[derive(Default)]
pub(super) struct EnvironmentLight {
    maps: Option<Maps>,
    brdf: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// Linear filtering with mips, repeated along `u` (the seam of the equirectangular image)
    /// and clamped along `v` (the poles).
    sampler: Option<wgpu::Sampler>,
    source: Option<SourceKey>,
    /// Number of times the maps were computed (for the tests).
    pub(super) computed: usize,
}

fn map_texture(device: &wgpu::Device, (w, h): (u32, u32), levels: u32, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// View of the single mip `level` of `texture`.
fn mip_view(texture: &wgpu::Texture, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() })
}

fn mip_size((w, h): (u32, u32), level: u32) -> (u32, u32) {
    ((w >> level).max(1), (h >> level).max(1))
}

/// Number of mips of a full chain down to 1 texel along the largest side.
fn full_chain((w, h): (u32, u32)) -> u32 {
    32 - w.max(h).leading_zeros()
}

impl EnvironmentLight {
    /// Computes the maps again if `source` (or its `version`) is not what they were made from.
    pub(super) fn update(&mut self, ctx: &mut Context<'_>, source: &NodeTexture, version: u64) -> Result<(), String> {
        let device = ctx.device;
        self.sampler.get_or_insert_with(|| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("projekt.render3d.environment"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        });
        if self.brdf.is_none() {
            let texture = map_texture(device, (BRDF_SIZE, BRDF_SIZE), 1, "projekt.render3d.brdf");
            let view = texture.create_view(&Default::default());
            let pipeline = pass_pipeline(ctx, "render3d.environment.brdf", &[], &format!("{GGX_WGSL}{BRDF_WGSL}"))?;
            let size = BRDF_SIZE as f32;
            run_pass(ctx, &pipeline, &view, [size, size, 0.0, 0.0], Vec::new());
            self.brdf = Some((texture, view));
        }
        if self.source.as_ref().is_some_and(|k| k.texture == source.texture && k.version == version) && self.maps.is_some() {
            return Ok(());
        }
        let maps = self.maps.get_or_insert_with(|| {
            let irradiance = map_texture(device, IRRADIANCE_SIZE, 1, "projekt.render3d.irradiance");
            let specular = map_texture(device, SPECULAR_SIZE, SPECULAR_LEVELS, "projekt.render3d.specular");
            Maps {
                radiance: map_texture(device, RADIANCE_SIZE, full_chain(RADIANCE_SIZE), "projekt.render3d.radiance"),
                irradiance_view: irradiance.create_view(&Default::default()),
                irradiance,
                specular_view: specular.create_view(&Default::default()),
                specular,
            }
        });
        let (radiance, irradiance, specular) = (maps.radiance.clone(), maps.irradiance.clone(), maps.specular.clone());
        let sampler = self.sampler.clone().expect("environment sampler");
        let clamped = ctx.sampler().clone();
        let filtered = [BindingKind::FilterableTexture, BindingKind::Sampler];

        // Radiance: copy, then its mip chain.
        let copy = pass_pipeline(ctx, "render3d.environment.copy", &filtered, COPY_WGSL)?;
        let (w, h) = RADIANCE_SIZE;
        let target = mip_view(&radiance, 0);
        run_pass(ctx, &copy, &target, [w as f32, h as f32, MAX_RADIANCE, 0.0], vec![Binding::Texture(&source.view), Binding::Sampler(&clamped)]);
        let downsample = pass_pipeline(ctx, "render3d.environment.downsample", &filtered, DOWNSAMPLE_WGSL)?;
        for level in 1..radiance.mip_level_count() {
            let (above, target) = (mip_view(&radiance, level - 1), mip_view(&radiance, level));
            let (w, h) = mip_size(RADIANCE_SIZE, level);
            run_pass(ctx, &downsample, &target, [w as f32, h as f32, 0.0, 0.0], vec![Binding::Texture(&above), Binding::Sampler(&sampler)]);
        }
        let all = radiance.create_view(&Default::default());

        // Irradiance, from the 64 x 32 mip of the radiance.
        let pipeline = pass_pipeline(ctx, "render3d.environment.irradiance", &[BindingKind::FilterableTexture], IRRADIANCE_WGSL)?;
        let (w, h) = IRRADIANCE_SIZE;
        let level = (RADIANCE_SIZE.0 / 64).trailing_zeros();
        run_pass(ctx, &pipeline, &mip_view(&irradiance, 0), [w as f32, h as f32, level as f32, 0.0], vec![Binding::Texture(&all)]);

        // Specular, one roughness per mip.
        let pipeline = pass_pipeline(ctx, "render3d.environment.specular", &filtered, &format!("{GGX_WGSL}{SPECULAR_WGSL}"))?;
        for level in 0..SPECULAR_LEVELS {
            let (w, h) = mip_size(SPECULAR_SIZE, level);
            let roughness = level as f32 / (SPECULAR_LEVELS - 1) as f32;
            let p = [w as f32, h as f32, roughness, RADIANCE_SIZE.0 as f32];
            run_pass(ctx, &pipeline, &mip_view(&specular, level), p, vec![Binding::Texture(&all), Binding::Sampler(&sampler)]);
        }
        self.source = Some(SourceKey { texture: source.texture.clone(), version });
        self.computed += 1;
        Ok(())
    }

    /// Bindings of [`OBJECT_ENVIRONMENT_WGSL`] (after [`EnvironmentLight::update`]).
    pub(super) fn bindings(&self) -> [Binding<'_>; 4] {
        let maps = self.maps.as_ref().expect("environment maps");
        [
            Binding::Texture(&maps.irradiance_view),
            Binding::Texture(&maps.specular_view),
            Binding::Texture(&self.brdf.as_ref().expect("BRDF table").1),
            Binding::Sampler(self.sampler.as_ref().expect("environment sampler")),
        ]
    }

    /// The sampler of the maps, repeated along `u`: also the one of the background.
    pub(super) fn sampler(&self) -> Option<&wgpu::Sampler> {
        self.sampler.as_ref()
    }

    /// Frees the maps of the environment (the BRDF table, small and constant, stays).
    pub(super) fn release(&mut self) {
        self.maps = None;
        self.source = None;
    }

    pub(super) fn bytes(&self) -> u64 {
        let texture = |t: &wgpu::Texture| -> u64 {
            (0..t.mip_level_count()).map(|l| {
                let (w, h) = mip_size((t.width(), t.height()), l);
                crate::texture_bytes(w, h, 1, 8)
            }).sum()
        };
        let maps = self.maps.as_ref().map_or(0, |m| texture(&m.radiance) + texture(&m.irradiance) + texture(&m.specular));
        maps + self.brdf.as_ref().map_or(0, |(t, _)| texture(t))
    }
}

/// Pipeline of a precomputation pass: uniforms at binding 0, then `bindings`.
fn pass_pipeline(ctx: &mut Context<'_>, key: &str, bindings: &[BindingKind], fragment: &str) -> Result<std::rc::Rc<Render3dPipeline>, String> {
    let mut config = Render3dConfig::new(FORMAT);
    config.depth = false;
    config.bindings = std::iter::once(BindingKind::Uniform).chain(bindings.iter().copied()).collect();
    ctx.pipeline_3d(key, &config, || format!("{EQUIRECT_WGSL}{PASS_WGSL}{fragment}"))
}

/// Records a precomputation pass into `target`, with a bind group of its own (the slots of the
/// node are those of the scene, recorded in the same order every frame).
fn run_pass(ctx: &mut Context<'_>, pipeline: &Render3dPipeline, target: &wgpu::TextureView, p: [f32; 4], bindings: Vec<Binding<'_>>) {
    let mut all = vec![Binding::Uniform(bytemuck::cast_slice(&p))];
    all.extend(bindings);
    pipeline.draw(
        ctx.device,
        ctx.encoder,
        &Target3d { color: target, depth: None, background: [0.0, 0.0, 0.0, 1.0] },
        &all,
        &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 },
    );
}
