//! Building blocks shared by the 3D nodes (`texture.relief3d`, `texture.lidar`): the WGSL header (the
//! uniform buffer, the vertex grid, the surface displaced by luminance, the
//! normals), the camera (`camera` input if connected, otherwise parameters) and the construction of the
//! uniform buffer. This file declares no operator.

use crate::Context;
use crate::bindings::BindingKind;
use crate::render3d::{Camera, Mat4};
use projekt_graph::camera::EXACT_CAMERA_CHANNEL;

/// Number of vec4s that follow the matrix in the uniform buffer (see [`HEADER`]).
pub(crate) const FIELDS: usize = 7;

/// Group 0 bindings of the 3D nodes: uniforms, depth, color, sampler.
pub(crate) const BINDINGS: [BindingKind; 4] = [
    BindingKind::Uniform,
    BindingKind::FilterableTexture,
    BindingKind::FilterableTexture,
    BindingKind::Sampler,
];

/// Common WGSL header. `u.vp` is the view-projection matrix; the following vec4s (`a` to `far`)
/// are filled by each node, in the order of [`FIELDS`] (see the comment on each
/// field). The depth (luminance of `depth`) displaces the surface, `color` is the texture.
pub(crate) const HEADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    // a = (grid columns, grid rows, relief, size)
    a: vec4<f32>,
    // b = (shape: 0 plane, 1 sphere; mode; point size in pixels; time in seconds)
    b: vec4<f32>,
    // c = (output width, height in pixels; measurement noise; sweep speed)
    c: vec4<f32>,
    // d = (persistence in seconds; color source: 0 depth, 1 texture)
    d: vec4<f32>,
    background: vec4<f32>,
    near: vec4<f32>,
    far: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth: texture_2d<f32>;
@group(0) @binding(2) var color: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

const PI: f32 = 3.141592653589793;

fn luminance(c: vec4<f32>) -> f32 {
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

/// Image coordinate for the surface point uv. On the sphere, the longitude goes all the way
/// around the image: a non-tiling image (video, noise) would have different left and right
/// edges, hence a vertical seam. So the image is read as a triangular mirror
/// (0 → 1 → 0 over one turn): the coordinate is 0 at uv.x = 0 as at uv.x = 1, and the
/// texel density stays constant. The plane keeps the image as is.
fn image_coord(uv: vec2<f32>) -> vec2<f32> {
    if u.b.x < 0.5 {
        return uv;
    }
    return vec2<f32>(1.0 - abs(2.0 * uv.x - 1.0), uv.y);
}

/// Relative height (0 to 1) of the surface at the point uv.
fn height(uv: vec2<f32>) -> f32 {
    return luminance(textureSampleLevel(depth, smp, image_coord(uv), 0.0));
}

/// Surface point for the coordinate uv (origin at the top left of the image). The plane
/// lies on XZ, the depth follows Y; the sphere follows the latitude and longitude of uv,
/// and the luminance inflates its radius.
fn position(uv: vec2<f32>) -> vec3<f32> {
    let h = height(uv);
    let t = u.a.w;
    if u.b.x < 0.5 {
        return vec3<f32>((uv.x - 0.5) * t, h * u.a.z * t, (uv.y - 0.5) * t);
    }
    let lon = uv.x * 2.0 * PI;
    let lat = (uv.y - 0.5) * PI;
    let r = 0.5 * t * (1.0 + u.a.z * h);
    return vec3<f32>(r * cos(lat) * sin(lon), r * sin(lat), r * cos(lat) * cos(lon));
}

/// Surface normal at the point uv, by finite differences on `position`.
fn normal(uv: vec2<f32>) -> vec3<f32> {
    let cell = vec2<f32>(1.0 / max(u.a.x - 1.0, 1.0), 1.0 / max(u.a.y - 1.0, 1.0));
    let p = position(uv);
    let du = position(uv + vec2<f32>(cell.x, 0.0)) - p;
    let dv = position(uv + vec2<f32>(0.0, cell.y)) - p;
    let n = cross(dv, du);
    return select(vec3<f32>(0.0, 1.0, 0.0), normalize(n), length(n) > 0.0);
}

/// Deterministic noise in [0, 1) for a seed.
fn noise(seed: u32) -> f32 {
    var h = seed;
    h = (h ^ 61u) ^ (h >> 16u);
    h = h * 9u;
    h = h ^ (h >> 4u);
    h = h * 0x27d4eb2du;
    h = h ^ (h >> 15u);
    return f32(h) / 4294967295.0;
}

/// Corner (0 or 1 on each axis) of the six vertices of the two triangles of a cell.
fn triangle_corner(c: u32) -> vec2<u32> {
    return vec2<u32>(
        select(0u, 1u, c == 1u || c == 4u || c == 5u),
        select(0u, 1u, c == 2u || c == 3u || c == 5u),
    );
}

/// End (0 or 1 on each axis) of the eight vertices of the four edges of a cell, in pairs.
fn edge_corner(c: u32) -> vec2<u32> {
    return vec2<u32>(
        select(0u, 1u, c == 1u || c == 4u || c == 5u || c == 7u),
        select(0u, 1u, c == 3u || c == 5u || c == 6u || c == 7u),
    );
}

/// Corner (-1 or 1 on each axis) of the six vertices of a centered square, for points.
fn square_corner(c: u32) -> vec2<f32> {
    let t = triangle_corner(c);
    return vec2<f32>(f32(t.x) * 2.0 - 1.0, f32(t.y) * 2.0 - 1.0);
}
"#;

/// Complete source of a 3D shader: common header then the node body.
pub(crate) fn source(body: &str) -> String {
    format!("{HEADER}{body}")
}

/// Field of view and lens shift of the node, read as [`camera`] reads them: from the `camera` input
/// if it is connected, otherwise from the parameters. A node that reads the same camera thus
/// projects the same way (the SSAO needs it to match the depth of a Render 3D).
pub(crate) fn lens(ctx: &Context<'_>) -> (f32, [f32; 2]) {
    let p = ctx.params;
    let linked = |name: &str| ctx.channel("camera", name);
    // An aligned projector is taken as it is, outside the limits of the parameters too.
    let exact = linked(EXACT_CAMERA_CHANNEL).is_some_and(|v| v > 0.5);
    let fov = linked("fov").unwrap_or_else(|| p.float("fov"));
    let fov = if exact { fov.clamp(0.1, 175.0) } else { fov.clamp(5.0, 120.0) };
    let shift = ["shift_x", "shift_y"].map(|name| linked(name).unwrap_or_else(|| p.float(name)));
    (fov, shift)
}

/// Camera of the node: each value comes from the `camera` input (channel of the same name) if it is
/// connected, otherwise from the parameter. The automatic rotation only adds to the azimuth without a
/// `camera` input (the 3D Camera applies it itself).
pub(crate) fn camera(ctx: &Context<'_>, aspect: f32) -> Camera {
    let p = ctx.params;
    let linked = |name: &str| ctx.channel("camera", name);
    let azimuth = linked("azimuth").unwrap_or_else(|| p.float("azimuth") + p.float("rotation") * ctx.time);
    let elevation = linked("elevation").unwrap_or_else(|| p.float("elevation"));
    let distance = linked("distance").unwrap_or_else(|| p.float("distance")).max(0.1);
    let exact = linked(EXACT_CAMERA_CHANNEL).is_some_and(|v| v > 0.5);
    let (fov, [shift_x, shift_y]) = lens(ctx);
    let target = [
        linked("target_x").unwrap_or_else(|| p.float("target_x")),
        linked("target_y").unwrap_or_else(|| p.float("target_y")),
        linked("target_z").unwrap_or_else(|| p.float("target_z")),
    ];
    let roll = linked("roll").unwrap_or_else(|| p.float("roll"));
    let orbit = if exact { Camera::orbit_exact } else { Camera::orbit };
    orbit(target, distance, azimuth, elevation, fov, aspect).rolled(roll).shifted(shift_x, shift_y)
}

/// Number of columns and rows of the grid, clamped to 2..=512.
pub(crate) fn grid(ctx: &Context<'_>) -> (u32, u32) {
    let clamp_size = |v: i32| v.clamp(2, 512) as u32;
    (
        clamp_size(ctx.params.int("grid_width")),
        clamp_size(ctx.params.int("grid_height")),
    )
}

/// Uniform buffer: the matrix (columns one after the other), then the seven vec4s of [`FIELDS`].
pub(crate) fn buffer(vp: &Mat4, fields: &[[f32; 4]; FIELDS]) -> Vec<f32> {
    let mut t: Vec<f32> = vp.iter().flatten().copied().collect();
    for c in fields {
        t.extend_from_slice(c);
    }
    t
}
