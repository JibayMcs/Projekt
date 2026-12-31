//! GPU rendering of Gaussian splats (standard 3D Gaussian Splatting rasterization), used by
//! `texture.render3d` inside its scene pass.
//!
//! Per splat geometry, when the camera, the instances, the viewport, the fog, the deformers or
//! the cloud changed (otherwise the previous order is drawn again):
//! 1. a preprocessing compute pass, one thread per (instance, splat). First the deformer stack
//!    of the geometry ([`crate::deform_gpu`], packed into the buffer that also holds the
//!    instances) runs on the splat, seen as the point number `mesh vertex count + splat index`
//!    of its view-independent linear color and its opacity, exactly like the CPU bake: its
//!    center moves, its scale is multiplied by the shrink factor and its opacity by the alpha
//!    factors, all before the projection and the sort key. Then the instance matrix
//!    moves the center and transforms the covariance (`M R S S R^T M^T`, scale included), the
//!    3D covariance is projected with the Jacobian of the perspective (centers clamped to 1.3
//!    times the field of view, like the reference), dilated by 0.3 pixel (low-pass), and
//!    decomposed into its eigenvectors: the two axes of an oriented quad of 3 sigma. Splats
//!    behind the near plane, beyond the far plane, outside 1.3 times the frustum or almost
//!    transparent are culled. The color comes from the spherical harmonics (up to degree 3)
//!    evaluated along the direction from the camera to the splat, in the LOCAL space of the
//!    splat (camera position transformed by the inverse instance matrix), then converted from
//!    the display encoding to linear, then repainted by the color deformers of the stack (see
//!    the shader: a splat they clear keeps only that color, the others keep their view-dependent
//!    part shifted by the change of the degree 0 color), multiplied by the instance color, and
//!    fogged like the surfaces (exponential fog on the distance to the camera). Visible splats are compacted
//!    (atomic counter) with a sort key (the view depth, inverted so that the far ones come
//!    first) and their slot as payload;
//! 2. a GPU radix sort of the u32 keys with their u32 payload: 4 passes of 8 bits, each a
//!    per-tile histogram (256 elements per tile), an exclusive scan of the histograms (block
//!    sums, scan of the blocks, add back), and a stable scatter (rank among the equal digits of
//!    the tile from per-digit bit masks);
//! 3. an indirect draw (6 vertices per visible splat) in the scene pass, AFTER the opaque
//!    meshes: depth test against the scene depth without depth writes, gaussian falloff
//!    `exp(-r^2 / 2)` in the fragment shader (alpha clamped to 0.99, fragments under 1/255
//!    discarded) and premultiplied alpha blending, back to front. With the halo, the emission
//!    target receives `(0, 0, 0, alpha)`: splats emit nothing and hide the emission behind them.
//!
//! Outputs: splats do not write the depth buffer, so the `depth` output of `texture.render3d`
//! (and the SSAO fed by it) only holds the meshes. Several splat geometries are each sorted
//! separately and drawn one after the other in input order: two clouds that interpenetrate do
//! not blend in a correct order where they overlap.
//!
//! GPU buffers (splat data, work buffers) are cached per [`SplatCloud`] (pointer identity of
//! the `Rc`, like the mesh buffers) and freed when the cloud is no longer drawn. The deformer
//! nodes share the cloud of their input, so an animated stack never uploads the splats again:
//! only the packed stack is rewritten. Storage: 32 bytes per splat for the geometry, 3 x 32
//! bytes for the spherical harmonics (half floats), 32 + 16 bytes per drawn (instance, splat)
//! pair; every binding stays under the storage binding
//! limit of the device (128 MiB by default, about 4 million splats per geometry).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use wgpu::util::DeviceExt;

use crate::bindings::{Binding, BindingKind};
use crate::compute::ComputePipeline;
use crate::deform_gpu::{MAX_PACKED_WORDS, deform_wgsl};
use crate::geometry::Geometry;
use crate::pass_cache::SlotList;
use crate::render3d::{Camera, Mat4, Render3dPipeline, multiply};
use crate::splats::SplatCloud;

/// Elements per tile of the radix sort (one thread each).
const TILE: u32 = 256;
/// Entries per block of the scan (4 per thread).
const SCAN_BLOCK: u32 = 1024;
/// u32 words per splat in the geometry buffer.
const BASE_WORDS: usize = 8;
/// Buffers of spherical harmonics, and u32 words per splat in each.
const SH_BUFFERS: usize = 3;
const SH_WORDS: usize = 8;
/// u32 words per projected splat.
const PROJECTED_WORDS: u64 = 8;
/// Bytes per slot of the largest per-slot buffer (geometry, harmonics and projected: 32).
const BYTES_PER_SLOT: u64 = 32;
/// Binding of the preprocessing pass that holds the deformer stack, then the instances (the
/// pass already uses the 8 storage buffers that every device allows, so they share one).
const STACK_BINDING: u32 = 5;

/// f32 to IEEE half float (round to nearest even, clamped to the largest finite half).
pub(crate) fn f32_to_f16(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xff) as i32;
    let mant = x & 0x7f_ffff;
    if exp == 255 {
        return if mant != 0 { sign | 0x7e00 } else { sign | 0x7bff };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7bff;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mant | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rest = m & ((1 << shift) - 1);
        let halfway = 1 << (shift - 1);
        let r = if rest > halfway || (rest == halfway && half & 1 == 1) { half + 1 } else { half };
        return sign | r as u16;
    }
    let half = ((e as u32) << 10) | (mant >> 13);
    let rest = mant & 0x1fff;
    let r = if rest > 0x1000 || (rest == 0x1000 && half & 1 == 1) { half + 1 } else { half };
    sign | r.min(0x7bff) as u16
}

fn pack_half2(a: f32, b: f32) -> u32 {
    u32::from(f32_to_f16(a)) | (u32::from(f32_to_f16(b)) << 16)
}

/// Workgroups for `n` linear groups: (x, y) when `n` exceeds the per-dimension limit; the
/// shaders rebuild the linear index as `wid.y * nwg.x + wid.x`.
fn groups(n: u32) -> [u32; 3] {
    let n = n.max(1);
    let x = n.min(65_535);
    [x, n.div_ceil(x), 1]
}

/// Largest number of drawn (instance, splat) pairs per geometry on this device.
pub(crate) fn capacity(device: &wgpu::Device) -> u64 {
    let l = device.limits();
    l.max_storage_buffer_binding_size.min(l.max_buffer_size) / BYTES_PER_SLOT
}

// ---------------------------------------------------------------------------------------------
// Shaders

const PREPROCESS_WGSL: &str = r#"
struct Params {
    // P[0][0], P[1][1], P[2][2], P[3][2] of the projection
    proj: vec4<f32>,
    // width, height in pixels, near, far
    viewport: vec4<f32>,
    // rgb: fog color, w: density
    fog: vec4<f32>,
    // splats, instances, degree, splats * instances
    counts: vec4<u32>,
    // x: index of the first splat among the points of the geometry (its mesh vertex count),
    // y: 1 if the stack holds a color deformer, z: first word of the instances in `deformers`
    deform: vec4<u32>,
    // x, y: lens shift in NDC (twice the shift of the camera), taken away from the projection
    shift: vec4<f32>,
};
struct Instance { mv: mat4x4<f32>, color: vec4<f32>, camera: vec4<f32> };
@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var<storage, read> base: array<u32>;
@group(0) @binding(2) var<storage, read> sh0: array<u32>;
@group(0) @binding(3) var<storage, read> sh1: array<u32>;
@group(0) @binding(4) var<storage, read> sh2: array<u32>;
// Binding 5: `deformers` (declared by the deform snippet), the packed stack then the instances.
@group(0) @binding(6) var<storage, read_write> projected: array<u32>;
@group(0) @binding(7) var<storage, read_write> pairs: array<u32>;
@group(0) @binding(8) var<storage, read_write> counter: array<atomic<u32>>;

fn sh_word(s: u32, w: u32) -> u32 {
    let b = w / 8u;
    let o = s * 8u + w % 8u;
    if b == 0u { return sh0[o]; }
    if b == 1u { return sh1[o]; }
    return sh2[o];
}

// Coefficient j (0: dc) of the three channels.
fn coefficient(s: u32, j: u32) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var c = 0u; c < 3u; c = c + 1u) {
        let h = j * 3u + c;
        let pair = unpack2x16float(sh_word(s, h / 2u));
        out[c] = select(pair.x, pair.y, (h & 1u) == 1u);
    }
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let v = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045));
}

// Instance i, INSTANCE_WORDS words stored after the stack.
fn load_instance(i: u32) -> Instance {
    let at = u.deform.z + i * 24u;
    return Instance(
        mat4x4<f32>(deform_v4(at), deform_v4(at + 4u), deform_v4(at + 8u), deform_v4(at + 12u)),
        deform_v4(at + 16u),
        deform_v4(at + 20u),
    );
}

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let gid = (wid.y * nwg.x + wid.x) * 256u + lid;
    if gid >= u.counts.w { return; }
    let n = u.counts.x;
    let s = gid % n;
    let inst = load_instance(gid / n);
    let b = s * 8u;
    let raw = vec3<f32>(bitcast<f32>(base[b]), bitcast<f32>(base[b + 1u]), bitcast<f32>(base[b + 2u]));
    let raw_szo = unpack2x16float(base[b + 4u]);

    // Deformer stack, before the projection and the sort key: the splat is seen as a point of
    // its view-independent linear color and its opacity, like on the CPU.
    let dc = coefficient(s, 0u);
    let index = u.deform.x + s;
    let dc_in = srgb_to_linear(0.28209479 * dc + 0.5);
    let deformed = deform_point(index, raw, vec4<f32>(dc_in, raw_szo.y));
    let p = deformed.position;
    let sxy = unpack2x16float(base[b + 3u]) * deformed.scale;
    // Stored clamped like the opacity of a baked splat.
    let szo = vec2<f32>(raw_szo.x * deformed.scale, clamp(raw_szo.y * deformed.opacity, 0.0, 1.0));
    let qwx = unpack2x16float(base[b + 5u]);
    let qyz = unpack2x16float(base[b + 6u]);

    let t = (inst.mv * vec4<f32>(p, 1.0)).xyz;
    let depth = -t.z;
    if depth <= u.viewport.z { return; }
    let ndc = vec2<f32>(u.proj.x * t.x / depth, u.proj.y * t.y / depth) - u.shift.xy;
    if abs(ndc.x) > 1.3 || abs(ndc.y) > 1.3 { return; }
    let z = (u.proj.z * t.z + u.proj.w) / depth;
    if z > 1.0 { return; }
    let opacity = szo.y * inst.color.a;
    if opacity < 1.0 / 255.0 { return; }

    // Covariance in view space: (A R S)(A R S)^T, A the 3x3 part of view * instance.
    var q = vec4<f32>(qwx.x, qwx.y, qyz.x, qyz.y);
    q = q / max(length(q), 1e-12);
    let w = q.x; let x = q.y; let y = q.z; let zq = q.w;
    let r = mat3x3<f32>(
        vec3<f32>(1.0 - 2.0 * (y * y + zq * zq), 2.0 * (x * y + w * zq), 2.0 * (x * zq - w * y)),
        vec3<f32>(2.0 * (x * y - w * zq), 1.0 - 2.0 * (x * x + zq * zq), 2.0 * (y * zq + w * x)),
        vec3<f32>(2.0 * (x * zq + w * y), 2.0 * (y * zq - w * x), 1.0 - 2.0 * (x * x + y * y)),
    );
    let a = mat3x3<f32>(inst.mv[0].xyz, inst.mv[1].xyz, inst.mv[2].xyz);
    let rs = r * mat3x3<f32>(vec3<f32>(sxy.x, 0.0, 0.0), vec3<f32>(0.0, sxy.y, 0.0), vec3<f32>(0.0, 0.0, szo.x));
    let m = a * rs;
    let cov = m * transpose(m);

    // Jacobian of the projection, in pixels (y up like the NDC). The clamp follows the visible
    // part, which the lens shift moves away from the axis.
    let limit = 1.3 / u.proj.xy;
    let middle = u.shift.xy / u.proj.xy;
    let tx = clamp(t.x / depth, middle.x - limit.x, middle.x + limit.x) * depth;
    let ty = clamp(t.y / depth, middle.y - limit.y, middle.y + limit.y) * depth;
    let fx = u.proj.x * u.viewport.x * 0.5;
    let fy = u.proj.y * u.viewport.y * 0.5;
    let j0 = vec3<f32>(fx / depth, 0.0, fx * tx / (depth * depth));
    let j1 = vec3<f32>(0.0, fy / depth, fy * ty / (depth * depth));
    let c0 = cov * j0;
    let c1 = cov * j1;
    let ca = dot(j0, c0) + 0.3;
    let cb = dot(j0, c1);
    let cc = dot(j1, c1) + 0.3;
    let mid = 0.5 * (ca + cc);
    let rad = sqrt(max(0.25 * (ca - cc) * (ca - cc) + cb * cb, 0.0));
    let l1 = mid + rad;
    let l2 = max(mid - rad, 0.01);
    var v1 = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), cc > ca);
    if abs(cb) > 1e-12 {
        v1 = normalize(vec2<f32>(cb, l1 - ca));
    }
    let axis1 = v1 * min(sqrt(l1), 4096.0);
    let axis2 = vec2<f32>(-v1.y, v1.x) * min(sqrt(l2), 4096.0);

    // View-dependent color, direction from the camera to the splat in local space.
    let d = normalize(p - inst.camera.xyz);
    var rgb = 0.28209479 * dc;
    let degree = u.counts.z;
    if degree >= 1u {
        rgb = rgb - 0.48860251 * d.y * coefficient(s, 1u) + 0.48860251 * d.z * coefficient(s, 2u) - 0.48860251 * d.x * coefficient(s, 3u);
        if degree >= 2u {
            let xx = d.x * d.x; let yy = d.y * d.y; let zz = d.z * d.z;
            rgb = rgb + 1.09254843 * d.x * d.y * coefficient(s, 4u)
                - 1.09254843 * d.y * d.z * coefficient(s, 5u)
                + 0.31539157 * (2.0 * zz - xx - yy) * coefficient(s, 6u)
                - 1.09254843 * d.x * d.z * coefficient(s, 7u)
                + 0.54627422 * (xx - yy) * coefficient(s, 8u);
            if degree >= 3u {
                rgb = rgb - 0.59004359 * d.y * (3.0 * xx - yy) * coefficient(s, 9u)
                    + 2.89061144 * d.x * d.y * d.z * coefficient(s, 10u)
                    - 0.45704580 * d.y * (4.0 * zz - xx - yy) * coefficient(s, 11u)
                    + 0.37317633 * d.z * (2.0 * zz - 3.0 * xx - 3.0 * yy) * coefficient(s, 12u)
                    - 0.45704580 * d.x * (4.0 * zz - xx - yy) * coefficient(s, 13u)
                    + 1.44530572 * d.z * (xx - yy) * coefficient(s, 14u)
                    - 0.59004359 * d.x * (xx - 3.0 * yy) * coefficient(s, 15u);
            }
        }
    }
    var shaded = srgb_to_linear(rgb + 0.5);
    // The color deformers repaint the view-independent color, as points::recolor does on the
    // CPU: a repainted splat that they clear keeps only that color; the others keep their
    // view-dependent part and shift it by the change of the color (the bake shifts the sRGB
    // coded degree 0 term instead, the two differ by the sRGB curve).
    if u.deform.y != 0u {
        if degree == 0u || deformed.cleared != 0u {
            shaded = deformed.color.rgb;
        } else {
            shaded = shaded + (deformed.color.rgb - dc_in);
        }
    }
    var color = shaded * inst.color.rgb;
    let haze = 1.0 - exp(-u.fog.w * length(t));
    color = mix(color, u.fog.rgb, haze);

    let slot = atomicAdd(&counter[0], 1u);
    let o = slot * 8u;
    projected[o] = bitcast<u32>(ndc.x);
    projected[o + 1u] = bitcast<u32>(ndc.y);
    projected[o + 2u] = bitcast<u32>(z);
    projected[o + 3u] = pack2x16float(axis1);
    projected[o + 4u] = pack2x16float(axis2);
    projected[o + 5u] = pack2x16float(color.rg);
    projected[o + 6u] = pack2x16float(vec2<f32>(color.b, opacity));
    // Far splats first: ascending keys of the inverted depth.
    pairs[2u * slot] = 0xffffffffu - bitcast<u32>(depth);
    pairs[2u * slot + 1u] = slot;
}
"#;

/// Uniforms of the sort kernels.
const RADIX_HEADER: &str = r#"
struct Sort { tiles: u32, shift: u32, blocks: u32, entries: u32 };
@group(0) @binding(0) var<uniform> s: Sort;
"#;

const SCAN_WGSL: &str = r#"
var<workgroup> scratch: array<u32, 256>;
// Inclusive prefix sum of the 256 values of the workgroup.
fn scan256(lid: u32, v: u32) -> u32 {
    scratch[lid] = v;
    workgroupBarrier();
    for (var o = 1u; o < 256u; o = o * 2u) {
        var add = 0u;
        if lid >= o { add = scratch[lid - o]; }
        workgroupBarrier();
        scratch[lid] = scratch[lid] + add;
        workgroupBarrier();
    }
    return scratch[lid];
}
"#;

const HISTOGRAM_WGSL: &str = r#"
@group(0) @binding(1) var<storage, read> pairs: array<u32>;
@group(0) @binding(2) var<storage, read> count: array<u32>;
@group(0) @binding(3) var<storage, read_write> hist: array<u32>;
var<workgroup> bins: array<atomic<u32>, 256>;

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let tile = wid.y * nwg.x + wid.x;
    atomicStore(&bins[lid], 0u);
    workgroupBarrier();
    let i = tile * 256u + lid;
    if tile < s.tiles && i < count[0] {
        atomicAdd(&bins[(pairs[2u * i] >> s.shift) & 255u], 1u);
    }
    workgroupBarrier();
    if tile < s.tiles {
        hist[lid * s.tiles + tile] = atomicLoad(&bins[lid]);
    }
}
"#;

const REDUCE_WGSL: &str = r#"
@group(0) @binding(1) var<storage, read_write> hist: array<u32>;

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let block = wid.y * nwg.x + wid.x;
    var sum = 0u;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let e = block * 1024u + lid * 4u + k;
        if e < s.entries { sum = sum + hist[e]; }
    }
    let total = scan256(lid, sum);
    if lid == 255u && block < s.blocks {
        hist[s.entries + block] = total;
    }
}
"#;

const BLOCKS_WGSL: &str = r#"
@group(0) @binding(1) var<storage, read_write> hist: array<u32>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32) {
    let chunk = (s.blocks + 255u) / 256u;
    var sum = 0u;
    for (var k = 0u; k < chunk; k = k + 1u) {
        let b = lid * chunk + k;
        if b < s.blocks { sum = sum + hist[s.entries + b]; }
    }
    var running = scan256(lid, sum) - sum;
    for (var k = 0u; k < chunk; k = k + 1u) {
        let b = lid * chunk + k;
        if b < s.blocks {
            let v = hist[s.entries + b];
            hist[s.entries + b] = running;
            running = running + v;
        }
    }
}
"#;

const ADD_WGSL: &str = r#"
@group(0) @binding(1) var<storage, read_write> hist: array<u32>;

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let block = wid.y * nwg.x + wid.x;
    var v: array<u32, 4>;
    var sum = 0u;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let e = block * 1024u + lid * 4u + k;
        v[k] = 0u;
        if e < s.entries { v[k] = hist[e]; }
        sum = sum + v[k];
    }
    let inclusive = scan256(lid, sum);
    if block < s.blocks {
        var running = inclusive - sum + hist[s.entries + block];
        for (var k = 0u; k < 4u; k = k + 1u) {
            let e = block * 1024u + lid * 4u + k;
            if e < s.entries { hist[e] = running; }
            running = running + v[k];
        }
    }
}
"#;

const SCATTER_WGSL: &str = r#"
@group(0) @binding(1) var<storage, read> pairs_in: array<u32>;
@group(0) @binding(2) var<storage, read> count: array<u32>;
@group(0) @binding(3) var<storage, read> hist: array<u32>;
@group(0) @binding(4) var<storage, read_write> pairs_out: array<u32>;
// One bit per thread of the tile, per digit: the rank of an element among the equal digits of
// its tile is the number of set bits before its own (stable).
var<workgroup> masks: array<atomic<u32>, 2048>;

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let tile = wid.y * nwg.x + wid.x;
    for (var k = 0u; k < 8u; k = k + 1u) {
        atomicStore(&masks[lid * 8u + k], 0u);
    }
    workgroupBarrier();
    let i = tile * 256u + lid;
    let valid = tile < s.tiles && i < count[0];
    var key = 0u;
    var digit = 0u;
    if valid {
        key = pairs_in[2u * i];
        digit = (key >> s.shift) & 255u;
        atomicOr(&masks[digit * 8u + lid / 32u], 1u << (lid % 32u));
    }
    workgroupBarrier();
    if valid {
        var rank = 0u;
        for (var w = 0u; w < lid / 32u; w = w + 1u) {
            rank = rank + countOneBits(atomicLoad(&masks[digit * 8u + w]));
        }
        rank = rank + countOneBits(atomicLoad(&masks[digit * 8u + lid / 32u]) & ((1u << (lid % 32u)) - 1u));
        let dest = hist[digit * s.tiles + tile] + rank;
        pairs_out[2u * dest] = key;
        pairs_out[2u * dest + 1u] = pairs_in[2u * i + 1u];
    }
}
"#;

const ARGS_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> counter: array<u32>;

@compute @workgroup_size(1)
fn main() {
    counter[4] = counter[0] * 6u;
    counter[5] = 1u;
    counter[6] = 0u;
    counter[7] = 0u;
}
"#;

/// Drawing of the sorted splats (see the module documentation). `/*EMISSION_*/` markers are
/// replaced like those of the object shader of `texture.render3d`.
const DRAW_WGSL: &str = r#"
struct View { viewport: vec4<f32> };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> projected: array<u32>;
@group(0) @binding(2) var<storage, read> pairs: array<u32>;

struct V {
    @builtin(position) pos: vec4<f32>,
    // Position in the quad, in standard deviations.
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
};
struct Output { @location(0) color: vec4<f32>, /*EMISSION_FIELD*/ };

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> V {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vi % 6u];
    let slot = pairs[2u * (vi / 6u) + 1u];
    let o = slot * 8u;
    let center = vec3<f32>(bitcast<f32>(projected[o]), bitcast<f32>(projected[o + 1u]), bitcast<f32>(projected[o + 2u]));
    let axis1 = unpack2x16float(projected[o + 3u]);
    let axis2 = unpack2x16float(projected[o + 4u]);
    let offset = (corner.x * axis1 + corner.y * axis2) * 3.0;
    var out: V;
    out.pos = vec4<f32>(center.xy + offset * 2.0 / view.viewport.xy, center.z, 1.0);
    out.local = corner * 3.0;
    out.color = vec4<f32>(unpack2x16float(projected[o + 5u]), unpack2x16float(projected[o + 6u]));
    return out;
}

@fragment
fn fs(i: V) -> Output {
    let r2 = dot(i.local, i.local);
    let alpha = min(0.99, i.color.a * exp(-0.5 * r2));
    if r2 > 9.0 || alpha < 1.0 / 255.0 { discard; }
    var o: Output;
    o.color = vec4<f32>(i.color.rgb * alpha, alpha);
    /*EMISSION_VALUE*/
    return o;
}
"#;

/// Source of the splat drawing pipeline (with the emission target if `halo`).
pub(crate) fn draw_source(halo: bool) -> String {
    if halo {
        DRAW_WGSL
            .replace("/*EMISSION_FIELD*/", "@location(1) emission: vec4<f32>,")
            .replace("/*EMISSION_VALUE*/", "o.emission = vec4<f32>(0.0, 0.0, 0.0, alpha);")
    } else {
        DRAW_WGSL.replace("/*EMISSION_FIELD*/", "").replace("/*EMISSION_VALUE*/", "")
    }
}

/// Bindings of the drawing pipeline.
pub(crate) const DRAW_BINDINGS: [BindingKind; 3] =
    [BindingKind::Uniform, BindingKind::Storage { read_only: true }, BindingKind::Storage { read_only: true }];

// ---------------------------------------------------------------------------------------------
// Compute kernels and buffers

struct Kernels {
    preprocess: ComputePipeline,
    histogram: ComputePipeline,
    reduce: ComputePipeline,
    blocks: ComputePipeline,
    add: ComputePipeline,
    scatter: ComputePipeline,
    args: ComputePipeline,
}

impl Kernels {
    fn compile(device: &wgpu::Device) -> Result<Self, String> {
        let read = BindingKind::Storage { read_only: true };
        let write = BindingKind::Storage { read_only: false };
        let u = BindingKind::Uniform;
        let radix = |name: &str, body: &str, types: &[BindingKind]| {
            ComputePipeline::compile(device, name, &[RADIX_HEADER, SCAN_WGSL, body].concat(), "main", types)
        };
        Ok(Self {
            preprocess: ComputePipeline::compile(
                device,
                "projekt.splats.preprocess",
                &format!("{}\n{PREPROCESS_WGSL}", deform_wgsl(0, STACK_BINDING)),
                "main",
                &[u, read, read, read, read, read, write, write, write],
            )?,
            histogram: radix("projekt.splats.histogram", HISTOGRAM_WGSL, &[u, read, read, write])?,
            reduce: radix("projekt.splats.reduce", REDUCE_WGSL, &[u, write])?,
            blocks: radix("projekt.splats.blocks", BLOCKS_WGSL, &[u, write])?,
            add: radix("projekt.splats.add", ADD_WGSL, &[u, write])?,
            scatter: radix("projekt.splats.scatter", SCATTER_WGSL, &[u, read, read, read, write])?,
            args: ComputePipeline::compile(device, "projekt.splats.args", ARGS_WGSL, "main", &[write])?,
        })
    }
}

/// Splat data on the GPU.
struct Uploaded {
    count: u32,
    degree: u32,
    base: wgpu::Buffer,
    sh: [wgpu::Buffer; SH_BUFFERS],
}

fn storage(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    // A binding cannot be empty.
    let bytes = if bytes.is_empty() { &[0u8; 16][..] } else { bytes };
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytes, usage: wgpu::BufferUsages::STORAGE })
}

fn upload(device: &wgpu::Device, cloud: &SplatCloud) -> Uploaded {
    let n = cloud.len();
    let degree = cloud.sh_degree.min(3);
    let mut base = Vec::with_capacity(n * BASE_WORDS);
    for i in 0..n {
        let (p, s, q) = (cloud.positions[i], cloud.scales[i], cloud.rotations[i]);
        base.extend([
            p[0].to_bits(),
            p[1].to_bits(),
            p[2].to_bits(),
            pack_half2(s[0], s[1]),
            pack_half2(s[2], cloud.opacities[i]),
            pack_half2(q[0], q[1]),
            pack_half2(q[2], q[3]),
            0,
        ]);
    }
    // Coefficient j (0: dc) of channel c is the half number j * 3 + c of the splat.
    let k = crate::splats::rest_coefficients(degree);
    let coefficients = (k + 1) * 3;
    let buffers_used = coefficients.div_ceil(2).div_ceil(SH_WORDS);
    let mut sh: Vec<Vec<u32>> = (0..SH_BUFFERS).map(|b| if b < buffers_used { vec![0u32; n * SH_WORDS] } else { Vec::new() }).collect();
    let mut halves = [0u16; SH_BUFFERS * SH_WORDS * 2];
    for i in 0..n {
        halves.fill(0);
        let rest = cloud.rest_of(i);
        for c in 0..3 {
            halves[c] = f32_to_f16(cloud.dc[i][c]);
            for j in 0..k {
                halves[(j + 1) * 3 + c] = f32_to_f16(rest[c * k + j]);
            }
        }
        for (b, buffer) in sh.iter_mut().enumerate().take(buffers_used) {
            for w in 0..SH_WORDS {
                let h = (b * SH_WORDS + w) * 2;
                buffer[i * SH_WORDS + w] = u32::from(halves[h]) | (u32::from(halves[h + 1]) << 16);
            }
        }
    }
    Uploaded {
        count: n as u32,
        degree: u32::from(degree),
        base: storage(device, "projekt.splats.base", bytemuck::cast_slice(&base)),
        sh: std::array::from_fn(|b| storage(device, "projekt.splats.sh", bytemuck::cast_slice(&sh[b]))),
    }
}

/// Work buffers of one drawn splat geometry, for `capacity` (instance, splat) pairs.
struct Workspace {
    capacity: u32,
    tiles: u32,
    projected: wgpu::Buffer,
    pairs: [wgpu::Buffer; 2],
    hist: wgpu::Buffer,
    /// `[count, _, _, _, vertex_count, instance_count, first_vertex, first_instance]`.
    counter: wgpu::Buffer,
}

impl Workspace {
    fn new(device: &wgpu::Device, capacity: u32) -> Self {
        Self::sized(device, capacity, PROJECTED_WORDS)
    }

    /// `projected_words`: per element of the `projected` buffer (the sort alone needs none).
    fn sized(device: &wgpu::Device, capacity: u32, projected_words: u64) -> Self {
        let capacity = capacity.max(1);
        let tiles = capacity.div_ceil(TILE);
        let entries = 256 * tiles;
        let blocks = entries.div_ceil(SCAN_BLOCK);
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let s = wgpu::BufferUsages::STORAGE;
        let pairs = || buffer("projekt.splats.pairs", u64::from(capacity) * 8, s | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
        Self {
            capacity,
            tiles,
            projected: buffer("projekt.splats.projected", (u64::from(capacity) * projected_words * 4).max(16), s),
            pairs: [pairs(), pairs()],
            hist: buffer("projekt.splats.histogram", u64::from(entries + blocks) * 4, s),
            counter: buffer("projekt.splats.counter", 32, s | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC),
        }
    }

    /// Bytes of the buffers of the workspace.
    fn bytes(&self) -> u64 {
        [&self.projected, &self.pairs[0], &self.pairs[1], &self.hist, &self.counter].into_iter().map(|b| b.size()).sum()
    }

    /// Sorts the first `counter[0]` pairs of `pairs[0]` by key (result in `pairs[0]`) and writes
    /// the draw arguments.
    fn order_by_key(&self, slots: &mut SlotList, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, k: &Kernels) {
        let mut run = |pipeline: &ComputePipeline, bindings: &[Binding<'_>], groups: [u32; 3]| {
            let binding = pipeline.bind(slots, device, queue, bindings);
            pipeline.record(encoder, &binding, groups);
        };
        let entries = 256 * self.tiles;
        let blocks = entries.div_ceil(SCAN_BLOCK);
        for pass in 0..4u32 {
            let (input, output) = (&self.pairs[(pass % 2) as usize], &self.pairs[((pass + 1) % 2) as usize]);
            let uniforms = [self.tiles, pass * 8, blocks, entries];
            let u = bytemuck::cast_slice(&uniforms);
            run(
                &k.histogram,
                &[Binding::Uniform(u), Binding::Storage(input), Binding::Storage(&self.counter), Binding::Storage(&self.hist)],
                groups(self.tiles),
            );
            run(&k.reduce, &[Binding::Uniform(u), Binding::Storage(&self.hist)], groups(blocks));
            run(&k.blocks, &[Binding::Uniform(u), Binding::Storage(&self.hist)], [1, 1, 1]);
            run(&k.add, &[Binding::Uniform(u), Binding::Storage(&self.hist)], groups(blocks));
            run(
                &k.scatter,
                &[
                    Binding::Uniform(u),
                    Binding::Storage(input),
                    Binding::Storage(&self.counter),
                    Binding::Storage(&self.hist),
                    Binding::Storage(output),
                ],
                groups(self.tiles),
            );
        }
        run(&k.args, &[Binding::Storage(&self.counter)], [1, 1, 1]);
    }
}

/// The radix sort of the splats, for another GPU list (the particles): the caller writes
/// `[key, payload]` pairs and their number in the first word of [`PairSorter::counter`].
pub(crate) struct PairSorter {
    kernels: Kernels,
    work: Workspace,
}

impl PairSorter {
    pub(crate) fn new(device: &wgpu::Device, capacity: u32) -> Result<Self, String> {
        Ok(Self { kernels: Kernels::compile(device)?, work: Workspace::sized(device, capacity, 0) })
    }

    /// Grows the buffers to `capacity` pairs.
    pub(crate) fn reserve(&mut self, device: &wgpu::Device, capacity: u32) {
        if self.work.capacity < capacity {
            self.work = Workspace::sized(device, capacity, 0);
        }
    }

    pub(crate) fn pairs(&self) -> &wgpu::Buffer {
        &self.work.pairs[0]
    }

    /// `[count, _, _, _, vertex_count, instance_count, first_vertex, first_instance]`: after
    /// [`PairSorter::order`], the draw arguments (six vertices per pair) are at byte 16.
    pub(crate) fn counter(&self) -> &wgpu::Buffer {
        &self.work.counter
    }

    /// Bytes of the work buffers (see [`crate::Engine::gpu_memory`]).
    pub(crate) fn bytes(&self) -> u64 {
        self.work.bytes()
    }

    /// Sorts the pairs by ascending key and writes the draw arguments.
    pub(crate) fn order(&self, slots: &mut SlotList, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        self.work.order_by_key(slots, device, queue, encoder, &self.kernels);
    }
}

/// A drawn splat geometry: cloud data (shared by the uses of the same cloud, uploaded once
/// whatever its deformers), work buffers and the fingerprint of the last sorted view.
struct Entry {
    cloud: Rc<SplatCloud>,
    /// Rank of this use of the cloud in the frame (the same cloud may be drawn twice).
    occurrence: usize,
    uploaded: Rc<Uploaded>,
    work: Workspace,
    /// Packed deformer stack (the first [`MAX_PACKED_WORDS`] words), then the per instance
    /// transforms (`INSTANCE_WORDS` words each), written at every re-sort. The buffer grows
    /// with the instances and is reused otherwise.
    instances: wgpu::Buffer,
    instance_capacity: usize,
    sorted: Option<u64>,
    used: bool,
    /// Reused bind groups of the preprocessing and sort passes, and of the draw. Two lists:
    /// a still view draws without sorting.
    ordering_passes: SlotList,
    draw_passes: SlotList,
}

/// Words per instance in the instance buffer: the view matrix (16), the color (4) and the
/// local camera position (4).
const INSTANCE_WORDS: usize = 24;

/// Capacity (in instances) to grow the instance buffer to, if `needed` instances do not fit in
/// `current`: the larger of `needed` and twice `current`, so that growth is rare.
fn grown_instance_capacity(current: usize, needed: usize) -> Option<usize> {
    (needed > current).then(|| needed.max(current * 2))
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("projekt.splats.instances"),
        size: ((MAX_PACKED_WORDS + capacity.max(1) * INSTANCE_WORDS) * 4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// What the splats are seen through.
pub(crate) struct SplatView<'a> {
    pub camera: &'a Camera,
    pub viewport: [u32; 2],
    /// Fog color and density (see `texture.render3d`).
    pub fog: [f32; 4],
}

/// Splat renderer of a `texture.render3d` node: kernels and per-cloud caches.
#[derive(Default)]
pub(crate) struct SplatRenderer {
    kernels: Option<Rc<Kernels>>,
    entries: Vec<Entry>,
    /// Number of re-sorts since creation (to check that a still view is not sorted again).
    pub(crate) sorts: u64,
    /// Number of instance buffers created since creation (to check that they are reused).
    pub(crate) instance_allocations: u64,
    /// Number of splat clouds uploaded since creation (to check that a deformed cloud is not
    /// uploaded again every frame).
    pub(crate) uploads: u64,
}

/// Inverse of an affine matrix (columns); `None` if singular.
#[allow(clippy::needless_range_loop)]
fn affine_inverse(m: &Mat4) -> Option<Mat4> {
    let a = |r: usize, c: usize| m[c][r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    if det.abs() < 1e-20 || !det.is_finite() {
        return None;
    }
    let mut inv = [[0.0f32; 4]; 4];
    for r in 0..3 {
        for c in 0..3 {
            // Cofactor of (c, r) over the determinant.
            let (r1, r2) = ((c + 1) % 3, (c + 2) % 3);
            let (c1, c2) = ((r + 1) % 3, (r + 2) % 3);
            inv[c][r] = (a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)) / det;
        }
    }
    for r in 0..3 {
        inv[3][r] = -(0..3).map(|k| inv[k][r] * m[3][k]).sum::<f32>();
    }
    inv[3][3] = 1.0;
    Some(inv)
}

impl SplatRenderer {
    /// Starts a frame: the caches not used by its end are freed.
    pub(crate) fn begin_frame(&mut self) {
        for e in &mut self.entries {
            e.used = false;
        }
    }

    pub(crate) fn end_frame(&mut self) {
        self.entries.retain(|e| e.used);
    }

    /// Encodes the preprocessing and the sort of the splats of `g` if its view or its deformers
    /// changed. Returns the index of the entry to draw with [`SplatRenderer::draw`], `None` if
    /// nothing to draw.
    ///
    /// `g` is the raw geometry: its deformer stack ([`Geometry::deformers`]) runs in the
    /// preprocessing pass on every splat, before the projection and the sort key, so the cloud
    /// itself is uploaded once and an animated stack only rewrites the packed stack. A stack
    /// deeper than [`crate::deform_gpu::MAX_GPU_DEFORMERS`] is an error: hand its bake
    /// ([`Geometry::baked`]) instead.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        g: &Geometry,
        occurrence: usize,
        view: &SplatView<'_>,
    ) -> Result<Option<usize>, String> {
        let Some(cloud) = g.splats.as_ref().filter(|s| !s.is_empty()) else { return Ok(None) };
        if g.instances.is_empty() {
            return Ok(None);
        }
        let packed = crate::deform_gpu::pack(&g.deformers).map_err(|e| e.to_string())?;
        let has_color = g.deformers.iter().any(|d| matches!(d, crate::deform::Deformer::Color(_)));
        let total = cloud.len() as u64 * g.instances.len() as u64;
        let max = capacity(device);
        if total > max {
            return Err(projekt_i18n::t!("engine.splats.gpu_too_many", count = total, max = max));
        }
        if self.kernels.is_none() {
            self.kernels = Some(Rc::new(Kernels::compile(device)?));
        }
        let kernels = self.kernels.clone().expect("kernels compiled");
        let total = total as u32;
        let index = match self.entries.iter().position(|e| e.occurrence == occurrence && Rc::ptr_eq(&e.cloud, cloud)) {
            Some(i) => i,
            None => {
                let uploaded = match self.entries.iter().find(|e| Rc::ptr_eq(&e.cloud, cloud)) {
                    Some(e) => e.uploaded.clone(),
                    None => {
                        self.uploads += 1;
                        Rc::new(upload(device, cloud))
                    }
                };
                self.instance_allocations += 1;
                self.entries.push(Entry {
                    cloud: cloud.clone(),
                    occurrence,
                    uploaded,
                    work: Workspace::new(device, total),
                    instances: instance_buffer(device, 1),
                    instance_capacity: 1,
                    sorted: None,
                    used: false,
                    ordering_passes: SlotList::default(),
                    draw_passes: SlotList::default(),
                });
                self.entries.len() - 1
            }
        };
        let entry = &mut self.entries[index];
        entry.used = true;
        if entry.work.capacity < total {
            entry.work = Workspace::new(device, total);
            entry.sorted = None;
        }

        // Uniforms and instances; their fingerprint tells whether the order is still valid.
        let camera = view.camera;
        let projection = camera.projection();
        let view_matrix = camera.view();
        let params_f = [
            projection[0][0],
            projection[1][1],
            projection[2][2],
            projection[3][2],
            view.viewport[0] as f32,
            view.viewport[1] as f32,
            camera.near,
            camera.far,
            view.fog[0],
            view.fog[1],
            view.fog[2],
            view.fog[3],
        ];
        let mut params: Vec<u32> = params_f.iter().map(|v| v.to_bits()).collect();
        params.extend([entry.uploaded.count, g.instances.len() as u32, entry.uploaded.degree, total]);
        params.extend([g.vertex_count() as u32, u32::from(has_color), MAX_PACKED_WORDS as u32, 0]);
        params.extend([projection[2][0].to_bits(), projection[2][1].to_bits(), 0, 0]);
        let mut instances: Vec<f32> = Vec::with_capacity(g.instances.len() * INSTANCE_WORDS);
        for inst in g.instances.iter() {
            let mv = multiply(&view_matrix, &inst.matrix);
            instances.extend(mv.iter().flatten());
            instances.extend(inst.color);
            let local = match affine_inverse(&inst.matrix) {
                Some(inv) => crate::geometry::transform_point(&inv, camera.position),
                None => [0.0, 0.0, 1e9],
            };
            instances.extend([local[0], local[1], local[2], 1.0]);
        }
        let mut h = DefaultHasher::new();
        params.hash(&mut h);
        packed.hash(&mut h);
        instances.iter().for_each(|v| v.to_bits().hash(&mut h));
        let fingerprint = h.finish();
        if entry.sorted == Some(fingerprint) {
            return Ok(Some(index));
        }
        entry.sorted = Some(fingerprint);
        self.sorts += 1;

        if let Some(capacity) = grown_instance_capacity(entry.instance_capacity, g.instances.len()) {
            entry.instances = instance_buffer(device, capacity);
            entry.instance_capacity = capacity;
            self.instance_allocations += 1;
        }
        queue.write_buffer(&entry.instances, 0, bytemuck::cast_slice(&packed));
        queue.write_buffer(&entry.instances, (MAX_PACKED_WORDS * 4) as u64, bytemuck::cast_slice(&instances));
        let work = &entry.work;
        let up = &entry.uploaded;
        encoder.clear_buffer(&work.counter, 0, None);
        entry.ordering_passes.restart();
        let binding = kernels.preprocess.bind(
            &mut entry.ordering_passes,
            device,
            queue,
            &[
                Binding::Uniform(bytemuck::cast_slice(&params)),
                Binding::Storage(&up.base),
                Binding::Storage(&up.sh[0]),
                Binding::Storage(&up.sh[1]),
                Binding::Storage(&up.sh[2]),
                Binding::Storage(&entry.instances),
                Binding::Storage(&work.projected),
                Binding::Storage(&work.pairs[0]),
                Binding::Storage(&work.counter),
            ],
        );
        kernels.preprocess.record(encoder, &binding, groups(total.div_ceil(256)));
        work.order_by_key(&mut entry.ordering_passes, device, queue, encoder, &kernels);
        Ok(Some(index))
    }

    /// Draws a prepared entry into the open scene pass with the splat pipeline (see
    /// [`draw_source`] and [`DRAW_BINDINGS`]).
    pub(crate) fn draw(
        &mut self,
        index: usize,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &Render3dPipeline,
        viewport: [u32; 2],
    ) {
        let e = &mut self.entries[index];
        let uniforms = [viewport[0] as f32, viewport[1] as f32, 0.0, 0.0];
        e.draw_passes.restart();
        let binding = pipeline.bind(
            &mut e.draw_passes,
            device,
            queue,
            &[Binding::Uniform(bytemuck::cast_slice(&uniforms)), Binding::Storage(&e.work.projected), Binding::Storage(&e.work.pairs[0])],
        );
        pipeline.draw_indirect_bound(pass, &binding, &e.work.counter, 16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::engine;

    #[test]
    fn splat_half_floats_round_trip() {
        for v in [0.0f32, 1.0, -2.5, 0.1, 65504.0, 1e-5, -3e-7, 0.333_333] {
            let back = crate::f16_to_f32(f32_to_f16(v));
            assert!((back - v).abs() <= v.abs() * 1e-3 + 6e-8, "{v} -> {back}");
        }
        assert_eq!(crate::f16_to_f32(f32_to_f16(1e9)), 65504.0, "clamped to the largest half");
    }

    #[test]
    fn splat_instance_buffer_grows_by_steps_and_is_reused() {
        assert_eq!(grown_instance_capacity(4, 3), None, "fits: reused");
        assert_eq!(grown_instance_capacity(4, 4), None, "fits exactly: reused");
        assert_eq!(grown_instance_capacity(4, 5), Some(8), "doubled");
        assert_eq!(grown_instance_capacity(4, 100), Some(100), "needed size when larger");
        assert_eq!(grown_instance_capacity(0, 1), Some(1));
    }

    /// Re-sorts for a moving camera reuse the instance buffer: no allocation after the first view.
    #[test]
    fn splat_instance_buffer_is_reused_across_re_sorts() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let mut cloud = crate::splats::SplatCloud::new(0);
        for i in 0..50 {
            cloud.push([i as f32 * 0.1, 0.0, 0.0], [0.05; 3], [1.0, 0.0, 0.0, 0.0], 1.0, [0.5; 3], &[]);
        }
        let mut g = crate::geometry::Geometry::from_splats(cloud);
        g.instances = vec![crate::geometry::Instance::identity(); 3].into();
        let mut renderer = SplatRenderer::default();
        let prepare_at = |renderer: &mut SplatRenderer, azimuth: f32| {
            let camera = crate::render3d::Camera::orbit([0.0; 3], 5.0, azimuth, 10.0, 45.0, 16.0 / 9.0);
            let view = SplatView { camera: &camera, viewport: [64, 36], fog: [0.0; 4] };
            renderer.begin_frame();
            let mut enc = device.create_command_encoder(&Default::default());
            let index = renderer.prepare(device, queue, &mut enc, &g, 0, &view).expect("prepare");
            queue.submit(Some(enc.finish()));
            renderer.end_frame();
            index
        };
        assert!(prepare_at(&mut renderer, 0.0).is_some());
        let allocations = renderer.instance_allocations;
        let sorts = renderer.sorts;
        for azimuth in [5.0, 10.0, 15.0] {
            assert!(prepare_at(&mut renderer, azimuth).is_some());
        }
        assert_eq!(renderer.sorts, sorts + 3, "each moved view is sorted again");
        assert_eq!(renderer.instance_allocations, allocations, "the instance buffer is reused");
    }

    #[test]
    fn splat_affine_inverse_undoes_the_matrix() {
        let m = crate::geometry::trs_matrix([1.0, -2.0, 3.0], [10.0, 20.0, 30.0], [2.0, 0.5, 1.5]);
        let inv = affine_inverse(&m).unwrap();
        let p = crate::geometry::transform_point(&inv, crate::geometry::transform_point(&m, [0.3, 0.7, -1.1]));
        assert!((p[0] - 0.3).abs() < 1e-4 && (p[1] - 0.7).abs() < 1e-4 && (p[2] + 1.1).abs() < 1e-4, "{p:?}");
        assert!(affine_inverse(&crate::geometry::scale([0.0, 1.0, 1.0])).is_none());
    }

    /// The radix sort orders random keys with their payload, stably, for counts that are not
    /// multiples of the tile and with a capacity larger than the count.
    #[test]
    fn splat_radix_ordering_keeps_keys_with_their_payload() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let kernels = Kernels::compile(device).expect("kernels");
        for (count, capacity) in [(1u32, 1u32), (1000, 1500), (70_001, 70_001)] {
            let work = Workspace::new(device, capacity);
            let mut seed = 12345u32 ^ count;
            let mut pairs = Vec::with_capacity(count as usize * 2);
            for i in 0..count {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                // Few distinct high bits: many equal keys, to check the stability.
                pairs.extend([seed & 0xff00_0fff, i]);
            }
            queue.write_buffer(&work.pairs[0], 0, bytemuck::cast_slice(&pairs));
            queue.write_buffer(&work.counter, 0, bytemuck::cast_slice(&[count, 0, 0, 0, 0, 0, 0, 0]));
            let mut enc = device.create_command_encoder(&Default::default());
            work.order_by_key(&mut SlotList::default(), device, queue, &mut enc, &kernels);
            let size = u64::from(count) * 8;
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size + 32,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_buffer_to_buffer(&work.pairs[0], 0, &readback, 0, size);
            enc.copy_buffer_to_buffer(&work.counter, 0, &readback, size, 32);
            queue.submit(Some(enc.finish()));
            readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let data = readback.slice(..).get_mapped_range().unwrap();
            let words: &[u32] = bytemuck::cast_slice(&data);
            let mut expected: Vec<(u32, u32)> = pairs.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
            expected.sort_by_key(|p| p.0); // stable
            let got: Vec<(u32, u32)> = words[..count as usize * 2].as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
            assert!(got == expected, "count {count}: first differences {:?}", got.iter().zip(&expected).find(|(a, b)| a != b));
            assert_eq!(&words[count as usize * 2 + 4..][..2], &[count * 6, 1], "draw arguments");
        }
    }
}
