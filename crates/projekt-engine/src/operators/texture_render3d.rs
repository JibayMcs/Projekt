//! `texture.render3d`: renders a 3D scene (objects with material, lights, camera) into a
//! texture. A single pass draws the background, then one instanced call per object, with
//! depth, optional MSAA and, for the halo, a second target that receives the emission
//! alone. The halo is this blurred emission (two separable iterations at half resolution)
//! then added to the image. See `docs/scene-3d.md`.
//!
//! Per-vertex colors ([`Mesh::colors`]) are a third vertex stream multiplied into the base
//! color in every mode. A point cloud (vertices without triangles) is always drawn as points:
//! with the material's point settings if it is in Points mode, otherwise round points of
//! [`CLOUD_POINT_SIZE`] pixels. A vertex with a zero normal is unlit (its color is shown as is,
//! fog and emission still apply): point clouds without normals keep their colors. In Points
//! mode the vertex alpha fades the points by ordered dithering (objects stay opaque).
//!
//! The deformers of a geometry ([`Geometry::deformers`]) run in the object vertex shader
//! ([`crate::deform_gpu`]): the packed stack is bound at binding [`DEFORM_BINDING`] and applied
//! to every vertex before the instance transform, in the Surface mode (indexed draw, color
//! deformers recolor the vertices) and the Points mode. The mesh buffers stay those of the
//! undeformed mesh, so an animated stack costs no per point work on the CPU. The wireframe
//! (its vertices are not the mesh vertices) and stacks deeper than
//! [`crate::deform_gpu::MAX_GPU_DEFORMERS`] draw the CPU bake ([`Geometry::baked`]) instead.
//!
//! The Gaussian splats of a geometry ([`Geometry::splats`]) are drawn after all the meshes,
//! sorted back to front on the GPU, with premultiplied blending and a depth test against the
//! meshes (no depth writes): see [`crate::splat_render`]. Their instances place them; their
//! material is ignored; the fog applies; they leave the `depth` output to the meshes. Their
//! deformers run in the preprocessing pass of the splat renderer (the cloud is uploaded once),
//! except for stacks too deep for the GPU, whose bake is drawn.
//!
//! The GPU particles of a geometry ([`Geometry::particles`]) are drawn as points with the meshes,
//! or as blended sprites after the splats, without lighting nor shadows: see [`particles`].
//!
//! The material shaders (`fn material` of `geometry.shader_material` and `geometry.material`) see a
//! stable contract, documented in `docs/scene-3d.md`: `Surface`, `color_tex`, `emission_tex`,
//! `displacement_tex`, `tex1` to `tex4`, the sampler `smp` and `sample_tex`. The object pipelines
//! bind them in this order (group 0): 0 scene uniforms, 1 object uniforms, 2 `color_tex`,
//! 3 `emission_tex`, 4 `displacement_tex`, 5 `smp`, 6 deformers, 7 to 10 `tex1` to `tex4`. An
//! unconnected texture is bound as the empty texture of the engine.
//!
//! Cast shadows: every directional or spot light with [`crate::material::ShadowSettings::cast`]
//! draws a depth map before the scene pass (see [`ShadowMaps`]), with the object vertex shader
//! itself (instances, displacement and GPU deformers included) and the light as the camera. When
//! a light is a spot or casts shadows, the object module gets the variant of [`SHADOW_WGSL`]
//! (bindings 11 to 15: the `Shadows` uniforms and the four maps); otherwise it is unchanged, so
//! the scenes without shadows render exactly as before them.
//!
//! Environment: a texture on the `environment` input (equirectangular) is drawn as the background
//! (unless `environment_background` is off) and lights the objects (image based lighting, see
//! [`environment`]): its maps are computed when the texture changes, the object module gets the
//! variant with bindings 16 to 19 (after those of the shadows, so it also has them). Without it
//! the module has none of this code. The `metallic` of a material removes its diffuse part and
//! tints its highlights (lights and environment); at 0 the lighting is the one of before.
//!
//! Panoramic projections (`projection` other than perspective, see
//! [`super::texture_projection`]): the scene is drawn six times from the camera position, one
//! 90 degree face of a cube aligned with the camera per view (pipelines, buffers and shadow maps
//! are those of the single view; the scene uniforms, the splat sort and the targets are per face
//! and kept between frames), then one pass reprojects the faces into the output. The halo is
//! applied to the reprojected image, so it has no seam between faces, and the `depth` output is
//! then the distance to the camera instead of the depth along its axis. The field of view and the
//! lens shift of the camera are not used.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use projekt_graph::TextureFormat;
use wgpu::util::DeviceExt;

use super::scene_3d;
use super::texture_projection::{CUBE_FACES, PROJECTION_WGSL, Projection};

#[path = "texture_render3d/environment.rs"]
mod environment;
#[path = "texture_render3d/particles.rs"]
mod particles;
use crate::gpu_state::DepthBuffer;
use crate::geometry::Geometry;
use crate::bindings::{Binding, BindingKind};
use crate::deform_gpu::{MAX_PACKED_WORDS, deform_wgsl};
use crate::material::{LightKind, Light, Material, RenderMode, ShaderKind};
use crate::geometry::{Instance, Mesh, Vertex};
use crate::operator::NodeTexture;
use crate::fullscreen::{Uniforms, header};
use crate::render3d::{Camera, Mat4, Render3dConfig, Draw, Target3d, VertexLayout, ScenePass, Render3dPipeline};
use crate::{Context, Operator, Params, OpResult, operator};

/// Diameter in pixels of the points of a point cloud whose material is not in Points mode.
pub(crate) const CLOUD_POINT_SIZE: f32 = 2.0;
const LIGHTS_MAX: usize = 4;
/// Binding of the deformer stack in the object pipelines (group 0).
const DEFORM_BINDING: u32 = 6;

/// Shared declarations: the scene uniforms (group 0, binding 0).
const SCENE_WGSL: &str = r#"
struct Scene {
    vp: mat4x4<f32>,
    // xyz: camera position, w: time in seconds
    camera: vec4<f32>,
    // rgb: fog color, w: density
    fog: vec4<f32>,
    // x: number of lights, y: 1 if environment, z: environment brightness, w: environment
    // rotation around +Y in radians
    settings: vec4<f32>,
    // Camera basis to recover the direction of a pixel: right, up, forward (towards the middle
    // of the image, lens shift included).
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // xyz: direction towards the light or position, w: 1 ambient, 2 directional, 3 point
    light_a: array<vec4<f32>, 4>,
    // rgb: color (intensity included), w: range
    light_b: array<vec4<f32>, 4>,
    // x, y: target size in pixels, z: near plane, w: far plane
    viewport: vec4<f32>,
};
@group(0) @binding(0) var<uniform> scene: Scene;
"#;

/// Background: full-screen triangle at maximum depth, which samples the environment
/// (equirectangular projection) in the direction of the pixel.
const BACKGROUND_WGSL: &str = r#"
@group(0) @binding(1) var env: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
/*ENVIRONMENT_UV*/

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
    let uv = environment_uv(d);
    var o: Output;
    o.color = vec4<f32>(textureSampleLevel(env, smp, uv, 0.0).rgb * scene.settings.z, 1.0);
    /*EMISSION_VALUE*/
    return o;
}
"#;

/// Objects: displaced vertices, Blinn-Phong lighting, emission, fog. The user
/// can redefine `material` (see [`DEFAULT_SHADER`]); their code is placed BEFORE this module
/// so that the line numbers of an error are theirs.
const OBJECT_WGSL: &str = r#"
struct ObjectUniforms {
    color: vec4<f32>,
    // rgb: emission, w: roughness
    emission: vec4<f32>,
    // x: color texture, y: emission texture, z: displacement, w: displacement texture
    options: vec4<f32>,
    // x: render mode, y: line width or point diameter in pixels, z: 1 if edges only (wireframe)
    // or round (points), w: size attenuation (points)
    mode: vec4<f32>,
    // rgb: wireframe color, w: points mode only, one point drawn every `w` mesh vertices
    wire: vec4<f32>,
    // p1 to p8 of a color shader
    values: array<vec4<f32>, 2>,
    // c1 and c2 of a color shader
    colors: array<vec4<f32>, 2>,
    // x: metallic (0: dielectric, 1: metal)
    pbr: vec4<f32>,
    /*OBJECT_SHADOW_FIELD*/
};
@group(0) @binding(1) var<uniform> obj: ObjectUniforms;
@group(0) @binding(2) var color_tex: texture_2d<f32>;
@group(0) @binding(3) var emission_tex: texture_2d<f32>;
@group(0) @binding(4) var displacement_tex: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;
// Extra textures of the material shaders (`tex1` to `tex4`, empty when not connected).
@group(0) @binding(7) var tex1: texture_2d<f32>;
@group(0) @binding(8) var tex2: texture_2d<f32>;
@group(0) @binding(9) var tex3: texture_2d<f32>;
@group(0) @binding(10) var tex4: texture_2d<f32>;

// Samples a texture of the material at `uv` (linear filtering, mip 0), e.g. `sample_tex(tex1, s.uv)`.
fn sample_tex(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(t, smp, uv, 0.0);
}

struct Surface {
    couleur: vec4<f32>,
    emission: vec3<f32>,
    rugosite: f32,
    position: vec3<f32>,
    normale: vec3<f32>,
    uv: vec2<f32>,
    temps: f32,
    // Index of the instance in the object (0 without instances), its time offset in seconds and
    // its free value (see `geometry.instances`).
    instance_index: u32,
    instance_time: f32,
    instance_value: f32,
};
/*PRIVATE_VARS*/
/*SHADOW_DECLARATIONS*/
/*ENVIRONMENT_DECLARATIONS*/

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) wp: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) c: vec4<f32>,
    // Locations 4 and 5 are those of the render mode variants.
    @location(6) @interpolate(flat) instance: u32,
    // x: time offset, y: free value
    @location(7) @interpolate(flat) instance_data: vec2<f32>,
    /*S_FIELDS*/
};
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@vertex
fn vs(
    @location(0) p_in: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) c: vec4<f32>,
    @location(8) instance_data: vec2<f32>,
    @location(9) vc_in: vec4<f32>,
    @builtin(vertex_index) vi: u32,
    @builtin(instance_index) instance: u32,
    /*VS_PARAMS*/
) -> S {
    // Deformers of the geometry, in the local space of the mesh (an empty stack changes
    // nothing). Indexed draws: `vi` is the mesh vertex. Points: six vertices per point, one
    // point kept every `obj.wire.w` mesh vertices.
    var point = vi;
    if obj.mode.x > 1.5 {
        point = (vi / 6u) * u32(obj.wire.w);
    }
    let deformed = deform_point(point, p_in, vc_in);
    var p = deformed.position;
    var normal = n;
    // Clamped like the colors of a baked mesh.
    var vc = clamp(deformed.color, vec4<f32>(0.0), vec4<f32>(1.0));
    /*PLACE*/
    let m = mat4x4<f32>(m0, m1, m2, m3);
    // Cofactors of the 3x3 part: the normal stays correct with a non-uniform scale. A zero
    // normal stays zero: the vertex is unlit.
    let nr = normal.x * cross(m1.xyz, m2.xyz) + normal.y * cross(m2.xyz, m0.xyz) + normal.z * cross(m0.xyz, m1.xyz);
    let nn = select(vec3<f32>(0.0), normalize(nr), dot(nr, nr) > 1e-20);
    var wp = (m * vec4<f32>(p, 1.0)).xyz;
    if obj.options.w > 0.5 {
        wp = wp + nn * luminance(textureSampleLevel(displacement_tex, smp, uv, 0.0).rgb) * obj.options.z;
    }
    var o: S;
    o.pos = scene.vp * vec4<f32>(wp, 1.0);
    o.wp = wp;
    o.n = nn;
    o.uv = uv;
    o.c = c * vc;
    o.instance = instance;
    o.instance_data = instance_data;
    /*VS_POST*/
    return o;
}

@fragment
fn fs(i: S) -> Output {
    /*FS_PRE*/
    let v = normalize(scene.camera.xyz - i.wp);
    let unlit = dot(i.n, i.n) < 1e-12;
    var n = select(normalize(i.n), v, unlit);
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
    var s = Surface(base, emission, obj.emission.w, i.wp, n, i.uv, scene.camera.w, i.instance, i.instance_data.x, i.instance_data.y);
    /*MATERIAL_CALL*/

    var diffuse = vec3<f32>(0.0);
    var specular = vec3<f32>(0.0);
    let exponent = mix(256.0, 4.0, s.rugosite);
    let strength = (1.0 - s.rugosite) * 0.6;
    if unlit {
        diffuse = vec3<f32>(1.0);
    }
    for (var k = 0u; k < u32(scene.settings.x) && !unlit; k = k + 1u) {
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
        /*LIGHT_EXTENSION*/
        let ndl = max(dot(s.normale, l), 0.0);
        diffuse = diffuse + b.rgb * ndl * att;
        if ndl > 0.0 {
            let h = normalize(l + v);
            specular = specular + b.rgb * att * strength * pow(max(dot(s.normale, h), 0.0), exponent);
        }
    }
    // A metal has no diffuse part and tints its highlights (both unchanged at metallic 0).
    let metal = select(clamp(obj.pbr.x, 0.0, 1.0), 0.0, unlit);
    var color = s.couleur.rgb * diffuse * (1.0 - metal) + specular * mix(vec3<f32>(1.0), s.couleur.rgb, metal) + s.emission;
    /*ENVIRONMENT_LIGHT*/
    /*FS_POST*/
    let camera_dist = length(scene.camera.xyz - i.wp);
    let haze = 1.0 - exp(-scene.fog.w * camera_dist);
    color = mix(color, scene.fog.rgb, haze);
    var o: Output;
    o.color = vec4<f32>(color, 1.0);
    /*EMISSION_VALUE*/
    return o;
}
"#;

/// Field of the object uniforms read by the shadows: x is 1 if the object receives them.
const SHADOW_OBJECT_FIELD_WGSL: &str = "shadow: vec4<f32>,";

/// Shadow maps and spot lights (the variant of the object module drawn when a light is a spot
/// or casts shadows). The maps are read with `textureLoad` and compared by hand: a 2 x 2
/// bilinear PCF, repeated on a 4 x 4 grid spread over the softness radius.
const SHADOW_WGSL: &str = r#"
struct ShadowLight {
    vp: mat4x4<f32>,
    // xyz: axis of a spot (direction of the rays), w: cosine of its outer half angle
    spot: vec4<f32>,
    // x: cosine of the inner half angle of a spot, y: 1 if the light has a shadow map,
    // z: bias in texels, w: PCF radius in texels
    params: vec4<f32>,
    // x: side of the map in texels, y: world size of a texel (at distance 1 for a spot),
    // z: 1 for a perspective map (spot)
    map: vec4<f32>,
};
struct Shadows { lights: array<ShadowLight, 4> };
@group(0) @binding(11) var<uniform> shadows: Shadows;
@group(0) @binding(12) var shadow_map0: texture_depth_2d;
@group(0) @binding(13) var shadow_map1: texture_depth_2d;
@group(0) @binding(14) var shadow_map2: texture_depth_2d;
@group(0) @binding(15) var shadow_map3: texture_depth_2d;

fn shadow_depth(k: u32, texel: vec2<i32>) -> f32 {
    switch k {
        case 0u: { return textureLoad(shadow_map0, texel, 0); }
        case 1u: { return textureLoad(shadow_map1, texel, 0); }
        case 2u: { return textureLoad(shadow_map2, texel, 0); }
        default: { return textureLoad(shadow_map3, texel, 0); }
    }
}

// 1 if `depth` is in front of the map at `texel` (lit), 0 behind it (in the shadow).
fn shadow_test(k: u32, texel: vec2<i32>, size: i32, depth: f32) -> f32 {
    let t = clamp(texel, vec2<i32>(0), vec2<i32>(size - 1));
    return select(0.0, 1.0, depth <= shadow_depth(k, t));
}

// Bilinear PCF: the four texels around `coord` (in texels), weighted by their distance.
fn shadow_bilinear(k: u32, coord: vec2<f32>, size: i32, depth: f32) -> f32 {
    let c = coord - 0.5;
    let base = vec2<i32>(floor(c));
    let f = fract(c);
    let t00 = shadow_test(k, base, size, depth);
    let t10 = shadow_test(k, base + vec2<i32>(1, 0), size, depth);
    let t01 = shadow_test(k, base + vec2<i32>(0, 1), size, depth);
    let t11 = shadow_test(k, base + vec2<i32>(1, 1), size, depth);
    return mix(mix(t00, t10, f.x), mix(t01, t11, f.x), f.y);
}

// Part of light `k` reaching `p` (normal `n`, direction towards the light `l`), from 0 to 1.
fn shadow_factor(k: u32, p: vec3<f32>, n: vec3<f32>, l: vec3<f32>) -> f32 {
    let sl = shadows.lights[k];
    if sl.params.y < 0.5 || obj.shadow.x < 0.5 {
        return 1.0;
    }
    var texel = sl.map.y;
    if sl.map.z > 0.5 {
        texel = texel * length(scene.light_a[k].xyz - p);
    }
    // Moves the point towards the light and off its surface by `bias` texels: no acne.
    let q = p + (n + l) * (sl.params.z * texel);
    let c = sl.vp * vec4<f32>(q, 1.0);
    if c.w <= 0.0 {
        return 1.0;
    }
    let ndc = c.xyz / c.w;
    if abs(ndc.x) > 1.0 || abs(ndc.y) > 1.0 {
        return 1.0;
    }
    // Beyond the far plane of the map: behind every caster.
    let depth = clamp(ndc.z, 0.0, 1.0);
    let size = i32(sl.map.x);
    let coord = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * sl.map.x;
    let radius = sl.params.w;
    if radius < 0.01 {
        return shadow_bilinear(k, coord, size, depth);
    }
    var sum = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        for (var j = 0; j < 4; j = j + 1) {
            let o = (vec2<f32>(f32(i), f32(j)) - 1.5) * (radius / 1.5);
            sum = sum + shadow_bilinear(k, coord + o, size, depth);
        }
    }
    return sum / 16.0;
}
"#;

/// Spot cone and shadows in the light loop of the object fragment shader.
const LIGHT_EXTENSION_WGSL: &str = r#"
        if kind == 4 {
            let d = a.xyz - s.position;
            let dist = max(length(d), 1e-4);
            l = d / dist;
            att = 1.0 / (1.0 + (dist * dist) / (b.w * b.w));
            let cone = shadows.lights[k];
            att = att * smoothstep(cone.spot.w, cone.params.x, dot(-l, cone.spot.xyz));
        }
        if att > 0.0 && dot(s.normale, l) > 0.0 {
            att = att * shadow_factor(k, s.position, s.normale, l);
        }
"#;

/// Default material: the surface as is.
const DEFAULT_SHADER: &str = "fn material(s: Surface) -> Surface { return s; }\n";

/// Default `material` of a color shader (never used as is: the node always carries code).
const DEFAULT_COLOR_SHADER: &str = r#"fn material(s: Surface) -> vec4<f32> { return s.couleur; }
"#;

/// Declarations of a color shader: `p1` to `p8`, `c1`, `c2` and `emissive` (added to the
/// emission, unlit) are module variables the code reads and writes.
const COLOR_VARS_WGSL: &str = r#"
var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;
var<private> p5: f32;
var<private> p6: f32;
var<private> p7: f32;
var<private> p8: f32;
var<private> c1: vec4<f32>;
var<private> c2: vec4<f32>;
var<private> emissive: vec3<f32>;
"#;

const COLOR_CALL_WGSL: &str = r#"
    {
    p1 = obj.values[0].x;
    p2 = obj.values[0].y;
    p3 = obj.values[0].z;
    p4 = obj.values[0].w;
    p5 = obj.values[1].x;
    p6 = obj.values[1].y;
    p7 = obj.values[1].z;
    p8 = obj.values[1].w;
    c1 = obj.colors[0];
    c2 = obj.colors[1];
    emissive = vec3<f32>(0.0);
    s.couleur = material(s);
    s.emission = s.emission + emissive;
    }
"#;

/// Wireframe: the vertices are not shared (three per triangle, drawn without indices), so the
/// corner of the triangle tells the barycentric coordinates, hence the distance to the edges.
const WIRE_WGSL: [&str; 6] = [
    "@location(4) bary: vec3<f32>,",
    "",
    "o.bary = vec3<f32>(f32(vi % 3u == 0u), f32(vi % 3u == 1u), f32(vi % 3u == 2u));",
    r#"
    let fw = fwidth(i.bary);
    let edge_px = min(i.bary.x / max(fw.x, 1e-6), min(i.bary.y / max(fw.y, 1e-6), i.bary.z / max(fw.z, 1e-6)));
    let half_width = obj.mode.y * 0.5;
    var line = 1.0;
    if obj.mode.z > 0.5 {
        if edge_px > half_width {
            discard;
        }
    } else {
        line = 1.0 - smoothstep(half_width - 0.5, half_width + 0.5, edge_px);
    }
"#,
    "color = mix(color, obj.wire.rgb, line);",
    "",
];

/// Points: six vertices per mesh vertex (drawn without indices), expanded into a screen-aligned
/// square of `obj.mode.y` pixels, divided by `1 + attenuation * distance`.
const POINTS_WGSL: [&str; 6] = [
    "@location(4) corner: vec2<f32>, @location(5) point_alpha: f32,",
    "",
    r#"
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vi % 6u];
    let size = obj.mode.y / (1.0 + obj.mode.w * length(scene.camera.xyz - wp));
    o.pos = vec4<f32>(o.pos.xy + corner * size / scene.viewport.xy * o.pos.w, o.pos.z, o.pos.w);
    o.corner = corner;
    o.point_alpha = vc.a;
"#,
    r#"
    if obj.mode.z > 0.5 && dot(i.corner, i.corner) > 1.0 { discard; }
    // Vertex alpha: interleaved gradient noise dithering (screen-door transparency).
    let dither = fract(52.9829189 * fract(dot(i.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    if i.point_alpha < 0.999 && i.point_alpha <= dither { discard; }
"#,
    "",
    "",
];

/// Complete WGSL module of an object pipeline: the user code (BEFORE, so that the line numbers
/// of an error are theirs), the scene, the object, then the variant for the render mode.
pub(crate) fn object_source(code: Option<&str>, kind: ShaderKind, mode: RenderMode, halo: bool) -> String {
    object_source_with(code, kind, mode, halo, false, false, None)
}

/// [`object_source`], with the shadow maps and the spot lights if `lights` (bindings 11 to 15,
/// see [`SHADOW_WGSL`]), and the image based lighting if `environment` (bindings 16 to 19, see
/// [`environment::OBJECT_ENVIRONMENT_WGSL`]; it needs `lights` for the numbering of its
/// bindings). Without them the module is the one of before the shadows and the environment.
/// `swarm`: the variant that draws the mesh once per particle, with the bindings of
/// [`particles::MESH_BINDINGS`] from this one (surface mode only).
fn object_source_with(
    code: Option<&str>,
    kind: ShaderKind,
    mode: RenderMode,
    halo: bool,
    lights: bool,
    environment: bool,
    swarm: Option<usize>,
) -> String {
    debug_assert!(lights || !environment, "the environment bindings follow those of the shadows");
    let mut source = format!("{}\n{}{}{}", code.unwrap_or(""), SCENE_WGSL, deform_wgsl(0, DEFORM_BINDING), OBJECT_WGSL);
    if code.is_none() {
        source.push('\n');
        source.push_str(if kind == ShaderKind::Color { DEFAULT_COLOR_SHADER } else { DEFAULT_SHADER });
    }
    let (private_vars, call) = match kind {
        ShaderKind::Color => (COLOR_VARS_WGSL, COLOR_CALL_WGSL),
        ShaderKind::Surface => ("", "s = material(s);"),
    };
    let [s_fields, vs_params, vs_post, fs_pre, fs_post, _] = match mode {
        RenderMode::Surface => ["", "", "", "", "", ""],
        RenderMode::Wireframe => WIRE_WGSL,
        RenderMode::Points => POINTS_WGSL,
    };
    let (vs_post, fs_pre, place) = match swarm {
        Some(first) => {
            source.push_str(&particles::mesh_declarations(first));
            (particles::MESH_VS_POST, particles::MESH_FS_PRE, particles::MESH_PLACE_WGSL)
        }
        None => (vs_post, fs_pre, ""),
    };
    let source = source
        .replace("/*PRIVATE_VARS*/", private_vars)
        .replace("/*MATERIAL_CALL*/", call)
        .replace("/*S_FIELDS*/", s_fields)
        .replace("/*VS_PARAMS*/", vs_params)
        .replace("/*VS_POST*/", vs_post)
        .replace("/*PLACE*/", place)
        .replace("/*FS_PRE*/", fs_pre)
        .replace("/*FS_POST*/", fs_post)
        .replace("/*OBJECT_SHADOW_FIELD*/", if lights { SHADOW_OBJECT_FIELD_WGSL } else { "" })
        .replace("/*SHADOW_DECLARATIONS*/", if lights { SHADOW_WGSL } else { "" })
        .replace("/*LIGHT_EXTENSION*/", if lights { LIGHT_EXTENSION_WGSL } else { "" })
        .replace(
            "/*ENVIRONMENT_DECLARATIONS*/",
            &if environment { format!("{}{}", environment::OBJECT_ENVIRONMENT_WGSL, environment::ENVIRONMENT_UV_WGSL) } else { String::new() },
        )
        .replace("/*ENVIRONMENT_LIGHT*/", if environment { environment::OBJECT_ENVIRONMENT_LIGHT_WGSL } else { "" });
    with_emission(&source, halo, OBJECT_EMISSION)
}

/// Checks that the code of a material shader compiles in the object module (without creating
/// a pipeline). The error is a readable message whose lines are those of `code`.
pub(crate) fn validate_material_shader(device: &wgpu::Device, code: &str, kind: ShaderKind) -> Result<(), String> {
    let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let source = object_source(Some(code), kind, RenderMode::Surface, false);
    let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("projekt.material_check"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    match pollster::block_on(guard.pop()) {
        None => Ok(()),
        Some(e) => Err(crate::fullscreen::clean_error(&e.to_string())),
    }
}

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

/// Pass reprojecting the six faces into the output (bindings 2 to 7, in the order of
/// [`CUBE_FACES`]). `u.p`: projection, fisheye angle in radians, output size; `u.q`: color of the
/// pixels without a direction.
const REPROJECT_WGSL: &str = r#"
@fragment
fn fs(i: VertexOutput) -> @location(0) vec4<f32> {
    let d = pixel_direction(i32(u.p.x), i.pos.xy, u.p.zw, u.p.y, 1.0);
    if d.w < 0.5 {
        return u.q;
    }
    let face = cube_face(d.xyz);
    let uv = face_uv(face, d.xyz);
    switch face {
        case 0: { return textureSampleLevel(face0, smp, uv, 0.0); }
        case 1: { return textureSampleLevel(face1, smp, uv, 0.0); }
        case 2: { return textureSampleLevel(face2, smp, uv, 0.0); }
        case 3: { return textureSampleLevel(face3, smp, uv, 0.0); }
        case 4: { return textureSampleLevel(face4, smp, uv, 0.0); }
        default: { return textureSampleLevel(face5, smp, uv, 0.0); }
    }
}
"#;

const FACE_NAMES: [&str; 6] = ["face0", "face1", "face2", "face3", "face4", "face5"];

fn reproject_source() -> String {
    format!("{}{PROJECTION_WGSL}{REPROJECT_WGSL}", header(&FACE_NAMES))
}

/// Side in pixels of the cube faces of an output of `w` x `h`: about the pixel density of the
/// output in the middle of a face.
fn face_size(projection: Projection, w: u32, h: u32, fisheye_angle: f32, max: u32) -> u32 {
    let (w, h) = (w as f32, h as f32);
    let size = match projection {
        // The cells of the cross are the faces themselves.
        Projection::CubemapCross => (w / 4.0).min(h / 3.0).round(),
        Projection::Equirectangular => (w / std::f32::consts::PI).max(2.0 * h / std::f32::consts::PI).ceil(),
        Projection::Fisheye => (2.0 * w.min(h) / fisheye_angle).ceil(),
        Projection::Perspective => w.max(h),
    };
    (size as u32).clamp(1, max)
}

/// The cameras of the six faces: at the position of `camera`, aligned with its view, in the
/// order of [`CUBE_FACES`].
fn face_cameras(camera: &Camera) -> [Camera; 6] {
    let forward = normalize(subtract(camera.target, camera.position));
    let right = normalize(cross_product(forward, camera.up));
    let up = cross_product(right, forward);
    let world = |v: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| v[0] * right[k] + v[1] * up[k] + v[2] * forward[k]) };
    CUBE_FACES.map(|[_, face_up, face_forward]| {
        let direction = world(face_forward);
        Camera {
            target: std::array::from_fn(|k| camera.position[k] + direction[k]),
            up: world(face_up),
            field_of_view: 90.0,
            aspect: 1.0,
            shift: [0.0; 2],
            ..*camera
        }
    })
}

/// What a set of targets is for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// The single perspective view, at the output size.
    View,
    /// One face of a panoramic render.
    Face,
    /// The output of a panoramic render: what the halo and the depth output need.
    Panorama,
}

/// Resources depending on the size, the format, the MSAA and the halo.
struct Targets {
    key: (u32, u32, TextureFormat, u32, bool),
    role: Role,
    /// Not for [`Role::Panorama`], which draws no geometry.
    depth: Option<DepthBuffer>,
    ms_color: Option<wgpu::TextureView>,
    ms_emission: Option<wgpu::TextureView>,
    /// Scene image (halo, or always for a face), emission (halo) and, for the halo outside the
    /// faces, two blur textures (half resolution).
    scene: Option<NodeTexture>,
    emission: Option<NodeTexture>,
    blur: Option<[NodeTexture; 2]>,
    /// Linear depth, published on the `depth` output (view and panorama).
    linear_depth: NodeTexture,
}

impl Targets {
    fn new(ctx: &Context<'_>, key: (u32, u32, TextureFormat, u32, bool), role: Role) -> Self {
        let (w, h, texture_format, samples, halo) = key;
        let (device, format) = (ctx.device, ctx.output_format());
        let geometry = role != Role::Panorama;
        let multi = geometry && samples > 1;
        let half = ((w / 2).max(1), (h / 2).max(1));
        let blur = halo && role != Role::Face;
        Self {
            key,
            role,
            depth: geometry.then(|| DepthBuffer::with_samples(device, w, h, samples)),
            ms_color: multi.then(|| texture_ms(device, w, h, format, samples)),
            ms_emission: (multi && halo).then(|| texture_ms(device, w, h, format, samples)),
            scene: (halo || role == Role::Face).then(|| ctx.create_texture(w, h, texture_format)),
            emission: halo.then(|| ctx.create_texture(w, h, texture_format)),
            blur: blur.then(|| [ctx.create_texture(half.0, half.1, texture_format), ctx.create_texture(half.0, half.1, texture_format)]),
            linear_depth: ctx.create_texture(w, h, TextureFormat::Rgba16Float),
        }
    }

    /// Keeps `slot` if it holds targets of this key and role, otherwise creates them.
    fn ensure<'a>(slot: &'a mut Option<Self>, ctx: &Context<'_>, key: (u32, u32, TextureFormat, u32, bool), role: Role) -> &'a Self {
        if slot.as_ref().is_some_and(|t| t.key != key || t.role != role) {
            *slot = None;
        }
        slot.get_or_insert_with(|| Self::new(ctx, key, role))
    }
}

/// Bytes of the targets of a key (`Targets::key`) of a single view: the depth buffer
/// (Depth32Float), the MSAA colors, and for the halo the scene, the emission and the two
/// half-size blur textures. The linear depth is a secondary output: the engine counts it.
#[cfg(test)]
fn targets_bytes(key: (u32, u32, TextureFormat, u32, bool)) -> u64 {
    role_bytes(key, Role::View)
}

/// [`targets_bytes`] for any role. The linear depth of a face is not an output: counted here.
fn role_bytes(key: (u32, u32, TextureFormat, u32, bool), role: Role) -> u64 {
    let (w, h, format, samples, halo) = key;
    let (half_w, half_h) = ((w / 2).max(1), (h / 2).max(1));
    let bpp = crate::bytes_per_pixel(format);
    let full = crate::texture_bytes(w, h, 1, bpp);
    let mut bytes = 0;
    if role != Role::Panorama {
        bytes += crate::texture_bytes(w, h, samples, 4);
        if samples > 1 {
            bytes += crate::texture_bytes(w, h, samples, bpp) * if halo { 2 } else { 1 };
        }
    }
    if halo {
        bytes += 2 * full;
        if role != Role::Face {
            bytes += 2 * crate::texture_bytes(half_w, half_h, 1, bpp);
        }
    }
    if role == Role::Face {
        let linear_depth = crate::bytes_per_pixel(TextureFormat::Rgba16Float);
        bytes += crate::texture_bytes(w, h, 1, linear_depth) + if halo { 0 } else { full };
    }
    bytes
}

/// Linear depth of the depth buffer, normalized between near (0) and far (1). `u.x`: near,
/// `u.y`: far, `u.z`: side of a cube face in pixels (the distance to the camera is then written),
/// 0 for the single perspective view. The buffer is read at sample 0 (MSAA included).
const DEPTH_WGSL: &str = r#"
struct U { p: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth_buffer: DEPTH_TYPE;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return vec4<f32>(xy, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let z = textureLoad(depth_buffer, vec2<i32>(p.xy), 0);
    let n = u.p.x;
    let f = u.p.y;
    var view_z = n * f / (f - z * (f - n));
    if u.p.z > 0.5 {
        view_z = view_z * length(vec3<f32>(p.xy / u.p.z * 2.0 - 1.0, 1.0));
    }
    let d = clamp((view_z - n) / (f - n), 0.0, 1.0);
    return vec4<f32>(d, d, d, 1.0);
}
"#;

/// Vertex order of a mesh whose vertices are not shared, for the wireframe (three vertices per
/// triangle) and the points (six per vertex).
/// Vertex order of the wireframe and points modes, holding at most `max_vertices`: past it,
/// every n-th triangle or point is kept so the buffer stays under the device limit.
fn unshared_order(mesh: &Mesh, mode: RenderMode, max_vertices: usize) -> impl Iterator<Item = usize> + '_ {
    let wire = mode == RenderMode::Wireframe;
    let per = if wire { 3 } else { 6 };
    let primitives = if wire { mesh.indices.len() / 3 } else { mesh.vertices.len() };
    let step = if wire { primitives.div_ceil((max_vertices / per).max(1)).max(1) } else { point_step(primitives, max_vertices) };
    let triangles = wire.then(|| {
        (0..primitives).step_by(step).flat_map(move |t| (0..3).map(move |k| mesh.indices[t * 3 + k] as usize))
    });
    let points = (!wire).then(|| (0..primitives).step_by(step).flat_map(|i| std::iter::repeat_n(i, 6)));
    triangles.into_iter().flatten().chain(points.into_iter().flatten())
}

/// Points mode: one point drawn every `step` vertices so that six vertices per point stay
/// within `max_vertices` (the shader recovers the mesh vertex as `(vertex / 6) * step`).
fn point_step(vertices: usize, max_vertices: usize) -> usize {
    vertices.div_ceil((max_vertices / 6).max(1)).max(1)
}

/// Vertices and colors of the wireframe and points modes, in [`unshared_order`].
fn unshared_streams(mesh: &Mesh, mode: RenderMode, max_vertices: usize) -> (Vec<Vertex>, Vec<[u16; 4]>) {
    if mode == RenderMode::Wireframe {
        let vertices = unshared_order(mesh, mode, max_vertices).map(|i| mesh.vertices[i]).collect();
        return (vertices, mesh.color_stream(unshared_order(mesh, mode, max_vertices)));
    }
    // Points: a plain loop, several times faster than the iterator chain on big clouds.
    let n = mesh.vertices.len();
    let step = point_step(n, max_vertices);
    let kept = n.div_ceil(step);
    let mut vertices = Vec::with_capacity(kept * 6);
    let mut colors = Vec::with_capacity(kept * 6);
    let source = mesh.vertex_colors();
    for i in (0..n).step_by(step) {
        let v = mesh.vertices[i];
        vertices.extend_from_slice(&[v; 6]);
        let c = source.map_or([u16::MAX; 4], |c| crate::geometry::color_to_unorm16(c[i]));
        colors.extend_from_slice(&[c; 6]);
    }
    (vertices, colors)
}

/// Largest vertex count of an unshared buffer (32 bytes per vertex) the device accepts.
fn unshared_budget(device: &wgpu::Device) -> usize {
    let limits = device.limits();
    let bytes = limits.max_buffer_size.min(u64::from(u32::MAX));
    (bytes / 32) as usize
}

#[derive(Default)]
pub(crate) struct Render3d {
    targets: Option<Targets>,
    /// Targets of the six faces of the panoramic projections (none in perspective).
    faces: [Option<Targets>; 6],
    /// The last scene had a material shader: it depends on time.
    has_shader: bool,
    info: Option<String>,
    warning: Option<String>,
    /// Vertex buffers of the wireframe and points modes, by mesh and mode, kept as long as
    /// the mesh is drawn.
    unshared: Vec<UnsharedMesh>,
    /// GPU caches and sort of the Gaussian splats.
    splats: crate::splat_render::SplatRenderer,
    /// Deformer stacks, one per draw of the frame (several draws share one submission, so
    /// they cannot share one buffer), rewritten only when the stack changes.
    deform_slots: Vec<DeformSlot>,
    /// Camera, lights and fog, shared by all the draws of a scene pass: one buffer per view (one,
    /// or the six faces).
    scene_uniforms: Vec<wgpu::Buffer>,
    /// Shadow maps of the lights that cast shadows.
    shadows: ShadowMaps,
    /// Image based lighting maps of the connected environment.
    environment: environment::EnvironmentLight,
    /// Sort buffers of the sorted particles.
    particle_sorts: particles::Sorts,
}

/// Shadow maps, kept between frames and drawn again only when what they show changes.
#[derive(Default)]
struct ShadowMaps {
    /// One depth map per light slot, recreated when its resolution changes.
    maps: [Option<DepthBuffer>; LIGHTS_MAX],
    /// 1 x 1 depth texture bound in place of the missing maps.
    empty: Option<DepthBuffer>,
    /// [`SHADOW_WGSL`] `Shadows` uniforms of the object pipelines.
    uniforms: Option<wgpu::Buffer>,
    uniform_bytes: Vec<u8>,
    /// Scene uniforms of the pass of each light (the light seen as a camera).
    pass_uniforms: Vec<wgpu::Buffer>,
    /// Bind groups and object uniforms of the shadow passes.
    slots: crate::pass_cache::SlotList,
    /// What the maps were drawn from (`None`: draw them again).
    drawn: Option<ShadowKey>,
    /// A caster changes without its key showing it (displacement texture): draw again every frame.
    volatile: bool,
    /// Bounding spheres of the casters of the last frame, by geometry.
    #[allow(clippy::type_complexity)]
    bounds: Vec<(Rc<Geometry>, Option<([f32; 3], f32)>)>,
    /// Number of maps drawn by the last frame (for the tests).
    passes_drawn: usize,
}

impl ShadowMaps {
    /// Bounding sphere of a caster, kept as long as the geometry is drawn (the bounds of a big
    /// mesh cost a pass over its vertices).
    fn sphere(&mut self, g: &Rc<Geometry>, m: &Material) -> Option<([f32; 3], f32)> {
        if let Some((_, sphere)) = self.bounds.iter().find(|(kept, _)| Rc::ptr_eq(kept, g)) {
            return *sphere;
        }
        let sphere = caster_sphere(g, m);
        self.bounds.push((g.clone(), sphere));
        sphere
    }

    /// Frees the maps (no light casts shadows any more).
    fn release(&mut self) {
        self.maps = Default::default();
        self.pass_uniforms.clear();
        self.drawn = None;
        self.bounds.clear();
        self.passes_drawn = 0;
    }

    /// Views of the four maps, the empty one in place of the missing ones.
    fn views(&mut self, device: &wgpu::Device) -> [wgpu::TextureView; LIGHTS_MAX] {
        let empty = self.empty.get_or_insert_with(|| DepthBuffer::new(device, 1, 1)).view.clone();
        std::array::from_fn(|k| self.maps[k].as_ref().map_or_else(|| empty.clone(), |m| m.view.clone()))
    }

    fn bytes(&self) -> u64 {
        self.maps.iter().flatten().map(|m| crate::texture_bytes(m.width, m.height, 1, 4)).sum()
    }

    /// Writes the `Shadows` uniforms (spot cones, matrices and settings of the maps) when they change.
    fn write_uniforms(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lights: &[Light]) {
        let mut u = vec![0.0f32; LIGHTS_MAX * 28];
        for (k, light) in lights.iter().enumerate().take(LIGHTS_MAX) {
            let o = &mut u[k * 28..(k + 1) * 28];
            if light.kind == LightKind::Spot {
                let d = normalize(light.direction);
                let outer = light.spot_angle.clamp(1.0, 89.0).to_radians().cos();
                let inner = (light.spot_angle * (1.0 - light.spot_blend.clamp(0.0, 1.0))).to_radians().cos();
                o[16..20].copy_from_slice(&[d[0], d[1], d[2], outer]);
                // smoothstep needs an edge before the other.
                o[20] = inner.max(outer + 1e-4);
            }
            if let (Some(map), Some((vp, texel))) = (&self.maps[k], self.projection(k)) {
                o[..16].copy_from_slice(bytemuck::cast_slice(&vp));
                o[21] = 1.0;
                o[22] = light.shadow.bias;
                o[23] = light.shadow.softness;
                o[24] = map.width as f32;
                o[25] = texel;
                o[26] = f32::from(light.kind == LightKind::Spot);
            }
        }
        let bytes: &[u8] = bytemuck::cast_slice(&u);
        let buffer = self.uniforms.get_or_insert_with(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.render3d.shadows"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        if self.uniform_bytes != bytes {
            queue.write_buffer(buffer, 0, bytes);
            self.uniform_bytes = bytes.to_vec();
        }
    }

    /// Matrix and texel size of the map of light slot `k`, as last drawn.
    fn projection(&self, k: usize) -> Option<(Mat4, f32)> {
        let key = self.drawn.as_ref()?;
        key.lights.iter().zip(&key.texels).find(|((slot, _, _), _)| *slot == k).map(|((_, vp, _), texel)| (*vp, *texel))
    }
}

impl Render3d {
    /// Draws the shadow map of every light that casts shadows, unless the lights and the casters
    /// are those the maps were drawn from.
    fn record_shadows(&mut self, ctx: &mut Context<'_>, lights: &[Light], draws: &[Draw3d], sampler: &wgpu::Sampler) {
        let device = ctx.device;
        let casters: Vec<&Draw3d> = draws.iter().filter(|d| d.shadow_pipeline.is_some()).collect();
        let spheres: Vec<([f32; 3], f32)> = casters.iter().filter_map(|d| d.sphere).collect();
        let mut key = ShadowKey { lights: Vec::new(), texels: Vec::new(), eyes: Vec::new(), casters: Vec::new() };
        for (k, light) in lights.iter().enumerate() {
            if !light.casts_shadows() {
                continue;
            }
            let Some((vp, texel, eye, near, far)) = shadow_projection(light, &spheres) else { continue };
            key.lights.push((k, vp, light.shadow.resolution));
            key.texels.push(texel);
            key.eyes.push((eye, near, far));
        }
        let mut always = false;
        for d in &casters {
            always |= d.displaced;
            key.casters.push(CasterKey {
                geometry: d.geometry.clone(),
                uniforms: d.uniforms,
                deformers: self.deform_slots[d.deform].packed.clone(),
                vertex_buffer: d.unshared.map(|i| self.unshared[i].buffer.clone()),
            });
        }
        // Maps of the lights that cast shadows, (re)created at their resolution; the others freed.
        let mut resized = false;
        for k in 0..LIGHTS_MAX {
            let size = key.lights.iter().find(|(slot, _, _)| *slot == k).map(|(_, _, size)| *size);
            match (size, &self.shadows.maps[k]) {
                (None, _) => self.shadows.maps[k] = None,
                (Some(size), Some(map)) if map.width == size => {}
                (Some(size), _) => {
                    self.shadows.maps[k] = Some(DepthBuffer::new(device, size, size));
                    resized = true;
                }
            }
        }
        if !always && !resized && !self.shadows.volatile && self.shadows.drawn.as_ref() == Some(&key) {
            self.shadows.passes_drawn = 0;
            return;
        }

        let shadows = &mut self.shadows;
        shadows.slots.restart();
        while shadows.pass_uniforms.len() < key.lights.len() {
            shadows.pass_uniforms.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.render3d.shadow_scene"),
                size: (SCENE_FLOATS * 4) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        for (i, ((k, vp, size), (eye, near, far))) in key.lights.iter().zip(&key.eyes).enumerate() {
            // The scene uniforms with the light as the camera: the object vertex shader runs as is
            // (the points keep their size in texels of the map).
            let mut u = [0.0f32; SCENE_FLOATS];
            u[..16].copy_from_slice(bytemuck::cast_slice(vp));
            u[16..19].copy_from_slice(eye);
            u[SCENE_FLOATS - 4..].copy_from_slice(&[*size as f32, *size as f32, *near, *far]);
            let scene = &shadows.pass_uniforms[i];
            ctx.queue.write_buffer(scene, 0, bytemuck::cast_slice(&u));
            let map = shadows.maps[*k].as_ref().expect("shadow map");
            let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("projekt.shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &map.view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for d in &casters {
                let pipeline = d.shadow_pipeline.as_ref().expect("caster");
                let mut bindings = d.bindings(scene, sampler, &self.deform_slots[d.deform].buffer);
                if let Some(swarm) = &d.swarm {
                    bindings.extend(swarm.bindings());
                }
                let binding = pipeline.bind(&mut shadows.slots, device, ctx.queue, &bindings);
                d.record(&mut pass, &binding, pipeline, device, &self.unshared);
            }
        }
        shadows.passes_drawn = key.lights.len();
        shadows.drawn = Some(key);
        shadows.volatile = always;
    }
}

/// What a set of shadow maps depends on.
struct ShadowKey {
    /// Per map: light slot, view-projection matrix and resolution.
    lights: Vec<(usize, Mat4, u32)>,
    /// Per map: world size of a texel (at distance 1 for a spot).
    texels: Vec<f32>,
    /// Per map: position of the eye, near and far planes.
    eyes: Vec<([f32; 3], f32, f32)>,
    casters: Vec<CasterKey>,
}

/// A caster as its shadow sees it. Its pipeline follows from its geometry (material and render
/// mode), its deformer slot is compared by content.
struct CasterKey {
    geometry: Rc<Geometry>,
    uniforms: [f32; OBJECT_UNIFORMS],
    deformers: Vec<u32>,
    vertex_buffer: Option<wgpu::Buffer>,
}

impl PartialEq for ShadowKey {
    fn eq(&self, other: &Self) -> bool {
        self.lights == other.lights
            && self.casters.len() == other.casters.len()
            && self.casters.iter().zip(&other.casters).all(|(a, b)| {
                Rc::ptr_eq(&a.geometry, &b.geometry)
                    && a.uniforms.map(f32::to_bits) == b.uniforms.map(f32::to_bits)
                    && a.deformers == b.deformers
                    && a.vertex_buffer == b.vertex_buffer
            })
    }
}

/// Floats of the scene uniforms (`Scene` of [`SCENE_WGSL`]).
const SCENE_FLOATS: usize = 76;

/// Floats of the object uniforms (`ObjectUniforms` of [`OBJECT_WGSL`], with the shadow field).
const OBJECT_UNIFORMS: usize = 44;

/// The view-projection of the shadow map of `light` and its texel size (world units; at
/// distance 1 for a spot), fitted to `casters` (bounding spheres). `None` without casters.
fn shadow_projection(light: &Light, casters: &[([f32; 3], f32)]) -> Option<(Mat4, f32, [f32; 3], f32, f32)> {
    if casters.is_empty() {
        return None;
    }
    let resolution = light.shadow.resolution.max(1) as f32;
    let d = normalize(light.direction);
    let up = if d[1].abs() > 0.99 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    match light.kind {
        LightKind::Spot => {
            let distances = casters.iter().map(|(c, r)| (length(subtract(*c, light.position)), *r));
            let far = distances.clone().map(|(d, r)| d + r).fold(0.0f32, f32::max).max(0.02);
            let near = distances.map(|(d, r)| d - r).fold(f32::MAX, f32::min).max(far * 1e-3).max(0.01);
            let far = far.max(near * 2.0);
            // A little wider than the cone: the PCF filter reads past its edge.
            let angle = (light.spot_angle + 2.0).min(89.5);
            let camera = Camera {
                position: light.position,
                target: [light.position[0] + d[0], light.position[1] + d[1], light.position[2] + d[2]],
                up,
                field_of_view: 2.0 * angle,
                aspect: 1.0,
                near,
                far,
                shift: [0.0; 2],
            };
            let texel = 2.0 * angle.to_radians().tan() / resolution;
            Some((camera.view_projection(), texel, light.position, near, far))
        }
        _ => {
            // One map fitted to the sphere around all the casters.
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for (c, r) in casters {
                for k in 0..3 {
                    lo[k] = lo[k].min(c[k] - r);
                    hi[k] = hi[k].max(c[k] + r);
                }
            }
            let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
            let radius = (length(subtract(hi, lo)) / 2.0).max(1e-3);
            let eye = [center[0] - d[0] * 2.0 * radius, center[1] - d[1] * 2.0 * radius, center[2] - d[2] * 2.0 * radius];
            let view = crate::render3d::look_at(eye, center, up);
            let (near, far) = (radius, 3.0 * radius);
            let projection = crate::render3d::orthographic(radius, radius, near, far);
            Some((crate::render3d::multiply(&projection, &view), 2.0 * radius / resolution, eye, near, far))
        }
    }
}

/// Bounding sphere of what `g` draws, grown for what moves its vertices on the GPU (deformers,
/// displacement texture), whose reach the CPU does not know.
fn caster_sphere(g: &Geometry, m: &Material) -> Option<([f32; 3], f32)> {
    let (center, radius) = g.bounding_sphere()?;
    let mut radius = radius + m.displacement.abs();
    if !g.deformers.is_empty() {
        radius = radius * 1.5 + 0.5;
    }
    Some((center, radius))
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// One object draw of the scene pass (and of the shadow passes if it casts shadows).
struct Draw3d {
    geometry: Rc<Geometry>,
    pipeline: Rc<Render3dPipeline>,
    uniforms: [f32; OBJECT_UNIFORMS],
    /// Color, emission, displacement, then `tex1` to `tex4` (bound at bindings 2 to 4 and 7 to 10).
    views: [wgpu::TextureView; 7],
    /// Index into `self.unshared` for the wireframe and points modes.
    unshared: Option<usize>,
    /// Index into `self.deform_slots`.
    deform: usize,
    /// Depth only pipeline of the shadow passes, if the object casts shadows and a light has a map.
    shadow_pipeline: Option<Rc<Render3dPipeline>>,
    /// Bounding sphere of what the object draws, for the fitting of the shadow maps.
    sphere: Option<([f32; 3], f32)>,
    /// Its content may change without anything else (a displacement texture, the particles):
    /// its shadow is drawn every frame.
    displaced: bool,
    /// The mesh is drawn once per particle; `geometry` is then the one of the particles.
    swarm: Option<particles::Swarm>,
}

impl Draw3d {
    /// The 11 bindings of the object pipelines, with `scene` as the scene uniforms.
    fn bindings<'a>(&'a self, scene: &'a wgpu::Buffer, sampler: &'a wgpu::Sampler, deformers: &'a wgpu::Buffer) -> Vec<Binding<'a>> {
        vec![
            Binding::UniformBuffer(scene),
            Binding::Uniform(bytemuck::cast_slice(&self.uniforms)),
            Binding::Texture(&self.views[0]),
            Binding::Texture(&self.views[1]),
            Binding::Texture(&self.views[2]),
            Binding::Sampler(sampler),
            Binding::Storage(deformers),
            Binding::Texture(&self.views[3]),
            Binding::Texture(&self.views[4]),
            Binding::Texture(&self.views[5]),
            Binding::Texture(&self.views[6]),
        ]
    }

    /// Records the draw into `pass` with `binding`.
    fn record(&self, pass: &mut wgpu::RenderPass<'_>, binding: &wgpu::BindGroup, pipeline: &Render3dPipeline, device: &wgpu::Device, unshared: &[UnsharedMesh]) {
        let inst = self.geometry.instance_buffer(device);
        let instance_count = self.geometry.instances.len() as u32;
        if let Some(swarm) = &self.swarm {
            // `geometry` is that of the particles: it places the whole swarm.
            let buffers = swarm.mesh.mesh.buffers(device);
            pipeline.draw_bound_per_element(
                pass,
                binding,
                &Draw {
                    vertices: &[&buffers.vertices, inst, &buffers.colors],
                    indices: Some((&buffers.indices, buffers.index_count)),
                    vertex_count: 0,
                    instance_count: swarm.instance_count,
                },
                (1, size_of::<Instance>() as u64, instance_count),
            );
            return;
        }
        if let Some(index) = self.unshared {
            let shared = &unshared[index];
            pipeline.draw_bound(
                pass,
                binding,
                &Draw { vertices: &[&shared.buffer, inst, &shared.colors], indices: None, vertex_count: shared.count, instance_count },
            );
            return;
        }
        let buffers = self.geometry.mesh.buffers(device);
        pipeline.draw_bound(
            pass,
            binding,
            &Draw {
                vertices: &[&buffers.vertices, inst, &buffers.colors],
                indices: Some((&buffers.indices, buffers.index_count)),
                vertex_count: 0,
                instance_count,
            },
        );
    }
}

struct DeformSlot {
    /// [`MAX_PACKED_WORDS`] words, storage.
    buffer: wgpu::Buffer,
    /// The stack last written into `buffer`.
    packed: Vec<u32>,
}

/// Empty stack: the header alone.
const NO_DEFORMERS: [u32; 1] = [0];

/// Render mode of `g`: a point cloud (vertices without triangles) is always drawn as points.
fn draw_mode(g: &Geometry, m: &Material) -> RenderMode {
    if g.mesh.is_point_cloud() { RenderMode::Points } else { m.mode }
}

/// The geometry to draw and its packed stack for the vertex shader: `g` itself with its
/// deformers, or its CPU bake with an empty stack for the wireframe (its vertices are not the
/// mesh vertices) and for stacks too deep for the GPU.
fn deform_plan(g: &Rc<Geometry>, default_material: &Material) -> (Rc<Geometry>, Vec<u32>) {
    if g.deformers.is_empty() {
        return (g.clone(), NO_DEFORMERS.to_vec());
    }
    let m = g.material.as_deref().unwrap_or(default_material);
    match crate::deform_gpu::pack(&g.deformers) {
        Ok(packed) if draw_mode(g, m) != RenderMode::Wireframe => (g.clone(), packed),
        _ => (g.baked(), NO_DEFORMERS.to_vec()),
    }
}

struct UnsharedMesh {
    /// Keeps the mesh alive: its address identifies the entry.
    mesh: Rc<Mesh>,
    mode: RenderMode,
    buffer: wgpu::Buffer,
    /// Colors in the same order (see [`crate::geometry::MeshBuffers::colors`]).
    colors: wgpu::Buffer,
    count: u32,
    /// Points mode: one point drawn every `step` mesh vertices (see [`point_step`]).
    step: u32,
    used: bool,
}

/// Settings of a render, read from the parameters.
pub(crate) struct Settings {
    depth: bool,
    background: [f32; 4],
    environment: f32,
    /// Rotation of the environment around +Y, in radians.
    environment_rotation: f32,
    /// The environment is drawn behind the objects (otherwise the background color is).
    environment_background: bool,
    fog: [f32; 4],
    halo: f32,
    halo_radius: f32,
    samples: u32,
    default_lighting: bool,
    projection: Projection,
    /// Angle of the fisheye projection, in radians.
    fisheye_angle: f32,
}

impl Settings {
    fn from_params(p: &Params<'_>) -> Self {
        let b = p.color("fog_color");
        Self {
            depth: p.bool("depth"),
            background: p.color("background"),
            environment: p.float("environment_intensity").max(0.0),
            environment_rotation: p.float("environment_rotation").to_radians(),
            environment_background: p.bool("environment_background"),
            fog: [b[0], b[1], b[2], p.float("fog").max(0.0)],
            halo: p.float("halo").max(0.0),
            halo_radius: p.float("halo_radius").max(1.0),
            samples: if p.int("msaa") == 1 { 4 } else { 1 },
            default_lighting: p.bool("default_lighting"),
            projection: Projection::from_int(p.int("projection")),
            fisheye_angle: p.float("fisheye_angle").clamp(180.0, 360.0).to_radians(),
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
    /// Writes `packed` into the deformer slot `index` (created if needed, rewritten only when
    /// the stack changed) and returns `index`.
    fn deform_slot(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, index: usize, packed: &[u32]) -> usize {
        while self.deform_slots.len() <= index {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.render3d.deformers"),
                size: (MAX_PACKED_WORDS * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // A fresh buffer is zeroed: an empty stack.
            self.deform_slots.push(DeformSlot { buffer, packed: NO_DEFORMERS.to_vec() });
        }
        let slot = &mut self.deform_slots[index];
        if slot.packed != packed {
            queue.write_buffer(&slot.buffer, 0, bytemuck::cast_slice(packed));
            slot.packed.clear();
            slot.packed.extend_from_slice(packed);
        }
        index
    }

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
        // Without a material, the mesh emission (glTF) applies.
        let emissive = objects.iter().any(|g| {
            let g = particles::mesh_of(g).filter(|_| g.material.is_none()).unwrap_or(g);
            g.material.as_ref().map_or_else(|| g.mesh.emission.is_some(), |m| m.emits())
        });
        let halo = r.halo > 0.0 && emissive;
        let environment = ctx.input("environment").and_then(|i| Some((i.texture.clone()?, i.version)));
        let lights = &lights[..lights.len().min(LIGHTS_MAX)];
        // The object module grows the spot lights and the shadow maps only when a light needs
        // them, and the image based lighting only with an environment: the scenes without stay
        // on the module (and the pixels) of before them. The environment bindings come after
        // those of the shadows.
        let shadowed = lights.iter().any(Light::casts_shadows);
        let with_environment = environment.is_some();
        let extended = shadowed || lights.iter().any(|l| l.kind == LightKind::Spot) || with_environment;
        // Lighting maps of the environment: computed again only when its texture changes.
        match &environment {
            Some((texture, version)) => self.environment.update(ctx, texture, *version)?,
            None => self.environment.release(),
        }

        // Targets: (re)created when the size, the format, the MSAA or the halo change.
        let panoramic = r.projection != Projection::Perspective;
        let cameras: Vec<Camera> = if panoramic { face_cameras(camera).to_vec() } else { vec![*camera] };
        // Size of a view: the output, or a face.
        let (vw, vh) = if panoramic {
            let side = face_size(r.projection, w, h, r.fisheye_angle, device.limits().max_texture_dimension_2d);
            (side, side)
        } else {
            (w, h)
        };
        if panoramic {
            Targets::ensure(&mut self.targets, ctx, (w, h, output.format, 1, halo), Role::Panorama);
            for face in &mut self.faces {
                Targets::ensure(face, ctx, (vw, vh, output.format, r.samples, halo), Role::Face);
            }
        } else {
            self.faces = Default::default();
            Targets::ensure(&mut self.targets, ctx, (w, h, output.format, r.samples, halo), Role::View);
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
                stride: size_of::<Instance>() as u64,
                // Matrix columns and color, then time offset and value.
                attributes: (0..5)
                    .map(|k| (wgpu::VertexFormat::Float32x4, k * 16))
                    .chain([(wgpu::VertexFormat::Float32x2, std::mem::offset_of!(Instance, time) as u64)])
                    .collect(),
            },
            VertexLayout { step: wgpu::VertexStepMode::Vertex, stride: 8, attributes: vec![(wgpu::VertexFormat::Unorm16x4, 0)] },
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
            BindingKind::Storage { read_only: true },
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
            BindingKind::FilterableTexture,
        ];
        let mut shadow_config = config.clone();
        shadow_config.samples = 1;
        shadow_config.second_target = false;
        shadow_config.comparison = wgpu::CompareFunction::Less;
        shadow_config.color = false;
        if extended {
            config.bindings.push(BindingKind::Uniform);
            config.bindings.extend([BindingKind::Depth; LIGHTS_MAX]);
        }
        if with_environment {
            config.bindings.extend(environment::OBJECT_BINDINGS);
        }

        for u in &mut self.unshared {
            u.used = false;
        }
        let mut draws: Vec<Draw3d> = Vec::new();
        let mut instances = 0usize;
        self.has_shader = false;
        // Every `n`th particle of a mesh is drawn when there are too many triangles.
        let mut thinned = 1u32;
        for (index, object) in objects.iter().enumerate() {
            // Particles with a mesh: what is shaded is that mesh, with the material of the
            // particles if they have one.
            let swarm_mesh = particles::mesh_of(object);
            let (g, packed) = deform_plan(swarm_mesh.unwrap_or(object), &default_material);
            let g = &g;
            // Splats alone (empty mesh) are not drawn here.
            if g.instances.is_empty() || g.mesh.vertices.is_empty() || object.instances.is_empty() {
                continue;
            }
            let swarm = match swarm_mesh {
                Some(_) => {
                    let Some(swarm) = particles::swarm(ctx, object, g) else { continue };
                    thinned = thinned.max(swarm.step);
                    Some(swarm)
                }
                None => None,
            };
            instances += if swarm.is_some() { object.instances.len() } else { g.instances.len() };
            let material = object.material.as_ref().or(g.material.as_ref());
            let m = material.map_or(&default_material, |m| &**m);
            // A point cloud has no triangle: always points.
            let cloud = g.mesh.is_point_cloud();
            let mode = if swarm.is_some() { RenderMode::Surface } else { draw_mode(g, m) };
            let (point_size, point_round, point_attenuation) = if cloud && m.mode != RenderMode::Points {
                (CLOUD_POINT_SIZE, true, 0.0)
            } else {
                (m.point_size, m.point_round, m.point_attenuation)
            };
            let code = m.shader.as_deref().filter(|s| !s.trim().is_empty());
            self.has_shader |= code.is_some();
            // User code comes first in the module: its loops are bounded (the key holds its
            // fingerprint).
            config.user_code = code.map(str::len);
            shadow_config.user_code = config.user_code;
            // The render modes are variants of the module; the default one keeps its old key.
            let variant = match (mode, m.shader_kind) {
                (RenderMode::Surface, ShaderKind::Surface) => String::new(),
                (mode, kind) => format!(".{mode:?}.{kind:?}"),
            };
            let mut pipeline_key = format!(
                "render3d.object.{}.{}.{}.{:x}{variant}{}",
                r.samples,
                halo,
                r.depth,
                code.map_or(0, fingerprint),
                if extended { ".lights" } else { "" }
            ) + if with_environment { ".environment" } else { "" };
            let (mut own, mut own_shadow) = (None, None);
            let first = swarm.as_ref().map(|_| config.bindings.len());
            let first_shadow = swarm.as_ref().map(|_| shadow_config.bindings.len());
            if swarm.is_some() {
                pipeline_key.push_str(".particles");
                own = Some(particles::mesh_config(&config));
                own_shadow = Some(particles::mesh_config(&shadow_config));
            }
            let material_error =
                |e: String| if code.is_some() { projekt_i18n::t!("engine.render3d.material_error", index = index + 1, e = e) } else { e };
            let pipeline = ctx
                .pipeline_3d(&pipeline_key, own.as_ref().unwrap_or(&config), || {
                    object_source_with(code, m.shader_kind, mode, halo, extended, with_environment, first)
                })
                .map_err(material_error)?;
            // An edges only wireframe is see-through: no shadow.
            let casts = m.cast_shadows && !(mode == RenderMode::Wireframe && m.wire_edges_only);
            let shadow_pipeline = if shadowed && casts {
                let particles = if swarm.is_some() { ".particles" } else { "" };
                let key = format!("render3d.shadow.{:x}{variant}{particles}", code.map_or(0, fingerprint));
                Some(
                    ctx.pipeline_3d(&key, own_shadow.as_ref().unwrap_or(&shadow_config), || {
                        object_source_with(code, m.shader_kind, mode, false, false, false, first_shadow)
                    })
                    .map_err(material_error)?,
                )
            } else {
                None
            };
            let (color_tex, emission_tex, displacement_tex) = (
                m.color_texture.clone().or_else(|| g.mesh.texture_view(device, ctx.queue).cloned()),
                m.emission_texture.clone().or_else(|| g.mesh.emission_view(device, ctx.queue).cloned()),
                m.displacement_texture.clone(),
            );
            let emission = match (material, &g.mesh.emission) {
                (None, Some(own)) => own.color,
                _ => m.emission,
            };
            let empty = || ctx.view_or_empty("");
            let unshared = (mode != RenderMode::Surface).then(|| {
                let found = self.unshared.iter().position(|u| u.mode == mode && Rc::ptr_eq(&u.mesh, &g.mesh));
                let index = found.unwrap_or_else(|| {
                    let budget = unshared_budget(device);
                    let (vertices, colors) = unshared_streams(&g.mesh, mode, budget);
                    let step = point_step(g.mesh.vertices.len(), budget) as u32;
                    let (vertex_bytes, color_bytes): (&[u8], &[u8]) = (bytemuck::cast_slice(&vertices), bytemuck::cast_slice(&colors));
                    // Another mesh in place of one drawn last frame: its buffers are rewritten
                    // in place instead of allocating new ones. (An animated cloud keeps its
                    // mesh, its deformers move it in the shader.)
                    let stale = self.unshared.iter().position(|u| {
                        !u.used
                            && u.mode == mode
                            && u.buffer.size() >= vertex_bytes.len() as u64
                            && u.colors.size() >= color_bytes.len() as u64
                    });
                    if let Some(i) = stale {
                        let u = &mut self.unshared[i];
                        ctx.queue.write_buffer(&u.buffer, 0, vertex_bytes);
                        ctx.queue.write_buffer(&u.colors, 0, color_bytes);
                        u.mesh = g.mesh.clone();
                        u.count = vertices.len() as u32;
                        u.step = step;
                        return i;
                    }
                    let create = |label: &str, bytes: &[u8]| {
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some(label),
                            contents: bytes,
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        })
                    };
                    self.unshared.push(UnsharedMesh {
                        mesh: g.mesh.clone(),
                        mode,
                        buffer: create("projekt.unshared_vertices", vertex_bytes),
                        colors: create("projekt.unshared_colors", color_bytes),
                        count: vertices.len() as u32,
                        step,
                        used: false,
                    });
                    self.unshared.len() - 1
                });
                self.unshared[index].used = true;
                index
            });
            let round_or_edges = match mode {
                RenderMode::Wireframe => m.wire_edges_only,
                _ => point_round,
            };
            let (mode_id, mode_size, mode_attenuation) = match mode {
                RenderMode::Surface => (0.0, 0.0, 0.0),
                RenderMode::Wireframe => (1.0, m.wire_width.max(0.1), 0.0),
                RenderMode::Points => (2.0, point_size.max(1.0), point_attenuation.max(0.0)),
            };
            let options = [
                f32::from(color_tex.is_some()),
                f32::from(emission_tex.is_some()),
                m.displacement,
                f32::from(displacement_tex.is_some() && m.displacement != 0.0),
            ];
            // The shadow maps are fitted to the estimated box of the particles.
            let sphere = match &swarm {
                _ if shadow_pipeline.is_none() => None,
                Some(swarm) => self.shadows.sphere(object, m).map(|(c, radius)| (c, radius + swarm.reach)),
                None => self.shadows.sphere(g, m),
            };
            draws.push(Draw3d {
                geometry: if swarm.is_some() { object.clone() } else { g.clone() },
                pipeline,
                uniforms: [
                    m.color[0],
                    m.color[1],
                    m.color[2],
                    m.color[3],
                    emission[0],
                    emission[1],
                    emission[2],
                    m.roughness,
                    options[0],
                    options[1],
                    options[2],
                    options[3],
                    mode_id,
                    mode_size,
                    f32::from(round_or_edges),
                    mode_attenuation,
                    m.wire_color[0],
                    m.wire_color[1],
                    m.wire_color[2],
                    unshared.map_or(1.0, |i| self.unshared[i].step as f32),
                    m.shader_params[0],
                    m.shader_params[1],
                    m.shader_params[2],
                    m.shader_params[3],
                    m.shader_params[4],
                    m.shader_params[5],
                    m.shader_params[6],
                    m.shader_params[7],
                    m.shader_colors[0][0],
                    m.shader_colors[0][1],
                    m.shader_colors[0][2],
                    m.shader_colors[0][3],
                    m.shader_colors[1][0],
                    m.shader_colors[1][1],
                    m.shader_colors[1][2],
                    m.shader_colors[1][3],
                    m.metallic,
                    0.0,
                    0.0,
                    0.0,
                    f32::from(m.receive_shadows),
                    0.0,
                    0.0,
                    0.0,
                ],
                sphere,
                shadow_pipeline,
                displaced: options[3] > 0.5 || swarm.is_some(),
                swarm,
                unshared,
                deform: self.deform_slot(device, ctx.queue, draws.len(), &packed),
                views: [
                    color_tex.unwrap_or_else(empty),
                    emission_tex.unwrap_or_else(empty),
                    displacement_tex.unwrap_or_else(empty),
                    m.shader_textures[0].clone().unwrap_or_else(empty),
                    m.shader_textures[1].clone().unwrap_or_else(empty),
                    m.shader_textures[2].clone().unwrap_or_else(empty),
                    m.shader_textures[3].clone().unwrap_or_else(empty),
                ],
            });
        }

        let (particle_draws, unsorted) = particles::prepare(ctx, &mut self.particle_sorts, objects, &config, camera)?;
        if thinned > 1 {
            self.warning.get_or_insert_with(|| projekt_i18n::t!("engine.particles3d.meshes_thinned", step = thinned));
        }
        if unsorted {
            self.warning.get_or_insert_with(|| projekt_i18n::t!("engine.particles3d.sort_too_many", max = particles::MAX_SORTED));
        }

        self.splats.begin_frame();
        let has_splats = objects.iter().any(|g| g.splats.is_some());
        let splat_pipeline = if !has_splats {
            None
        } else {
            let mut c = Render3dConfig::new(format);
            c.samples = r.samples;
            c.second_target = halo;
            c.depth_write = false;
            c.comparison = comparison;
            c.premultiplied = true;
            c.bindings = crate::splat_render::DRAW_BINDINGS.to_vec();
            let key = format!("render3d.splats.{}.{}.{}", r.samples, halo, r.depth);
            Some(ctx.pipeline_3d(&key, &c, || crate::splat_render::draw_source(halo))?)
        };

        // Background: environment pipeline if a texture is connected and shown.
        let background_pipeline = match &environment {
            Some(_) if r.environment_background => {
                let mut c = Render3dConfig::new(format);
                c.samples = r.samples;
                c.second_target = halo;
                c.depth_write = false;
                c.comparison = wgpu::CompareFunction::LessEqual;
                c.bindings = vec![BindingKind::Uniform, BindingKind::FilterableTexture, BindingKind::Sampler];
                let key = format!("render3d.background.{}.{}", r.samples, halo);
                Some(ctx.pipeline_3d(&key, &c, || {
                    let source = format!("{SCENE_WGSL}{BACKGROUND_WGSL}").replace("/*ENVIRONMENT_UV*/", environment::ENVIRONMENT_UV_WGSL);
                    with_emission(&source, halo, "o.emission = vec4<f32>(0.0);")
                })?)
            }
            _ => None,
        };

        // Shadow maps, drawn before the scene pass that reads them.
        let sampler = ctx.sampler().clone();
        self.shadows.bounds.retain(|(g, _)| draws.iter().any(|d| d.sphere.is_some() && Rc::ptr_eq(&d.geometry, g)));
        if shadowed {
            self.record_shadows(ctx, lights, &draws, &sampler);
        } else {
            self.shadows.release();
        }
        if extended {
            self.shadows.write_uniforms(device, ctx.queue, lights);
        }

        // One scene pass per view: the camera, or the six faces of the cube around it.
        let depth_pipeline = {
            let multisampled = r.samples > 1;
            let mut c = Render3dConfig::new(wgpu::TextureFormat::Rgba16Float);
            c.depth = false;
            c.bindings = vec![
                BindingKind::Uniform,
                if multisampled { BindingKind::DepthMultisampled } else { BindingKind::Depth },
            ];
            let key = format!("render3d.linear_depth.{multisampled}");
            ctx.pipeline_3d(&key, &c, || {
                let kind = if multisampled { "texture_depth_multisampled_2d" } else { "texture_depth_2d" };
                DEPTH_WGSL.replace("DEPTH_TYPE", kind)
            })?
        };
        let mut splat_count = 0usize;
        for (view, camera) in cameras.iter().enumerate() {
            // Gaussian splats: preprocessing and sort (compute) before the pass, drawn after the
            // meshes. Each view has its own sorted order (the cloud is uploaded once).
            let mut splat_draws: Vec<usize> = Vec::new();
            if has_splats {
                let splat_view = crate::splat_render::SplatView { camera, viewport: [vw, vh], fog: r.fog };
                let mut seen: Vec<*const crate::splats::SplatCloud> = Vec::new();
                for g in objects {
                    if g.splats.is_none() {
                        continue;
                    }
                    // The splat renderer applies the deformers in its preprocessing pass; a stack
                    // too deep for the GPU is baked.
                    let g = if crate::deform_gpu::pack(&g.deformers).is_ok() { g } else { g.baked_ref() };
                    let Some(cloud) = g.splats.as_ref() else { continue };
                    let occurrence = seen.iter().filter(|&&p| std::ptr::eq(p, Rc::as_ptr(cloud))).count();
                    seen.push(Rc::as_ptr(cloud));
                    let slot = occurrence + (view << 16);
                    if let Some(index) = self.splats.prepare(device, ctx.queue, ctx.encoder, g, slot, &splat_view)? {
                        splat_draws.push(index);
                        if view == 0 {
                            splat_count += cloud.len() * g.instances.len();
                        }
                    }
                }
            }

            // Scene uniforms.
            let mut u: Vec<f32> = camera.view_projection().iter().flatten().copied().collect();
            u.extend([camera.position[0], camera.position[1], camera.position[2], ctx.time]);
            u.extend(r.fog);
            let rotation = if with_environment { r.environment_rotation } else { 0.0 };
            u.extend([lights.len() as f32, f32::from(with_environment), r.environment, rotation]);
            let forward = normalize(subtract(camera.target, camera.position));
            let right = normalize(cross_product(forward, camera.up));
            let up = cross_product(right, forward);
            let t = (camera.field_of_view.to_radians() / 2.0).tan();
            // With a lens shift, the middle of the image is not in front of the lens.
            let across = [2.0 * camera.shift[0] * t * camera.aspect, 2.0 * camera.shift[1] * t];
            let forward: [f32; 3] = std::array::from_fn(|k| forward[k] + across[0] * right[k] + across[1] * up[k]);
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
                    LightKind::Spot => [light.position[0], light.position[1], light.position[2], 4.0],
                };
                light_b[k] = [light.color[0], light.color[1], light.color[2], light.range];
            }
            u.extend(light_a.iter().flatten());
            u.extend(light_b.iter().flatten());
            u.extend([vw as f32, vh as f32, camera.near, camera.far]);
            debug_assert_eq!(u.len(), SCENE_FLOATS);
            // One buffer for the whole view, written once: every draw binds it.
            let bytes: &[u8] = bytemuck::cast_slice(&u);
            while self.scene_uniforms.len() <= view {
                self.scene_uniforms.push(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("projekt.render3d.scene"),
                    size: bytes.len() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            let scene_uniforms = &self.scene_uniforms[view];
            ctx.queue.write_buffer(scene_uniforms, 0, bytes);

            // The pass: background, then one call per object.
            let targets = if panoramic { &self.faces[view] } else { &self.targets }.as_ref().expect("targets created");
            let depth_view = &targets.depth.as_ref().expect("depth buffer").view;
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
                depth: depth_view,
                keep_depth: true,
                background: if background_pipeline.is_some() { [0.0, 0.0, 0.0, 1.0] } else { r.background },
            };
            {
                let slots = ctx.resources.passes.node(ctx.node);
                let mut pass = scene_pass.open(ctx.encoder);
                if let (Some(p), Some((env, _))) = (&background_pipeline, &environment) {
                    // Repeated along u: no seam where the azimuth wraps around.
                    let env_sampler = self.environment.sampler().unwrap_or(&sampler);
                    let binding = p.bind(
                        slots,
                        device,
                        ctx.queue,
                        &[Binding::UniformBuffer(scene_uniforms), Binding::Texture(&env.view), Binding::Sampler(env_sampler)],
                    );
                    p.draw_bound(&mut pass, &binding, &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 });
                }
                let shadow_views = extended.then(|| self.shadows.views(device));
                for d in &draws {
                    let mut bindings = d.bindings(scene_uniforms, &sampler, &self.deform_slots[d.deform].buffer);
                    if let Some(views) = &shadow_views {
                        bindings.push(Binding::UniformBuffer(self.shadows.uniforms.as_ref().expect("shadow uniforms")));
                        bindings.extend(views.iter().map(Binding::Texture));
                    }
                    if with_environment {
                        bindings.extend(self.environment.bindings());
                    }
                    if let Some(swarm) = &d.swarm {
                        bindings.extend(swarm.bindings());
                    }
                    let binding = d.pipeline.bind(slots, device, ctx.queue, &bindings);
                    d.record(&mut pass, &binding, &d.pipeline, device, &self.unshared);
                }
                for d in particle_draws.iter().filter(|d| d.opaque) {
                    d.record(&mut pass, slots, device, ctx.queue, scene_uniforms, &sampler);
                }
                if let Some(p) = &splat_pipeline {
                    for &index in &splat_draws {
                        self.splats.draw(index, device, ctx.queue, &mut pass, p, [vw, vh]);
                    }
                }
                for d in particle_draws.iter().filter(|d| !d.opaque) {
                    d.record(&mut pass, slots, device, ctx.queue, scene_uniforms, &sampler);
                }
            }

            // Linear depth for the `depth` output (and the SSAO node).
            let uniforms = [camera.near, camera.far, if panoramic { vw as f32 } else { 0.0 }, 0.0];
            ctx.draw_3d(
                &depth_pipeline,
                &Target3d { color: &targets.linear_depth.view, depth: None, background: [1.0; 4] },
                &[Binding::Uniform(bytemuck::cast_slice(&uniforms)), Binding::Texture(depth_view)],
                &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 },
            );
        }

        self.unshared.retain(|u| u.used);
        // After the draws: freeing shifts the indices of the entries.
        self.splats.end_frame();

        if panoramic {
            self.reproject(ctx, output, r, halo)?;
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
        let maps = self.shadows.maps.iter().flatten().count();
        if maps > 0
            && let Some(info) = &mut self.info
        {
            info.push_str(&projekt_i18n::t!("engine.render3d.info_shadows", maps = maps));
        }
        if with_environment
            && let Some(info) = &mut self.info
        {
            info.push_str(&projekt_i18n::t!("engine.render3d.info_environment"));
        }
        if splat_count > 0
            && let Some(info) = &mut self.info
        {
            info.push_str(&projekt_i18n::t!("engine.render3d.info_splats", count = splat_count));
        }
        let count: usize = particle_draws.iter().map(|d| d.capacity()).sum::<usize>()
            + draws.iter().filter_map(|d| d.swarm.as_ref()).map(|s| s.capacity).sum::<usize>();
        if count > 0
            && let Some(info) = &mut self.info
        {
            info.push_str(&projekt_i18n::t!("engine.render3d.info_particles", count = count));
        }
        if panoramic
            && let Some(info) = &mut self.info
        {
            info.push_str(&projekt_i18n::t!("engine.render3d.info_faces", size = vw));
        }
        Ok(())
    }

    /// Reprojects the six faces into the output (into the scene and emission textures of the
    /// halo if there is one) and their distances into the linear depth.
    fn reproject(&mut self, ctx: &mut Context<'_>, output: &NodeTexture, r: &Settings, halo: bool) -> Result<(), String> {
        let uniforms = Uniforms {
            p: [r.projection as i32 as f32, r.fisheye_angle, output.width as f32, output.height as f32],
            ..Default::default()
        };
        let targets = self.targets.as_ref().expect("targets created");
        let faces: [&Targets; 6] = std::array::from_fn(|k| self.faces[k].as_ref().expect("face targets"));
        let pipeline = ctx.pipeline("render3d.reproject", &FACE_NAMES, reproject_source)?;
        let color = faces.map(|f| &f.scene.as_ref().expect("face image").view);
        let destination = targets.scene.as_ref().map_or(&output.view, |s| &s.view);
        ctx.draw(&pipeline, destination, &uniforms, &color);
        if halo {
            let emission = faces.map(|f| &f.emission.as_ref().expect("face emission").view);
            ctx.draw(&pipeline, &targets.emission.as_ref().expect("emission").view, &uniforms, &emission);
        }
        // The distances have their own format; without a direction, as far as the background.
        let mut config = Render3dConfig::new(wgpu::TextureFormat::Rgba16Float);
        config.depth = false;
        config.bindings = vec![BindingKind::Uniform, BindingKind::Sampler];
        config.bindings.extend([BindingKind::FilterableTexture; 6]);
        let pipeline = ctx.pipeline_3d("render3d.reproject_depth", &config, reproject_source)?;
        let uniforms = Uniforms { q: [1.0; 4], ..uniforms };
        let sampler = ctx.sampler().clone();
        let mut bindings = vec![Binding::Uniform(bytemuck::bytes_of(&uniforms)), Binding::Sampler(&sampler)];
        bindings.extend(faces.map(|f| Binding::Texture(&f.linear_depth.view)));
        ctx.draw_3d(
            &pipeline,
            &Target3d { color: &targets.linear_depth.view, depth: None, background: [1.0; 4] },
            &bindings,
            &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 },
        );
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
        // Every linked `objectN` input, in the order of the numbers (it matters without depth
        // test). Not baked: the deformers run in the vertex shader (see `deform_plan`).
        let mut numbered: Vec<(u32, Rc<Geometry>)> = ctx
            .inputs
            .iter()
            .filter_map(|(port, input)| Some((port.strip_prefix("object")?.parse().ok()?, input.geometry.clone()?)))
            .collect();
        numbered.sort_by_key(|(i, _)| *i);
        let objects: Vec<Rc<Geometry>> = numbered.into_iter().map(|(_, g)| g).filter(|g| g.light.is_none()).collect();
        // Particles without a mesh have no surface to shade: what the render ignores is said
        // on the node.
        let shader = |g: &Rc<Geometry>| {
            g.particles.as_ref().is_some_and(|p| p.maps.mesh.is_none())
                && g.material.as_ref().is_some_and(|m| m.shader.as_deref().is_some_and(|s| !s.trim().is_empty()))
        };
        let misplaced = (1..=LIGHTS_MAX)
            .map(|i| format!("light{i}"))
            .find(|port| ctx.geometry_deferred(port).is_some_and(|g| g.light.is_none() && g.particles.is_some()));
        self.warning = match misplaced {
            Some(port) => Some(projekt_i18n::t!("engine.particles3d.on_light_input", port = port)),
            None => objects.iter().any(shader).then(|| projekt_i18n::t!("engine.particles3d.shader_ignored")),
        };
        let mut lights: Vec<Light> = (1..=LIGHTS_MAX)
            .filter_map(|i| ctx.geometry_deferred(&format!("light{i}")).and_then(|g| g.light))
            .collect();
        // An environment lights the scene by itself: no default lights then.
        if lights.is_empty() && r.default_lighting && ctx.texture("environment").is_none() {
            lights = vec![
                Light {
                    kind: LightKind::Ambient,
                    color: [0.25, 0.25, 0.28],
                    direction: [0.0, -1.0, 0.0],
                    position: [0.0; 3],
                    range: 1.0,
                    ..Default::default()
                },
                Light {
                    kind: LightKind::Directional,
                    color: [0.9, 0.9, 0.85],
                    direction: [-0.4, -0.7, -0.6],
                    position: [0.0; 3],
                    range: 1.0,
                    ..Default::default()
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

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.targets.iter().map(|t| ("depth".to_string(), t.linear_depth.clone())).collect()
    }

    fn gpu_bytes(&self) -> u64 {
        let targets = self.targets.iter().chain(self.faces.iter().flatten()).map(|t| role_bytes(t.key, t.role)).sum::<u64>();
        targets + self.shadows.bytes() + self.environment.bytes() + self.particle_sorts.bytes()
    }
}

operator!("texture.render3d", Render3d);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::deform::{BlendMode, ColorBlend, ColorDeform, ColorSource, Deformer, Measure, PointsNoise};
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    #[test]
    fn targets_bytes_count_depth_msaa_and_halo_buffers() {
        // Depth only, 1 sample: 64x36 Depth32Float.
        assert_eq!(targets_bytes((64, 36, TextureFormat::Rgba16Float, 1, false)), 64 * 36 * 4);
        // MSAA x4 without halo: depth and one multisampled color, 8 bytes per pixel.
        assert_eq!(targets_bytes((64, 36, TextureFormat::Rgba16Float, 4, false)), 64 * 36 * 4 * 4 + 64 * 36 * 4 * 8);
        // Halo, 1 sample, Rgba8: depth, scene and emission at full size (4 bytes), blur at half size.
        let full = 64 * 36 * 4;
        let half = 32 * 18 * 4;
        assert_eq!(targets_bytes((64, 36, TextureFormat::Rgba8, 1, true)), full + 2 * full + 2 * half);
    }

    #[test]
    fn a_cloud_too_big_for_the_device_keeps_every_nth_point() {
        let mesh = crate::geometry::Mesh::points(vec![crate::geometry::Vertex::default(); 1000], None);
        assert_eq!(unshared_order(&mesh, RenderMode::Points, usize::MAX).count(), 6000);
        let kept: Vec<_> = unshared_order(&mesh, RenderMode::Points, 600).collect();
        assert!(kept.len() <= 600 && kept.len() >= 500, "{}", kept.len());
        assert_eq!(&kept[..12], &[0, 0, 0, 0, 0, 0, 10, 10, 10, 10, 10, 10]);
        let (vertices, colors) = unshared_streams(&mesh, RenderMode::Points, 600);
        assert_eq!((vertices.len(), colors.len()), (kept.len(), kept.len()));
    }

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
    fn a_scene_of_a_hundred_objects_renders_in_the_order_of_the_inputs() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let r = render_node(&mut g);
        // Without depth test the last object covers: `object100` must be drawn after `object99`,
        // not between `object10` and `object11` as the names would sort.
        param(&mut g, r, "depth", ParamValue::Bool(false));
        for i in 1..=100 {
            let (position, color) = match i {
                57 => ([2.0, 0.0, 0.0], [0.0, 1.0, 0.0, 1.0]),
                100 => ([0.0; 3], [1.0, 1.0, 1.0, 1.0]),
                _ => ([0.0; 3], [1.0, 0.0, 0.0, 1.0]),
            };
            let o = emissive_object(&mut g, position, color);
            link(&mut g, o, r, &format!("object{i}"));
        }
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 255, 255], "object100 is drawn last");
        assert_eq!(pixel(&e, r, 48, 18), [0, 255, 0, 255], "object57 is drawn");
    }

    #[test]
    fn a_material_shader_reads_the_index_value_and_time_of_each_instance() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let sphere = add_node(&mut g, "geometry.sphere");
        let copies = add_node(&mut g, "geometry.instances");
        link(&mut g, sphere, copies, "input");
        for (p, v) in [("grid_x", 3), ("grid_z", 1)] {
            param(&mut g, copies, p, ParamValue::Int(v));
        }
        param(&mut g, copies, "scale", ParamValue::Float(0.7));
        param(&mut g, copies, "time_step", ParamValue::Float(0.5));
        // Channels 0, 0, 1: one per copy.
        let fan = add_node(&mut g, "channels.fan");
        param(&mut g, fan, "count", ParamValue::Int(3));
        param(&mut g, fan, "index", ParamValue::Float(2.0));
        g.apply(projekt_graph::Command::Connect { from: (fan, "output".into()), to: (copies, "values".into()) }).unwrap();
        let m = add_node(&mut g, "geometry.shader_material");
        link(&mut g, copies, m, "geometry");
        param(&mut g, m, "code", ParamValue::Text(
            "fn material(s: Surface) -> vec4<f32> {\n    emissive = vec3<f32>(f32(s.instance_index) * 0.5, s.instance_value, s.instance_time);\n    return vec4<f32>(0.0, 0.0, 0.0, 1.0);\n}".into(),
        ));
        let r = render_node(&mut g);
        link(&mut g, m, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(m), None);
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 16, 18), [0, 0, 0, 255], "instance 0");
        let middle = pixel(&e, r, 32, 18);
        assert!((127..=128).contains(&middle[0]) && middle[1] == 0 && (127..=128).contains(&middle[2]), "instance 1: {middle:?}");
        assert_eq!(pixel(&e, r, 48, 18), [255, 255, 255, 255], "instance 2");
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
    fn a_roll_of_90_degrees_turns_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let planet = emissive_object(&mut g, [2.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0]);
        let r = render_node(&mut g);
        link(&mut g, planet, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let level = e.read_rgba8(r).unwrap();
        assert_eq!(pixel(&e, r, 46, 18), [255, 255, 255, 255], "the sphere is to the right of the center");

        // Saved viewpoints and a zero roll change nothing.
        param(&mut g, r, "views", ParamValue::Text(r#"[{"name":"Side","azimuth":90,"roll":45}]"#.into()));
        param(&mut g, r, "roll", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.read_rgba8(r).unwrap(), level);

        // The camera banks to the right: what was on the right goes to the top.
        param(&mut g, r, "roll", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 0.2, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 4), [255, 255, 255, 255]);
        assert_eq!(pixel(&e, r, 46, 18), [0, 0, 255, 255]);
        assert_eq!(pixel(&e, r, 32, 31), [0, 0, 255, 255]);

        // Through the channel of the Camera 3D node, which then replaces the parameter.
        let cam = add_node(&mut g, "channels.camera3d");
        param(&mut g, cam, "azimuth", ParamValue::Float(0.0));
        param(&mut g, cam, "elevation", ParamValue::Float(0.0));
        param(&mut g, cam, "distance", ParamValue::Float(6.0));
        param(&mut g, cam, "roll", ParamValue::Float(-90.0));
        link(&mut g, cam, r, "camera");
        e.evaluate(g.graph(), 0.3, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 31), [255, 255, 255, 255]);
        assert_eq!(pixel(&e, r, 32, 4), [0, 0, 255, 255]);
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
        param(&mut g, s, "shader", ParamValue::Text("fn material(s: Surface) -> Surface {\n    var t = s;\n    t.emission = vec3<f32>(0.0, 0.0, 1.0);\n    return t;\n}".into()));
        let r = render_node(&mut g);
        param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        link(&mut g, s, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255]);

        // An invalid shader is reported by the node, which keeps its image.
        param(&mut g, s, "shader", ParamValue::Text("fn material(s: Surface) -> Surface {\n    return unknown;\n}".into()));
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

    /// Cube (side 1) with a white emissive material, in the given render mode (see `render_mode`).
    fn cube_with_mode(g: &mut History, mode: i32) -> NodeId {
        let c = add_node(g, "geometry.cube");
        let m = add_node(g, "geometry.material");
        link(g, c, m, "geometry");
        param(g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(g, m, "emission_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        param(g, m, "emission_intensity", ParamValue::Float(1.0));
        param(g, m, "render_mode", ParamValue::Int(mode));
        m
    }

    /// Render of a scene seen from three quarters, `distance` from the center, on a black background.
    fn render_cube_view(g: &mut History, object: NodeId, distance: f32) -> NodeId {
        let r = render_node(g);
        param(g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(g, r, "azimuth", ParamValue::Float(30.0));
        param(g, r, "elevation", ParamValue::Float(25.0));
        param(g, r, "distance", ParamValue::Float(distance));
        link(g, object, r, "object1");
        r
    }

    fn bright_pixels(e: &Engine, n: NodeId) -> usize {
        e.read_rgba8(n).unwrap().pixels().filter(|p| p.0[0] > 128 || p.0[1] > 128 || p.0[2] > 128).count()
    }

    #[test]
    fn the_default_render_mode_is_the_surface() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = cube_with_mode(&mut g, 0);
        let r = render_cube_view(&mut g, m, 3.0);
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        let solid = e.geometry(m).unwrap().material.as_ref().unwrap().mode;
        assert_eq!(solid, crate::material::RenderMode::Surface);
        assert_eq!(projekt_graph::registry().get("geometry.material").unwrap().param("render_mode").unwrap().default, ParamValue::Int(0));
        assert!(bright_pixels(&e, r) > 150, "the cube is filled");
    }

    #[test]
    fn the_wireframe_of_a_cube_keeps_only_the_edges() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(256, 144);
        let mut g = History::new(Graph::new());
        let solid = cube_with_mode(&mut g, 0);
        let rs = render_cube_view(&mut g, solid, 3.0);
        e.evaluate(g.graph(), 0.0, &[rs]).unwrap();
        let filled = bright_pixels(&e, rs);

        let wire = cube_with_mode(&mut g, 1);
        param(&mut g, wire, "wire_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let rw = render_cube_view(&mut g, wire, 3.0);
        e.evaluate(g.graph(), 0.0, &[rw]).unwrap();
        assert_eq!(e.error(rw), None);
        let img = e.read_rgba8(rw).unwrap();
        let red = img.pixels().filter(|p| p.0[0] > 200 && p.0[1] < 60).count();
        assert!(red > 100, "the edges are drawn in the wire color ({red} pixels)");
        assert!(red * 4 < filled, "only the edges remain: {red} pixels of wire for {filled} filled");
        assert_eq!(img.pixels().filter(|p| p.0[1] > 128).count(), 0, "no surface under the lines");

        // The thickness grows the lines.
        param(&mut g, wire, "wire_width", ParamValue::Float(4.0));
        e.evaluate(g.graph(), 0.1, &[rw]).unwrap();
        let thick = e.read_rgba8(rw).unwrap().pixels().filter(|p| p.0[0] > 200 && p.0[1] < 60).count();
        assert!(thick > red * 2, "thin {red}, thick {thick}");

        // Over the surface: the lines keep their color, the faces stay lit.
        param(&mut g, wire, "wire_edges_only", ParamValue::Bool(false));
        e.evaluate(g.graph(), 0.2, &[rw]).unwrap();
        let img = e.read_rgba8(rw).unwrap();
        assert!(img.pixels().filter(|p| p.0[0] > 200 && p.0[1] > 200).count() > filled / 2, "faces are lit");
        assert!(img.pixels().filter(|p| p.0[0] > 200 && p.0[1] < 60).count() > 100, "lines are visible");
    }

    #[test]
    fn points_replace_the_surface_and_follow_size_and_attenuation() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(256, 144);
        let mut g = History::new(Graph::new());
        let solid = cube_with_mode(&mut g, 0);
        let rs = render_cube_view(&mut g, solid, 3.0);
        e.evaluate(g.graph(), 0.0, &[rs]).unwrap();
        let filled = bright_pixels(&e, rs);

        let points = cube_with_mode(&mut g, 2);
        param(&mut g, points, "point_size", ParamValue::Float(6.0));
        let rp = render_cube_view(&mut g, points, 3.0);
        e.evaluate(g.graph(), 0.0, &[rp]).unwrap();
        assert_eq!(e.error(rp), None);
        let sprites = bright_pixels(&e, rp);
        assert!(sprites > 20 && sprites * 2 < filled, "{sprites} lit pixels for {filled} filled");

        param(&mut g, points, "point_size", ParamValue::Float(12.0));
        e.evaluate(g.graph(), 0.1, &[rp]).unwrap();
        let bigger = bright_pixels(&e, rp);
        assert!(bigger > sprites * 2, "{sprites} then {bigger}");

        // Round sprites cover pi/4 of the square ones.
        let square = {
            param(&mut g, points, "point_round", ParamValue::Bool(false));
            e.evaluate(g.graph(), 0.2, &[rp]).unwrap();
            bright_pixels(&e, rp)
        };
        assert!(bigger < square, "round {bigger}, square {square}");

        // With attenuation, the sprites shrink with the distance to the camera.
        param(&mut g, points, "point_attenuation", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.3, &[rp]).unwrap();
        assert!(bright_pixels(&e, rp) * 2 < square, "attenuated {}", bright_pixels(&e, rp));
    }

    /// Reads the red channel of the Rgba16Float texture of an output port.
    fn read_red(e: &Engine, node: NodeId, port: &str) -> (u32, u32, Vec<f32>) {
        let t = e.port_texture(node, port).expect("texture of the port");
        let (w, h) = (t.width, t.height);
        let row = (w * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let mut values = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let o = (y * row + x * 8) as usize;
                values.push(crate::f16_to_f32(u16::from_le_bytes([data[o], data[o + 1]])));
            }
        }
        (w, h, values)
    }

    /// The depth output is linear between near (0) and far (1), also with MSAA.
    #[test]
    fn the_depth_output_grows_monotonically_with_the_distance() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(128, 72);
        for msaa in [0, 1] {
            let mut g = History::new(Graph::new());
            let s = emissive_object(&mut g, [0.0; 3], [1.0, 1.0, 1.0, 1.0]);
            let r = render_node(&mut g);
            param(&mut g, r, "near", ParamValue::Float(1.0));
            param(&mut g, r, "far", ParamValue::Float(21.0));
            param(&mut g, r, "msaa", ParamValue::Int(msaa));
            link(&mut g, s, r, "object1");
            e.evaluate(g.graph(), 0.0, &[r]).unwrap();
            assert_eq!(e.error(r), None);
            let (w, h, depth) = read_red(&e, r, "depth");
            let at = |x: u32, y: u32| depth[(y * w + x) as usize];
            // The sphere of radius 1 at 6 units: its front is at 5, i.e. (5 - 1) / 20.
            assert!((at(w / 2, h / 2) - 0.2).abs() < 0.01, "center {} (msaa {msaa})", at(w / 2, h / 2));
            assert_eq!(at(1, 1), 1.0, "the background is at the far plane");
            // From the center of the sphere to its edge, the surface moves away.
            let mut previous = at(w / 2, h / 2);
            let mut moved = false;
            for y in (0..h / 2).rev() {
                let d = at(w / 2, y);
                if d >= 0.999 {
                    break;
                }
                assert!(d >= previous - 1e-3, "depth {d} after {previous} at row {y} (msaa {msaa})");
                moved |= d > previous + 0.005;
                previous = d;
            }
            assert!(moved, "the depth must grow towards the edge of the sphere");
        }
    }

    #[test]
    fn the_depth_of_an_object_changes_with_its_distance() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let near = emissive_object(&mut g, [0.0, 0.0, 2.0], [1.0; 4]);
        let r = render_node(&mut g);
        param(&mut g, r, "far", ParamValue::Float(21.0));
        param(&mut g, r, "near", ParamValue::Float(1.0));
        link(&mut g, near, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let (w, h, d) = read_red(&e, r, "depth");
        let close = d[(h / 2 * w + w / 2) as usize];
        let mut g = History::new(Graph::new());
        let far = emissive_object(&mut g, [0.0, 0.0, -4.0], [1.0; 4]);
        let r = render_node(&mut g);
        param(&mut g, r, "far", ParamValue::Float(21.0));
        param(&mut g, r, "near", ParamValue::Float(1.0));
        link(&mut g, far, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let (_, _, d) = read_red(&e, r, "depth");
        assert!(d[(h / 2 * w + w / 2) as usize] > close + 0.3, "near {close}");
    }

    #[test]
    fn the_depth_feeds_the_ssao_node() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(128, 72);
        let mut g = History::new(Graph::new());
        // A floor (flattened cube) and a wall (flattened cube) form a corner.
        let floor = add_node(&mut g, "geometry.cube");
        param(&mut g, floor, "size_x", ParamValue::Float(8.0));
        param(&mut g, floor, "size_y", ParamValue::Float(0.1));
        param(&mut g, floor, "size_z", ParamValue::Float(8.0));
        let wall = add_node(&mut g, "geometry.cube");
        param(&mut g, wall, "size_x", ParamValue::Float(8.0));
        param(&mut g, wall, "size_y", ParamValue::Float(8.0));
        param(&mut g, wall, "size_z", ParamValue::Float(0.1));
        let wall_move = add_node(&mut g, "geometry.transform");
        link(&mut g, wall, wall_move, "input");
        param(&mut g, wall_move, "position_y", ParamValue::Float(4.0));
        param(&mut g, wall_move, "position_z", ParamValue::Float(-4.0));
        let r = add_node(&mut g, "texture.render3d");
        param(&mut g, r, "msaa", ParamValue::Int(0));
        param(&mut g, r, "halo", ParamValue::Float(0.0));
        param(&mut g, r, "azimuth", ParamValue::Float(0.0));
        param(&mut g, r, "elevation", ParamValue::Float(30.0));
        param(&mut g, r, "distance", ParamValue::Float(12.0));
        param(&mut g, r, "near", ParamValue::Float(1.0));
        param(&mut g, r, "far", ParamValue::Float(30.0));
        link(&mut g, floor, r, "object1");
        link(&mut g, wall_move, r, "object2");
        let ao = add_node(&mut g, "texture.ssao");
        g.apply(projekt_graph::Command::Connect { from: (r, "depth".into()), to: (ao, "depth".into()) }).unwrap();
        param(&mut g, ao, "near", ParamValue::Float(1.0));
        param(&mut g, ao, "far", ParamValue::Float(30.0));
        param(&mut g, ao, "radius", ParamValue::Float(1.5));
        e.evaluate(g.graph(), 0.0, &[ao]).unwrap();
        assert_eq!(e.error(r), None);
        assert_eq!(e.error(ao), None);
        let img = e.read_rgba8(ao).unwrap();
        let darkest = img.pixels().map(|p| p.0[0]).min().unwrap();
        assert!(darkest < 235, "the corner between the floor and the wall is occluded ({darkest})");
        assert_eq!(img.get_pixel(1, 1).0[0], 255, "the background is not occluded");
    }

    /// Renders geometries directly (no graph) into a 128x72 RGBA8 image, camera on +Z at 6
    /// units looking at the origin, black background, no halo or MSAA.
    fn render_geometries(e: &Engine, objects: &[Rc<Geometry>], lights: &[Light]) -> image::RgbaImage {
        let camera = Camera::orbit([0.0; 3], 6.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
        render_geometries_with(e, &mut Render3d::default(), objects, lights, &camera, 1)
    }

    /// Same as [`render_geometries`] with a camera, a renderer (kept between frames) and samples.
    pub(super) fn render_geometries_with(
        e: &Engine,
        renderer: &mut Render3d,
        objects: &[Rc<Geometry>],
        lights: &[Light],
        camera: &Camera,
        samples: u32,
    ) -> image::RgbaImage {
        render_scene(e, renderer, objects, lights, camera, samples, &Default::default(), |_| {})
    }

    /// Same as [`render_geometries_with`] with the inputs of the node (`environment`) and settings
    /// changed by `adjust`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_scene(
        e: &Engine,
        renderer: &mut Render3d,
        objects: &[Rc<Geometry>],
        lights: &[Light],
        camera: &Camera,
        samples: u32,
        inputs: &std::collections::BTreeMap<String, crate::operator::Input>,
        adjust: impl FnOnce(&mut Settings),
    ) -> image::RgbaImage {
        let (device, queue) = (e.device(), e.queue());
        let (w, h) = (128u32, 72u32);
        let mut g = History::new(Graph::new());
        let r = add_node(&mut g, "texture.render3d");
        let node = g.graph().node(r).unwrap().clone();
        let def = projekt_graph::registry().get("texture.render3d");
        let output = crate::create_texture(device, w, h, TextureFormat::Rgba8, "test.points");
        let settings = Settings {
            depth: true,
            background: [0.0, 0.0, 0.0, 1.0],
            environment: 1.0,
            environment_rotation: 0.0,
            environment_background: true,
            fog: [0.0; 4],
            halo: 0.0,
            halo_radius: 16.0,
            samples,
            default_lighting: false,
            projection: Default::default(),
            fisheye_angle: std::f32::consts::PI,
        };
        let mut settings = settings;
        adjust(&mut settings);
        let mut resources = crate::operator::Resources::new(device);
        let (states, waiting) = (Default::default(), Default::default());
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
                project_resolution: [w, h],
                project_folder: None,
                ableton: None,
                inputs,
                states: &states,
                pending: &waiting,
                resources: &mut resources,
                preview_watched: true,
            };
            renderer.render(&mut ctx, objects, lights, camera, &settings).expect("render");
        }
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            output.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        image::RgbaImage::from_fn(w, h, |x, y| {
            let p = &data[(y * row + x * 4) as usize..][..4];
            image::Rgba([p[0], p[1], p[2], p[3]])
        })
    }

    /// Grid of `n` x `n` points in the XY plane (side 2), facing the camera, without normals.
    fn point_grid(n: usize, color: [f32; 4]) -> crate::geometry::Mesh {
        let vertices = (0..n * n)
            .map(|k| crate::geometry::Vertex {
                position: [(k % n) as f32 / (n - 1) as f32 * 2.0 - 1.0, (k / n) as f32 / (n - 1) as f32 * 2.0 - 1.0, 0.0],
                normal: [0.0; 3],
                uv: [0.0; 2],
            })
            .collect();
        crate::geometry::Mesh::points(vertices, Some(vec![color; n * n]))
    }

    fn count_pixels(img: &image::RgbaImage, f: impl Fn([u8; 4]) -> bool) -> usize {
        img.pixels().filter(|p| f(p.0)).count()
    }

    fn sun() -> Light {
        Light { kind: LightKind::Directional, color: [1.0; 3], direction: [0.0, 0.0, 1.0], position: [0.0; 3], range: 1.0, ..Default::default() }
    }

    #[test]
    fn a_point_cloud_is_drawn_as_colored_unlit_points_with_the_default_material() {
        let Some(e) = engine() else { return };
        let cloud = Rc::new(Geometry::from_mesh(point_grid(8, [1.0, 0.0, 0.0, 1.0])));
        assert!(cloud.material.is_none());
        // A sun that lights nothing the camera sees: unlit points keep their color anyway.
        let img = render_geometries(&e, std::slice::from_ref(&cloud), &[sun()]);
        let red = count_pixels(&img, |p| p == [255, 0, 0, 255]);
        assert!(red >= 64, "every point is visible in its color ({red} red pixels)");
        assert_eq!(count_pixels(&img, |p| p[1] > 0 || p[2] > 0), 0, "nothing else is drawn");
        assert!(red <= 64 * 9, "small default points ({red} pixels)");

        // The Points settings of a material still apply.
        let big = Rc::new(cloud.with_material(Material { mode: RenderMode::Points, point_size: 6.0, point_round: false, ..Default::default() }));
        let bigger = count_pixels(&render_geometries(&e, &[big], &[]), |p| p == [255, 0, 0, 255]);
        assert!(bigger > red * 3, "default {red}, 6 px squares {bigger}");

        // A transparent vertex alpha fades the points away.
        let faded = Rc::new(Geometry::from_mesh(point_grid(8, [1.0, 0.0, 0.0, 0.0])));
        assert_eq!(count_pixels(&render_geometries(&e, &[faded], &[]), |p| p[0] > 0), 0);
    }

    #[test]
    fn vertex_colors_multiply_the_material_color_on_surfaces() {
        let Some(e) = engine() else { return };
        // A quad facing +Z, yellow vertices, magenta material, ambient light: red.
        let mut quad = crate::geometry::plane(2.0, 2.0, 1, 1);
        for v in &mut quad.vertices {
            v.position = [v.position[0], -v.position[2], 0.0];
            v.normal = [0.0, 0.0, 1.0];
        }
        let n = quad.vertices.len();
        let quad = Geometry::from_mesh(quad.with_colors(Some(vec![[1.0, 1.0, 0.0, 1.0]; n])));
        let quad = Rc::new(quad.with_material(Material { color: [1.0, 0.0, 1.0, 1.0], roughness: 1.0, ..Default::default() }));
        let ambient = Light { kind: LightKind::Ambient, color: [1.0; 3], direction: [0.0, -1.0, 0.0], position: [0.0; 3], range: 1.0, ..Default::default() };
        let img = render_geometries(&e, &[quad], &[ambient]);
        assert_eq!(img.get_pixel(64, 36).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 1).0, [0, 0, 0, 255]);
    }

    /// One splat of linear color `rgb`, isotropic standard deviation `sigma`, at `position`.
    pub(super) fn splat(position: [f32; 3], sigma: f32, opacity: f32, rgb: [f32; 3]) -> crate::splats::SplatCloud {
        let mut s = crate::splats::SplatCloud::new(0);
        s.push(position, [sigma; 3], [1.0, 0.0, 0.0, 0.0], opacity, [0.0; 3], &[]);
        s.set_linear_color(0, rgb);
        s
    }

    fn center(img: &image::RgbaImage) -> [u8; 4] {
        img.get_pixel(64, 36).0
    }

    #[test]
    fn a_single_opaque_red_splat_colors_the_center_red() {
        let Some(e) = engine() else { return };
        let g = Rc::new(Geometry::from_splats(splat([0.0; 3], 0.3, 1.0, [1.0, 0.0, 0.0])));
        let img = render_geometries(&e, std::slice::from_ref(&g), &[]);
        let p = center(&img);
        assert!(p[0] >= 245 && p[1] <= 3 && p[2] <= 3, "{p:?}");
        assert_eq!(img.get_pixel(1, 1).0, [0, 0, 0, 255], "the background stays black around the splat");
        // With MSAA too.
        let camera = Camera::orbit([0.0; 3], 6.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
        let p = center(&render_geometries_with(&e, &mut Render3d::default(), &[g], &[], &camera, 4));
        assert!(p[0] >= 245 && p[1] <= 3, "MSAA: {p:?}");
    }

    #[test]
    fn a_splat_behind_an_opaque_cube_is_hidden() {
        let Some(e) = engine() else { return };
        let cube = Rc::new(Geometry::from_mesh(crate::geometry::cube([1.0; 3], 1)).with_material(Material {
            color: [0.0, 0.0, 0.0, 1.0],
            emission: [0.0, 1.0, 0.0],
            ..Default::default()
        }));
        let behind = Rc::new(Geometry::from_splats(splat([0.0, 0.0, -2.0], 0.3, 1.0, [1.0, 0.0, 0.0])));
        let in_front = Rc::new(Geometry::from_splats(splat([0.0, 0.0, 2.0], 0.3, 1.0, [1.0, 0.0, 0.0])));
        // Whatever the input order, the cube hides the splat behind it.
        for objects in [[behind.clone(), cube.clone()], [cube.clone(), behind]] {
            assert_eq!(center(&render_geometries(&e, &objects, &[])), [0, 255, 0, 255]);
        }
        let p = center(&render_geometries(&e, &[cube, in_front], &[]));
        assert!(p[0] >= 245 && p[1] <= 5, "a splat in front covers the cube: {p:?}");
    }

    #[test]
    fn two_overlapping_splats_blend_in_depth_order() {
        let Some(e) = engine() else { return };
        let near = splat([0.0, 0.0, 1.0], 0.5, 0.5, [1.0, 0.0, 0.0]);
        let far = splat([0.0, 0.0, -1.0], 0.5, 0.5, [0.0, 1.0, 0.0]);
        for near_first in [true, false] {
            let mut cloud = if near_first { near.clone() } else { far.clone() };
            cloud.append(if near_first { &far } else { &near });
            let p = center(&render_geometries(&e, &[Rc::new(Geometry::from_splats(cloud))], &[]));
            // Red over green over black: about 0.5 red and 0.25 green.
            assert!((115..=135).contains(&p[0]) && (55..=72).contains(&p[1]) && p[2] == 0, "near first {near_first}: {p:?}");
        }
    }

    #[test]
    fn instances_place_and_scale_the_splats() {
        let Some(e) = engine() else { return };
        let cloud = Rc::new(splat([0.0; 3], 0.1, 1.0, [1.0, 1.0, 1.0]));
        let instance = |m| crate::geometry::Instance { matrix: m, color: [1.0, 0.0, 0.0, 1.0], ..crate::geometry::Instance::identity() };
        let g = Geometry::with_instances(Rc::new(crate::geometry::Mesh::new(Vec::new(), Vec::new())), vec![
            instance(crate::geometry::translation([1.5, 0.0, 0.0])),
            instance(crate::geometry::trs_matrix([-1.5, 0.0, 0.0], [0.0, 0.0, 45.0], [3.0; 3])),
        ])
        .with_splats(Some(cloud));
        let img = render_geometries(&e, &[Rc::new(g)], &[]);
        assert_eq!(center(&img), [0, 0, 0, 255], "nothing at the origin");
        let red = |x0: u32, x1: u32| (x0..x1).flat_map(|x| (0..72).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[0] > 128).count();
        let (left, right) = (red(0, 64), red(64, 128));
        assert!(right > 0 && img.get_pixel(64 + 22, 36).0[0] > 150, "translated to the right ({right} pixels)");
        assert!(left > right * 4, "the scaled instance is bigger: {left} vs {right}");
        assert!(img.pixels().all(|p| p.0[1] == 0), "the instance color tints the splats");
    }

    #[test]
    fn spherical_harmonics_of_degree_1_change_the_color_with_the_view() {
        let Some(e) = engine() else { return };
        let mut s = crate::splats::SplatCloud::new(1);
        // Neutral color with a red term on the X basis (-C1 x): seen from +X the direction
        // towards the splat is -X, so the red channel rises by C1.
        let mut rest = [0.0f32; 9];
        rest[2] = 1.0;
        s.push([0.0; 3], [0.4; 3], [1.0, 0.0, 0.0, 0.0], 1.0, [0.0; 3], &rest);
        let g = Rc::new(Geometry::from_splats(s));
        let mut renderer = Render3d::default();
        let mut seen = |azimuth: f32| {
            let camera = Camera::orbit([0.0; 3], 6.0, azimuth, 0.0, 45.0, 128.0 / 72.0);
            center(&render_geometries_with(&e, &mut renderer, std::slice::from_ref(&g), &[], &camera, 1))
        };
        let front = seen(0.0);
        let side = seen(90.0);
        let other = seen(-90.0);
        assert!((front[0] as i32 - front[1] as i32).abs() <= 2, "gray from the front: {front:?}");
        assert!(side[0] > front[0] + 40 && side[1] == front[1], "red from +X: {front:?} {side:?}");
        assert!(other[0] + 40 < front[0], "less red from -X: {other:?}");
    }

    #[test]
    fn splats_are_sorted_again_only_when_the_view_changes() {
        let Some(e) = engine() else { return };
        let g = Rc::new(Geometry::from_splats(splat([0.0; 3], 0.3, 1.0, [1.0, 0.0, 0.0])));
        let mut renderer = Render3d::default();
        let camera = Camera::orbit([0.0; 3], 6.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
        for _ in 0..3 {
            render_geometries_with(&e, &mut renderer, std::slice::from_ref(&g), &[], &camera, 1);
        }
        assert_eq!(renderer.splats.sorts, 1);
        let moved = Camera::orbit([0.0; 3], 6.0, 10.0, 0.0, 45.0, 128.0 / 72.0);
        let p = center(&render_geometries_with(&e, &mut renderer, &[g], &[], &moved, 1));
        assert_eq!(renderer.splats.sorts, 2);
        assert!(p[0] > 240, "{p:?}");
    }

    /// Splat frame time (1080p, 1 million random splats of degree 3, camera turning so that every
    /// frame sorts again): `cargo test -p projekt-engine bench_splat -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement, not a check"]
    fn bench_splat_frame_time() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let mut g = History::new(Graph::new());
        let r = add_node(&mut g, "texture.render3d");
        let node = g.graph().node(r).unwrap().clone();
        let def = projekt_graph::registry().get("texture.render3d");
        let output = crate::create_texture(device, 1920, 1080, TextureFormat::Rgba16Float, "bench");
        let n = 1_000_000;
        let mut cloud = crate::splats::SplatCloud::with_capacity(n, 3);
        let mut seed = 7u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let rest: Vec<f32> = (0..45).map(|k| (k as f32 * 0.37).sin() * 0.1).collect();
        for _ in 0..n {
            let p = [random() * 4.0 - 2.0, random() * 4.0 - 2.0, random() * 4.0 - 2.0];
            let q = [random() - 0.5, random() - 0.5, random() - 0.5, random() - 0.5];
            cloud.push(p, [0.01 + random() * 0.02; 3], q, random(), [random() * 2.0 - 1.0; 3], &rest);
        }
        let objects = [Rc::new(Geometry::from_splats(cloud))];
        let settings = Settings {
            depth: true,
            background: [0.0, 0.0, 0.0, 1.0],
            environment: 1.0,
            environment_rotation: 0.0,
            environment_background: true,
            fog: [0.0; 4],
            halo: 0.0,
            halo_radius: 16.0,
            samples: 4,
            default_lighting: false,
            projection: Default::default(),
            fisheye_angle: std::f32::consts::PI,
        };
        let mut renderer = Render3d::default();
        let mut resources = crate::operator::Resources::new(device);
        let mut frame = 0u32;
        let mut image = |renderer: &mut Render3d, turn: bool| {
            let camera = Camera::orbit([0.0; 3], 6.0, if turn { frame as f32 } else { 0.0 }, 20.0, 45.0, 1920.0 / 1080.0);
            frame += 1;
            let (inputs, states, waiting) = (Default::default(), Default::default(), Default::default());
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
                    preview_watched: true,
                };
                renderer.render(&mut ctx, &objects, &[], &camera, &settings).expect("render");
            }
            queue.submit(Some(enc.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        };
        for turn in [true, false] {
            for _ in 0..5 {
                image(&mut renderer, turn);
            }
            let start = std::time::Instant::now();
            for _ in 0..30 {
                image(&mut renderer, turn);
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / 30.0;
            let what = if turn { "sorted every frame" } else { "still camera, no sort" };
            eprintln!("SPLATS 1080p MSAA x4, 1M splats degree 3, {what}: {ms:.2} ms per frame (GPU + submission)");
            assert!(ms < 1000.0, "the frame must stay reasonable ({ms:.1} ms)");
        }
    }

    fn noise_at(time: f32) -> Deformer {
        Deformer::Noise {
            noise: PointsNoise { curl: true, amplitude: 0.3, frequency: 1.1, speed: 1.0, seed: 7, axis_amount: [1.0; 3], octaves: 2 },
            time,
        }
    }

    /// Gradient along X from orange to cyan over `[-1, 1]`.
    fn gradient_along_x() -> Deformer {
        Deformer::Color(ColorDeform {
            source: ColorSource::gradient(Measure::Along([1.0, 0.0, 0.0]), &[(0.0, [1.0, 0.4, 0.0, 1.0]), (1.0, [0.0, 0.8, 1.0, 1.0])], (-1.0, 1.0)),
            blend: ColorBlend { mode: BlendMode::Replace, mix: 1.0, alpha: 1.0 },
            clear_view_dependent: true,
        })
    }

    /// `g` with `stack` recorded, not applied (as the point nodes leave it).
    fn with_stack(g: Rc<Geometry>, stack: &[Deformer]) -> Rc<Geometry> {
        stack.iter().fold(g, |g, d| Rc::new(g.with_deformer(g.mesh.clone(), d.clone())))
    }

    /// Pixels of `a` and `b` that differ by more than `threshold` on a channel.
    fn differing(a: &image::RgbaImage, b: &image::RgbaImage, threshold: u8) -> usize {
        a.pixels().zip(b.pixels()).filter(|(p, q)| (0..4).any(|k| p.0[k].abs_diff(q.0[k]) > threshold)).count()
    }

    fn a_deformed_cloud_drawn_on_the_gpu_looks_like_its_bake(e: &Engine) {
        let grid = Geometry::from_mesh(point_grid(24, [1.0; 4]));
        let points = Material { mode: RenderMode::Points, point_size: 3.0, point_round: false, ..Default::default() };
        let raw = Rc::new(grid.with_material(points));
        let cloud = with_stack(raw.clone(), &[noise_at(1.7), gradient_along_x()]);
        assert_eq!(deform_plan(&cloud, &Material::default()).1.len(), 1 + 2 * crate::deform_gpu::RECORD_WORDS, "drawn on the GPU");
        let gpu = render_geometries(e, std::slice::from_ref(&cloud), &[]);
        let cpu = render_geometries(e, &[cloud.baked()], &[]);
        let visible = count_pixels(&cpu, |p| p[0] > 0 || p[1] > 0 || p[2] > 0);
        assert!(visible > 24 * 24, "the points are visible ({visible} pixels)");
        let off = differing(&gpu, &cpu, 8);
        assert!(off <= visible / 50 + 4, "{off} of {visible} pixels differ from the bake");
        let unmoved = render_geometries(e, &[raw], &[]);
        assert!(differing(&gpu, &unmoved, 8) > visible / 4, "the deformers are applied");

        // Surface mode: a color deformer recolors the vertices of a mesh.
        let mut quad = crate::geometry::plane(2.0, 2.0, 8, 8);
        for v in &mut quad.vertices {
            v.position = [v.position[0], -v.position[2], 0.0];
            v.normal = [0.0, 0.0, 1.0];
        }
        let quad = Rc::new(Geometry::from_mesh(quad).with_material(Material { roughness: 1.0, ..Default::default() }));
        let painted = with_stack(quad, &[gradient_along_x()]);
        assert!(!painted.mesh.is_point_cloud());
        let ambient = Light { kind: LightKind::Ambient, color: [1.0; 3], direction: [0.0, -1.0, 0.0], position: [0.0; 3], range: 1.0, ..Default::default() };
        let gpu = render_geometries(e, std::slice::from_ref(&painted), &[ambient]);
        let cpu = render_geometries(e, &[painted.baked()], &[ambient]);
        assert_eq!(differing(&gpu, &cpu, 2), 0);
        let (left, right) = (gpu.get_pixel(52, 36).0, gpu.get_pixel(76, 36).0);
        assert!(left[0] > left[2] && right[2] > right[0], "gradient from orange to cyan: {left:?} {right:?}");
    }

    fn an_animated_cloud_keeps_one_unshared_buffer_across_frames(e: &Engine) {
        let base = Rc::new(Geometry::from_mesh(point_grid(16, [1.0; 4])));
        let camera = Camera::orbit([0.0; 3], 6.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
        let mut renderer = Render3d::default();
        let mut first: Option<(wgpu::Buffer, wgpu::Buffer)> = None;
        let mut images = Vec::new();
        for frame in 0..4 {
            // A new geometry every frame, as the noise node outputs it: same mesh, new stack.
            let g = with_stack(base.clone(), &[noise_at(frame as f32 * 0.5)]);
            images.push(render_geometries_with(e, &mut renderer, &[g], &[], &camera, 1));
            assert_eq!(renderer.unshared.len(), 1, "frame {frame}");
            let u = &renderer.unshared[0];
            assert!(Rc::ptr_eq(&u.mesh, &base.mesh));
            let buffers = (u.buffer.clone(), u.colors.clone());
            assert_eq!(first.get_or_insert_with(|| buffers.clone()), &buffers, "frame {frame}: the buffers are kept");
            assert_eq!(renderer.deform_slots.len(), 1);
        }
        assert!(differing(&images[0], &images[3], 8) > 0, "the cloud moves");
    }

    fn the_wireframe_and_deep_stacks_draw_the_bake(e: &Engine) {
        let wire = Material { mode: RenderMode::Wireframe, wire_width: 2.0, ..Default::default() };
        let cube = Rc::new(Geometry::from_mesh(crate::geometry::cube([1.5; 3], 1)).with_material(wire));
        let painted = with_stack(cube, &[gradient_along_x()]);
        let (drawn, packed) = deform_plan(&painted, &Material::default());
        assert!(Rc::ptr_eq(&drawn, &painted.baked()) && drawn.deformers.is_empty());
        assert_eq!(packed, NO_DEFORMERS);
        let ambient = Light { kind: LightKind::Ambient, color: [1.0; 3], direction: [0.0, -1.0, 0.0], position: [0.0; 3], range: 1.0, ..Default::default() };
        let gpu = render_geometries(e, std::slice::from_ref(&painted), &[ambient]);
        assert_eq!(differing(&gpu, &render_geometries(e, &[painted.baked()], &[ambient]), 0), 0);
        assert!(count_pixels(&gpu, |p| p[0] > 0) > 50, "the edges are drawn");

        // Deeper than the GPU takes: baked, in every mode.
        let cloud = Rc::new(Geometry::from_mesh(point_grid(8, [1.0; 4])));
        let deep = with_stack(cloud.clone(), &vec![noise_at(0.3); crate::deform_gpu::MAX_GPU_DEFORMERS + 1]);
        let (drawn, packed) = deform_plan(&deep, &Material::default());
        assert!(Rc::ptr_eq(&drawn, &deep.baked()) && packed == NO_DEFORMERS);
        assert!(count_pixels(&render_geometries(e, &[deep], &[]), |p| p[0] > 0) > 0);
        // Within the limit: the geometry itself, with its stack.
        let shallow = with_stack(cloud, &[noise_at(0.3)]);
        assert!(Rc::ptr_eq(&deform_plan(&shallow, &Material::default()).0, &shallow));
    }

    fn material_shaders_still_compile_with_the_deformers(e: &Engine) {
        let surface = "fn material(s: Surface) -> Surface {\n    var t = s;\n    t.emission = vec3<f32>(0.0, 0.0, 1.0);\n    return t;\n}";
        assert_eq!(validate_material_shader(e.device(), surface, ShaderKind::Surface), Ok(()));
        assert_eq!(validate_material_shader(e.device(), DEFAULT_COLOR_SHADER, ShaderKind::Color), Ok(()));
        let error = validate_material_shader(e.device(), "fn material(s: Surface) -> Surface {\n    return unknown;\n}", ShaderKind::Surface);
        assert!(error.is_err());
        // A name the deform snippet declares is a clash: the check compiles the whole object module.
        let clash = "fn deform_point(index: u32) -> u32 {\n    return index;\n}\nfn material(s: Surface) -> Surface {\n    return s;\n}";
        assert!(validate_material_shader(e.device(), clash, ShaderKind::Surface).is_err());
    }

    /// 10 x 10 splats of `degree` 0 or 1 facing the camera, after 50 mesh vertices behind the
    /// camera (so that the hash index of a splat adds the vertex count to its own index).
    fn splats_after_vertices(degree: u8) -> Rc<Geometry> {
        let mut s = crate::splats::SplatCloud::new(degree);
        let rest: Vec<f32> = (0..9 * usize::from(degree)).map(|k| 0.15 * (k as f32 * 1.3).sin()).collect();
        for k in 0..100 {
            let (x, y) = ((k % 10) as f32 / 9.0 * 3.0 - 1.5, (k / 10) as f32 / 9.0 * 1.6 - 0.8);
            s.push([x, y, 0.0], [0.07; 3], [1.0, 0.0, 0.0, 0.0], 0.9, [0.4, (k % 7) as f32 * 0.1 - 0.3, -0.2], &rest);
        }
        let behind = (0..50)
            .map(|k| crate::geometry::Vertex { position: [k as f32 * 0.01, 0.0, 50.0], normal: [0.0; 3], uv: [0.0; 2] })
            .collect();
        Rc::new(Geometry::from_mesh(crate::geometry::Mesh::points(behind, None)).with_splats(Some(Rc::new(s))))
    }

    fn splat_scatter() -> Deformer {
        Deformer::Scatter(crate::deform::Scatter {
            amount: 0.5,
            distance: 0.6,
            mode: crate::deform::SCATTER_RANDOM,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            turbulence: 0.0,
            turbulence_scale: 1.0,
            delay: 0.6,
            spread: 0.5,
            seed: 11,
            gravity: 0.2,
            shrink: 0.7,
            fade: 0.6,
        })
    }

    fn deformed_splats_look_like_their_bake(e: &Engine) {
        // The color deformers repaint the degree 0 color on both sides. A repainted splat that
        // they clear has only that color; the others keep their higher-order terms, which the
        // GPU shifts linearly and the bake through the sRGB code: the two agree up to the sRGB
        // curve, which the tolerance of the comparison allows.
        let solid_multiply = |clear_view_dependent| {
            vec![noise_at(0.4), Deformer::Color(ColorDeform {
                source: ColorSource::Solid([0.2, 1.0, 0.4, 1.0]),
                blend: ColorBlend { mode: BlendMode::Multiply, mix: 0.5, alpha: 0.8 },
                clear_view_dependent,
            })]
        };
        let stacks = [
            ("noise, scatter, gradient", 1, vec![noise_at(1.7), splat_scatter(), gradient_along_x()]),
            ("scatter alone", 1, vec![splat_scatter()]),
            ("solid multiply at half mix", 0, solid_multiply(true)),
            ("solid multiply at half mix, degree 3 keeps the terms", 3, solid_multiply(false)),
            ("solid multiply at half mix, degree 3 clears the terms", 3, solid_multiply(true)),
            ("gradient at half mix, degree 3 keeps the terms", 3, vec![Deformer::Color(ColorDeform {
                source: ColorSource::gradient(Measure::Height, &[(-1.0, [0.9, 0.1, 0.0, 1.0]), (1.0, [0.0, 0.2, 1.0, 1.0])], (-1.0, 1.0)),
                blend: ColorBlend { mode: BlendMode::Replace, mix: 0.5, alpha: 1.0 },
                clear_view_dependent: false,
            })]),
        ];
        for (name, degree, stack) in stacks {
            let raw = splats_after_vertices(degree);
            let unmoved = render_geometries(e, std::slice::from_ref(&raw), &[]);
            let g = with_stack(raw.clone(), &stack);
            let gpu = render_geometries(e, std::slice::from_ref(&g), &[]);
            let cpu = render_geometries(e, &[g.baked()], &[]);
            let visible = count_pixels(&cpu, |p| p[0] > 0 || p[1] > 0 || p[2] > 0);
            assert!(visible > 400, "{name}: the splats are visible ({visible} pixels)");
            let off = differing(&gpu, &cpu, 10);
            assert!(off <= visible / 40 + 4, "{name}: {off} of {visible} pixels differ from the bake");
            assert!(differing(&gpu, &unmoved, 10) > visible / 10, "{name}: the deformers are applied");
        }
    }

    fn an_animated_splat_stack_does_not_upload_the_cloud_again(e: &Engine) {
        let raw = splats_after_vertices(1);
        let camera = Camera::orbit([0.0; 3], 6.0, 0.0, 0.0, 45.0, 128.0 / 72.0);
        let mut renderer = Render3d::default();
        let mut images = Vec::new();
        for frame in 0..4 {
            // A new geometry every frame, as the point nodes output it: same splats, new stack.
            let g = with_stack(raw.clone(), &[noise_at(frame as f32 * 0.5), gradient_along_x()]);
            images.push(render_geometries_with(e, &mut renderer, std::slice::from_ref(&g), &[], &camera, 1));
            assert!(!g.is_baked(), "frame {frame}: the splats are not baked");
        }
        assert_eq!(renderer.splats.uploads, 1, "the cloud is uploaded once");
        assert_eq!(renderer.splats.sorts, 4, "every new stack is sorted again with its depths");
        assert!(differing(&images[0], &images[3], 8) > 0, "the splats move");

        // Deeper than the GPU takes: the bake is drawn.
        let deep = with_stack(raw, &vec![noise_at(0.3); crate::deform_gpu::MAX_GPU_DEFORMERS + 1]);
        let img = render_geometries_with(e, &mut renderer, std::slice::from_ref(&deep), &[], &camera, 1);
        assert!(deep.is_baked() && count_pixels(&img, |p| p[0] > 0) > 100);
    }

    /// The deformed splat checks share one engine (see [`deformers_run_in_the_vertex_shader`]).
    #[test]
    fn splat_deformers_run_in_the_preprocessing_pass() {
        let Some(e) = engine() else { return };
        deformed_splats_look_like_their_bake(&e);
        an_animated_splat_stack_does_not_upload_the_cloud_again(&e);
    }

    /// CPU time of the node for an animated cloud of 1M points (1080p, Points mode):
    /// `cargo test -p projekt-engine --lib bench_deformed_cloud_cpu_time -- --ignored --nocapture`.
    /// Target: under 3 ms per frame (only the stack is uploaded, the points never are).
    /// The deformer checks share one engine: every GPU test opens its own device and they all
    /// run at once, so a few more devices can exhaust the memory of a shared GPU.
    #[test]
    fn deformers_run_in_the_vertex_shader() {
        let Some(e) = engine() else { return };
        a_deformed_cloud_drawn_on_the_gpu_looks_like_its_bake(&e);
        an_animated_cloud_keeps_one_unshared_buffer_across_frames(&e);
        the_wireframe_and_deep_stacks_draw_the_bake(&e);
        material_shaders_still_compile_with_the_deformers(&e);
    }

    #[test]
    #[ignore = "measurement, not a check"]
    fn bench_deformed_cloud_cpu_time() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let mut g = History::new(Graph::new());
        let r = add_node(&mut g, "texture.render3d");
        let node = g.graph().node(r).unwrap().clone();
        let def = projekt_graph::registry().get("texture.render3d");
        let output = crate::create_texture(device, 1920, 1080, TextureFormat::Rgba16Float, "bench");
        let base = Rc::new(crate::deform::motion::fixtures::cloud(1_000_000));
        let camera = Camera::orbit([0.0; 3], 4.0, 20.0, 25.0, 45.0, 1920.0 / 1080.0);
        let settings = Settings {
            depth: true,
            background: [0.0, 0.0, 0.0, 1.0],
            environment: 1.0,
            environment_rotation: 0.0,
            environment_background: true,
            fog: [0.0; 4],
            halo: 0.0,
            halo_radius: 16.0,
            samples: 1,
            default_lighting: false,
            projection: Default::default(),
            fisheye_angle: std::f32::consts::PI,
        };
        let mut renderer = Render3d::default();
        let mut resources = crate::operator::Resources::new(device);
        let mut cpu = Vec::new();
        for frame in 0..60 {
            let objects = [with_stack(base.clone(), &[noise_at(frame as f32 / 60.0), gradient_along_x()])];
            let (inputs, states, waiting) = (Default::default(), Default::default(), Default::default());
            let mut enc = device.create_command_encoder(&Default::default());
            let start = std::time::Instant::now();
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
                    preview_watched: true,
                };
                renderer.render(&mut ctx, &objects, &[], &camera, &settings).expect("render");
            }
            // The first frames build the pipeline and the unshared buffers.
            if frame >= 10 {
                cpu.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            queue.submit(Some(enc.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        cpu.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = cpu[cpu.len() / 2];
        eprintln!("DEFORMED CLOUD 1M points 1080p: render node CPU {median:.3} ms per frame (median)");
        assert!(median < 3.0, "{median:.3} ms");
    }

    /// End to end, engine and graph: 1M points through noise, scatter, color and a Points material
    /// into a 1280x720 render, animated over 60 frames. The CPU time of the whole evaluation must
    /// stay under 8 ms per frame in release (median; every frame is printed). The full frame time,
    /// waiting for the GPU, gives the frame rate.
    /// `cargo test --release -p projekt-engine --lib bench_animated_million_point_graph -- --ignored --nocapture`
    #[test]
    #[ignore = "performance measurement, run by hand in release"]
    fn bench_animated_million_point_graph() {
        const POINTS: usize = 1_000_000;
        const FRAMES: usize = 60;
        const WARMUP: usize = 30;
        let Some(mut e) = crate::tests::exclusive_engine() else { return };
        e.set_resolution(1280, 720);
        let mut g = History::new(Graph::new());
        let sphere = add_node(&mut g, "geometry.sphere");
        let cloud = add_node(&mut g, "geometry.mesh_to_points");
        link(&mut g, sphere, cloud, "input");
        int(&mut g, cloud, "count", POINTS as i32);
        let noise = add_node(&mut g, "geometry.points_noise");
        link(&mut g, cloud, noise, "input");
        param(&mut g, noise, "amplitude", ParamValue::Float(0.2));
        let scatter = add_node(&mut g, "geometry.points_scatter");
        link(&mut g, noise, scatter, "input");
        param(&mut g, scatter, "amount", ParamValue::Float(0.3));
        let color = add_node(&mut g, "geometry.points_color");
        link(&mut g, scatter, color, "input");
        let material = add_node(&mut g, "geometry.material");
        link(&mut g, color, material, "geometry");
        int(&mut g, material, "render_mode", 2);
        let render = add_node(&mut g, "texture.render3d");
        link(&mut g, material, render, "object1");

        let wait = |e: &Engine| e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (mut cpu, mut total) = (Vec::new(), Vec::new());
        for frame in 0..WARMUP + FRAMES {
            // The scatter amount moves too, as when audio drives it.
            let amount = 0.3 + 0.2 * (frame as f32 * 0.2).sin();
            param(&mut g, scatter, "amount", ParamValue::Float(amount));
            let start = std::time::Instant::now();
            let report = e.evaluate(g.graph(), frame as f32 / 60.0, &[render]).unwrap();
            let submitted = start.elapsed();
            wait(&e);
            let done = start.elapsed();
            // The first frames sample the cloud, build the pipelines and upload the points.
            if frame >= WARMUP {
                assert!(report.recomputed.contains(&render), "frame {frame}: the render is redrawn");
                cpu.push(submitted.as_secs_f64() * 1000.0);
                total.push(done.as_secs_f64() * 1000.0);
            }
        }
        for n in [sphere, cloud, noise, scatter, color, material, render] {
            assert_eq!(e.error(n), None);
        }
        let out = e.geometry(material).unwrap();
        assert_eq!((out.vertex_count(), out.deformers.len()), (POINTS, 3));
        assert!(!out.is_baked(), "the points are never deformed on the CPU");
        let image = e.read_rgba8(render).unwrap();
        assert_eq!(image.dimensions(), (1280, 720));
        assert!(bright_pixels(&e, render) > 10_000, "the cloud is drawn");

        for (frame, (c, t)) in cpu.iter().zip(&total).enumerate() {
            eprintln!("frame {frame:2}: evaluation CPU {c:.3} ms, with the GPU {t:.3} ms");
        }
        let stats = |v: &[f64]| {
            let mut sorted = v.to_vec();
            sorted.sort_by(f64::total_cmp);
            (v.iter().sum::<f64>() / v.len() as f64, sorted[sorted.len() / 2], sorted[sorted.len() - 1])
        };
        let (mean, median, max) = stats(&cpu);
        eprintln!("1M ANIMATED POINTS 720p, evaluation CPU: mean {mean:.3} ms, median {median:.3} ms, max {max:.3} ms");
        let (mean, frame_median, max) = stats(&total);
        eprintln!(
            "1M ANIMATED POINTS 720p, CPU + GPU: mean {mean:.3} ms, median {frame_median:.3} ms, max {max:.3} ms ({:.0} frames/s)",
            1000.0 / frame_median
        );
        if !cfg!(debug_assertions) {
            assert!(median < 8.0, "evaluation CPU {median:.3} ms per frame");
        }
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
            ..Default::default()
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
                    let instances: Vec<_> = (0..per_object)
                        .map(|k| {
                            let i = o * per_object + k;
                            let a = i as f32 * 2.399_963;
                            let radius = 1.0 + 7.0 * ((i as f32 + 1.0) / (objects * per_object) as f32).sqrt();
                            crate::geometry::Instance {
                                matrix: crate::geometry::translation([radius * a.cos(), (i % 7) as f32 * 0.3 - 1.0, radius * a.sin()]),
                                ..crate::geometry::Instance::identity()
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
                environment_rotation: 0.0,
                environment_background: true,
                fog: [0.0; 4],
                halo,
                halo_radius: 16.0,
                samples,
                default_lighting: false,
                projection: Default::default(),
                fisheye_angle: std::f32::consts::PI,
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
                        preview_watched: true,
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

#[cfg(test)]
#[path = "texture_render3d/shadow_tests.rs"]
mod shadow_tests;

#[cfg(test)]
#[path = "texture_render3d/environment_tests.rs"]
mod environment_tests;

#[cfg(test)]
#[path = "texture_render3d/projection_tests.rs"]
mod projection_tests;

#[cfg(test)]
#[path = "texture_render3d/lens_shift_tests.rs"]
mod lens_shift_tests;
