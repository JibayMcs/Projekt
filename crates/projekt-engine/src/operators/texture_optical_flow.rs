//! `texture.optical_flow`: motion between the current and the previous image of the input,
//! estimated in compute shaders by a pyramidal Lucas-Kanade (Bouguet's coarse-to-fine scheme).
//!
//! Passes of one evaluation:
//! 1. `level0`: luminance of the input averaged over blocks of 2 or 4 pixels (working
//!    resolution 1/2 or 1/4). The same pass compares it with the previous frame and raises a
//!    flag when anything changed (a repeated frame: video at 30 fps shown at 60 or 144 fps).
//! 2. `reduce`: the luminance pyramid, each level halving the previous one.
//! 3. `track`: Lucas-Kanade from the coarsest level to level 0. Each level starts from the
//!    doubled vector of the coarser one (3 x 3 median: an isolated wrong vector does not
//!    spread) and iterates `iterations` times over a window of `window` pixels of radius, read
//!    from a tile in workgroup memory; a window without texture (small eigenvalue of the
//!    structure tensor) keeps the starting vector.
//! 4. `update_state`: one thread keeps the time since the last changed frame and the interval
//!    between the last two distinct frames (GPU buffer, never read back by the CPU).
//! 5. `temporal`: velocity (3 x 3 median of level 0, input pixels per second from the interval)
//!    blended with the previous one, `exp(-dt / smoothing)` (not on the first measurement after
//!    a reset: the smoothing never starts from zero). A repeated frame holds the previous velocity for
//!    [`HOLD`] seconds, then lets it decay: a paused video ends with no motion, while a video
//!    slower than the display never flickers to zero. Everything above depends on time only
//!    through `dt` and the measured interval, never on the number of evaluations.
//! 6. `encode` (output resolution) writes `flow`, `preview` writes the color visualization, and
//!    `reduce_motion` / `merge_motion` average the velocity for the channels (read back
//!    asynchronously, one or two frames late, as `texture.to_channels`).
//!
//! The noise threshold (`threshold`, input pixels per frame at 60 fps) fades out the slow
//! vectors (smoothstep between the threshold and twice the threshold: no bias above).
//!
//! Formats of `flow` (Rgba16Float advised; RGBA8 clamps to [0, 1]), with `d` the displacement in
//! input pixels such that `current(p) ~ previous(p - d)` (positive towards the right and down)
//! and `W x H` the input size:
//! - `encoding` 0, RG map of `texture.displace` (mode "RG channels", direction 0):
//!   `rg = 0.5 + 0.5 * d / H`. With an intensity of 1, `texture.displace` moves the previous
//!   frame onto the current one (`displace(p) = input(p - (rg - 0.5) * 2 * intensity * H)`).
//! - `encoding` 1, `motion` input of `texture.datamosh`: datamosh reads its motion input as
//!   video pixels of a grid of 8-pixel cells (`uv shift = m / (8 * flow width)`), so
//!   `rg = 8 * d * (flow size) / (input size)`; with intensity and amplification at 1 the moshed
//!   frame follows the motion exactly.
//! - `encoding` 2, uv units: `rg = d / (W, H)`.
//! B = 0, A = 1. `rate` 0 gives the displacement between the last two distinct source frames,
//! `rate` 1 the displacement per frame at 60 fps (independent of the frame rate of the source).
//!
//! A new input size or pyramid setting restarts the estimation (zero motion on that frame).
//!
//! Channels: `motion` = mean speed, `motion_x` / `motion_y` = mean velocity, in image heights per
//! second (y positive downwards). `preview` is at the working resolution, RGBA8: hue = direction,
//! brightness = speed (`preview_range` at full brightness).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use projekt_graph::TextureFormat;

use crate::bindings::{Binding, BindingKind};
use crate::gpu_state::GpuState;
use crate::{Context, NodeTexture, OpResult, Operator, Params, operator};

/// Format of the luminance pyramids and of the vector fields.
const FIELD_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Seconds during which a repeated frame keeps the previous velocity.
const HOLD: f32 = 0.25;
/// Workgroups of the first reduction pass (and threads of the second one).
const GROUPS: u32 = 64;
/// Staging buffers in flight for the channels.
const RING: usize = 3;
/// Bytes of the channel result: one `vec4<f32>`.
const RESULT_SIZE: u64 = 16;
/// Smallest side of a pyramid level.
const MIN_SIDE: u32 = 8;

/// State buffer (4 x u32): [0] change flag (atomic), [1] seconds since the last change,
/// [2] interval between the last two distinct frames (0 before the first one), [3] 1 if this
/// frame changed, 2 if it is also the first measurement since a reset.
const STATE_ACCESS: &str = r#"
fn idle_time() -> f32 {
    return bitcast<f32>(state[1]);
}

fn frame_interval() -> f32 {
    let i = bitcast<f32>(state[2]);
    if (i > 0.0) {
        return i;
    }
    return 1.0 / 60.0;
}

fn changed_now() -> bool {
    return state[3] != 0u;
}

fn first_measurement() -> bool {
    return state[3] == 2u;
}

// Fades out the vectors slower than the threshold `t` (same unit as `v`).
fn denoise(v: vec2<f32>, t: f32) -> vec2<f32> {
    if (t <= 0.0) {
        return v;
    }
    return v * smoothstep(t, 2.0 * t, length(v));
}
"#;

/// Component-wise median of 9 vectors (exchange network): removes isolated wrong vectors.
const MEDIAN: &str = r#"
fn sort2(p: ptr<function, array<vec2<f32>, 9>>, a: i32, b: i32) {
    let x = (*p)[a];
    let y = (*p)[b];
    (*p)[a] = min(x, y);
    (*p)[b] = max(x, y);
}

fn median9(v: array<vec2<f32>, 9>) -> vec2<f32> {
    var p = v;
    sort2(&p, 1, 2); sort2(&p, 4, 5); sort2(&p, 7, 8);
    sort2(&p, 0, 1); sort2(&p, 3, 4); sort2(&p, 6, 7);
    sort2(&p, 1, 2); sort2(&p, 4, 5); sort2(&p, 7, 8);
    sort2(&p, 0, 3); sort2(&p, 5, 8); sort2(&p, 4, 7);
    sort2(&p, 3, 6); sort2(&p, 1, 4); sort2(&p, 2, 5);
    sort2(&p, 4, 7); sort2(&p, 4, 2); sort2(&p, 6, 4);
    sort2(&p, 4, 2);
    return p[4];
}
"#;

/// Level 0: luminance averaged over `u.x` x `u.x` blocks, change flag against the previous frame.
const LEVEL0: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var previous: texture_2d<f32>;
@group(0) @binding(3) var dest: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var<storage, read_write> state: array<atomic<u32>, 4>;

@compute @workgroup_size(8, 8)
fn level0(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let k = i32(u.x);
    let dim = vec2<i32>(textureDimensions(source)) - vec2<i32>(1);
    let origin = vec2<i32>(id.xy) * k;
    var sum = 0.0;
    for (var j = 0; j < k; j++) {
        for (var i = 0; i < k; i++) {
            let c = textureLoad(source, clamp(origin + vec2<i32>(i, j), vec2<i32>(0), dim), 0);
            sum += dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        }
    }
    let l = sum / f32(k * k);
    // The previous value went through the 16-bit float storage: tolerance of its rounding.
    let before = textureLoad(previous, vec2<i32>(id.xy), 0).x;
    if (abs(l - before) > max(abs(l), 1.0) * 0.001) {
        atomicStore(&state[0], 1u);
    }
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(l, l, l, 1.0));
}
"#;

/// Pyramid level: average of 2 x 2 texels of the finer level.
const REDUCE: &str = r#"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn reduce(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let dim = vec2<i32>(textureDimensions(source)) - vec2<i32>(1);
    let o = vec2<i32>(id.xy) * 2;
    var sum = 0.0;
    for (var j = 0; j < 2; j++) {
        for (var i = 0; i < 2; i++) {
            sum += textureLoad(source, clamp(o + vec2<i32>(i, j), vec2<i32>(0), dim), 0).x;
        }
    }
    let l = sum * 0.25;
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(l, l, l, 1.0));
}
"#;

/// Lucas-Kanade on one level. Finds `v` such that `current(x) ~ previous(x + v)` (level pixels).
/// u = (window radius, iterations, 1 if a coarser level gives the starting vector, 0).
/// Measured costs and budgets: see the `cost_in_*` tests below.
const TRACK: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var current: texture_2d<f32>;
@group(0) @binding(2) var previous: texture_2d<f32>;
@group(0) @binding(3) var guess: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;
@group(0) @binding(5) var dest: texture_storage_2d<rgba16float, write>;

fn luma(p: vec2<i32>, dim: vec2<i32>) -> f32 {
    return textureLoad(current, clamp(p, vec2<i32>(0), dim - vec2<i32>(1)), 0).x;
}

// Luminance of the current frame around the 8 x 8 block of the workgroup, with a margin of
// 4 texels (window radius 3 + 1 for the gradient): loaded once, read by the whole window.
var<workgroup> tile: array<f32, 256>;

fn at(q: vec2<i32>, origin: vec2<i32>) -> f32 {
    let t = q - origin;
    return tile[t.y * 16 + t.x];
}

// Starting vector: median of the 3 x 3 coarser texels around the parent one, doubled.
fn coarse_guess(p: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(textureDimensions(guess)) - vec2<i32>(1);
    let c = p / 2;
    var v: array<vec2<f32>, 9>;
    var n = 0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            v[n] = textureLoad(guess, clamp(c + vec2<i32>(i, j), vec2<i32>(0), last), 0).xy;
            n++;
        }
    }
    return median9(v) * 2.0;
}

@compute @workgroup_size(8, 8)
fn track(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
    @builtin(workgroup_id) wg: vec3<u32>,
) {
    let dim = vec2<i32>(textureDimensions(current));
    let origin = vec2<i32>(wg.xy) * 8 - vec2<i32>(4);
    for (var k = li; k < 256u; k += 64u) {
        tile[k] = luma(origin + vec2<i32>(i32(k % 16u), i32(k / 16u)), dim);
    }
    workgroupBarrier();
    if (i32(id.x) >= dim.x || i32(id.y) >= dim.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let inv = 1.0 / vec2<f32>(dim);
    var v = vec2<f32>(0.0);
    if (u.z > 0.5) {
        v = coarse_guess(p);
    }
    let r = i32(u.x);
    // Structure tensor of the window (gradient of the current frame).
    var gxx = 0.0;
    var gxy = 0.0;
    var gyy = 0.0;
    var n = 0;
    for (var j = -r; j <= r; j++) {
        for (var i = -r; i <= r; i++) {
            let q = p + vec2<i32>(i, j);
            let ix = 0.5 * (at(q + vec2<i32>(1, 0), origin) - at(q - vec2<i32>(1, 0), origin));
            let iy = 0.5 * (at(q + vec2<i32>(0, 1), origin) - at(q - vec2<i32>(0, 1), origin));
            n++;
            gxx += ix * ix;
            gxy += ix * iy;
            gyy += iy * iy;
        }
    }
    let det = gxx * gyy - gxy * gxy;
    let tr = gxx + gyy;
    let min_eigen = 0.5 * (tr - sqrt(max(tr * tr - 4.0 * det, 0.0)));
    // A window without texture (flat, or a single edge) keeps the vector of the coarser level.
    if (min_eigen > 2.0e-5 * f32(n) && det > 0.0) {
        let iterations = i32(u.y);
        for (var k = 0; k < iterations; k++) {
            var bx = 0.0;
            var by = 0.0;
            for (var j = -r; j <= r; j++) {
                for (var i = -r; i <= r; i++) {
                    let q = p + vec2<i32>(i, j);
                    let ix = 0.5 * (at(q + vec2<i32>(1, 0), origin) - at(q - vec2<i32>(1, 0), origin));
                    let iy = 0.5 * (at(q + vec2<i32>(0, 1), origin) - at(q - vec2<i32>(0, 1), origin));
                    let uv = (vec2<f32>(q) + 0.5 + v) * inv;
                    let diff = at(q, origin) - textureSampleLevel(previous, smp, uv, 0.0).x;
                    bx += diff * ix;
                    by += diff * iy;
                }
            }
            var eta = vec2<f32>(gyy * bx - gxy * by, gxx * by - gxy * bx) / det;
            // At most 2 level pixels per iteration: a wrong linearization cannot run away.
            let eta_len = length(eta);
            if (eta_len > 2.0) {
                eta *= 2.0 / eta_len;
            }
            v += eta;
            if (eta_len < 0.01) {
                break;
            }
        }
    }
    let limit = 0.5 * f32(max(dim.x, dim.y));
    if (!(abs(v.x) <= limit && abs(v.y) <= limit)) {
        v = vec2<f32>(0.0);
    }
    textureStore(dest, p, vec4<f32>(v, min_eigen, 1.0));
}
"#;

/// One thread: time since the last changed frame and interval between distinct frames.
/// u = (dt, 1 to reset, 0, 0).
const UPDATE_STATE: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var<storage, read_write> state: array<u32, 4>;

@compute @workgroup_size(1)
fn update_state() {
    if (u.y > 0.5) {
        state[1] = bitcast<u32>(0.0);
        state[2] = bitcast<u32>(0.0);
        state[3] = 0u;
        return;
    }
    let idle = bitcast<f32>(state[1]);
    if (state[0] != 0u) {
        // No interval yet: first measurement since the reset (taken without smoothing).
        let first = bitcast<f32>(state[2]) <= 0.0;
        let interval = idle + u.x;
        if (interval > 0.0) {
            state[2] = bitcast<u32>(clamp(interval, 1.0 / 480.0, 0.5));
        } else if (first) {
            state[2] = bitcast<u32>(1.0 / 60.0);
        }
        state[1] = bitcast<u32>(0.0);
        state[3] = select(1u, 2u, first);
    } else {
        state[1] = bitcast<u32>(min(idle + u.x, 3600.0));
        state[3] = 0u;
    }
}
"#;

/// Temporal smoothing at level 0, in input pixels per second.
/// u = (previous weight, 1 to reset, input pixels per level-0 pixel, decay of a held vector).
const TEMPORAL: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var raw: texture_2d<f32>;
@group(0) @binding(2) var before: texture_2d<f32>;
@group(0) @binding(3) var<storage, read> state: array<u32, 4>;
@group(0) @binding(4) var dest: texture_storage_2d<rgba16float, write>;

// Tracked vector at level 0, median of the 3 x 3 neighborhood.
fn raw_median(p: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(textureDimensions(raw)) - vec2<i32>(1);
    var v: array<vec2<f32>, 9>;
    var n = 0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            v[n] = textureLoad(raw, clamp(p + vec2<i32>(i, j), vec2<i32>(0), last), 0).xy;
            n++;
        }
    }
    return median9(v);
}

@compute @workgroup_size(8, 8)
fn temporal(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let previous = textureLoad(before, p, 0).xy;
    var out = vec2<f32>(0.0);
    if (u.y < 0.5) {
        if (changed_now()) {
            // Tracked vector: current(x) ~ previous(x + v), so the motion is -v.
            let velocity = -raw_median(p) * u.z / frame_interval();
            out = select(mix(velocity, previous, u.x), velocity, first_measurement());
        } else if (idle_time() < HOLD) {
            out = previous;
        } else {
            out = previous * u.w;
        }
    }
    out = clamp(out, vec2<f32>(-60000.0), vec2<f32>(60000.0));
    textureStore(dest, p, vec4<f32>(out, 0.0, 1.0));
}
"#;

/// `flow` output. u.a = (encoding, rate, threshold in px/s, 0); u.b = (input width, height, 0, 0).
const ENCODE: &str = r#"
struct EncodeUniforms {
    a: vec4<f32>,
    b: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: EncodeUniforms;
@group(0) @binding(1) var velocity: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
@group(0) @binding(3) var<storage, read> state: array<u32, 4>;
@group(0) @binding(4) var dest: texture_storage_2d<FORMAT, write>;

@compute @workgroup_size(8, 8)
fn encode(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(g);
    let vel = denoise(textureSampleLevel(velocity, smp, uv, 0.0).xy, u.a.z);
    var d = vel / 60.0;
    if (u.a.y < 0.5) {
        d = vel * frame_interval();
    }
    let size = u.b.xy;
    let mode = i32(round(u.a.x));
    var rg = d / size;
    if (mode == 0) {
        rg = vec2<f32>(0.5) + 0.5 * d / size.y;
    } else if (mode == 1) {
        rg = d * 8.0 * vec2<f32>(g) / size;
    }
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(rg, 0.0, 1.0));
}
"#;

/// `preview` output. u = (threshold in px/s, speed at full brightness in px/s, 0, 0).
const PREVIEW: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var velocity: texture_2d<f32>;
@group(0) @binding(2) var dest: texture_storage_2d<rgba8unorm, write>;

fn hue(h: f32) -> vec3<f32> {
    let k = vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0);
    return clamp(abs(fract(vec3<f32>(h) + k) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(8, 8)
fn preview(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    var v = textureLoad(velocity, vec2<i32>(id.xy), 0).xy;
    if (u.x > 0.0) {
        v *= smoothstep(u.x, 2.0 * u.x, length(v));
    }
    let speed = clamp(length(v) / max(u.y, 1.0e-6), 0.0, 1.0);
    let angle = atan2(v.y, v.x) / 6.28318530718 + 0.5;
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(hue(angle) * speed, 1.0));
}
"#;

/// Channels, first pass: [`GROUPS`] partial sums of (vx, vy, speed) over level 0.
/// u = (threshold in px/s, 0, 0, 0).
const REDUCE_MOTION: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var velocity: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> partial: array<vec4<f32>>;

var<workgroup> sums: array<vec3<f32>, 256>;

@compute @workgroup_size(256)
fn reduce_motion(@builtin(local_invocation_index) li: u32, @builtin(workgroup_id) wg: vec3<u32>) {
    let size = textureDimensions(velocity);
    let count = size.x * size.y;
    var sum = vec3<f32>(0.0);
    var i = wg.x * 256u + li;
    while (i < count) {
        var v = textureLoad(velocity, vec2<i32>(vec2<u32>(i % size.x, i / size.x)), 0).xy;
        if (u.x > 0.0) {
            v *= smoothstep(u.x, 2.0 * u.x, length(v));
        }
        sum += vec3<f32>(v, length(v));
        i += 256u * 64u;
    }
    sums[li] = sum;
    workgroupBarrier();
    for (var s = 128u; s > 0u; s = s >> 1u) {
        if (li < s) {
            sums[li] += sums[li + s];
        }
        workgroupBarrier();
    }
    if (li == 0u) {
        partial[wg.x] = vec4<f32>(sums[0], 0.0);
    }
}
"#;

/// Channels, second pass: mean in image heights per second. u = (pixel count, input height, 0, 0).
const MERGE_MOTION: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var<storage, read_write> partial: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> result: array<vec4<f32>>;

var<workgroup> sums: array<vec3<f32>, 64>;

@compute @workgroup_size(64)
fn merge_motion(@builtin(local_invocation_index) li: u32) {
    sums[li] = partial[li].xyz;
    workgroupBarrier();
    for (var s = 32u; s > 0u; s = s >> 1u) {
        if (li < s) {
            sums[li] += sums[li + s];
        }
        workgroupBarrier();
    }
    if (li == 0u) {
        result[0] = vec4<f32>(sums[0] / (max(u.x, 1.0) * max(u.y, 1.0)), 0.0);
    }
}
"#;

/// Names of the published channels, in the order of the GPU result (x, y, speed).
const CHANNELS: [&str; 3] = ["motion_x", "motion_y", "motion"];

/// Textures that depend on the input size and on the settings of the pyramid.
struct Work {
    /// (input width, input height, working factor, levels).
    key: (u32, u32, u32, usize),
    /// Luminance pyramids of two frames, alternately current and previous.
    pyramids: [Vec<NodeTexture>; 2],
    /// Tracked vector of each level (level pixels).
    tracks: Vec<NodeTexture>,
    preview: NodeTexture,
}

impl Work {
    fn new(device: &wgpu::Device, key: (u32, u32, u32, usize)) -> Self {
        let (w, h, factor, levels) = key;
        let sizes = level_sizes(w, h, factor, levels);
        let set = |label: &str| -> Vec<NodeTexture> {
            sizes.iter().map(|&(lw, lh)| crate::create_texture(device, lw, lh, FIELD_FORMAT, label)).collect()
        };
        let (w0, h0) = sizes[0];
        Self {
            key,
            pyramids: [set("optical_flow.pyramid"), set("optical_flow.pyramid")],
            tracks: set("optical_flow.track"),
            preview: crate::create_texture(device, w0, h0, TextureFormat::Rgba8, "optical_flow.preview"),
        }
    }
}

/// Sizes of the pyramid levels: level 0 at 1/`factor` of the input, then halved, at most
/// `levels` levels and none smaller than [`MIN_SIDE`] (level 0 always exists).
fn level_sizes(w: u32, h: u32, factor: u32, levels: usize) -> Vec<(u32, u32)> {
    let mut sizes = vec![(w.div_ceil(factor).max(1), h.div_ceil(factor).max(1))];
    while sizes.len() < levels {
        let (lw, lh) = *sizes.last().expect("level 0");
        let next = (lw.div_ceil(2), lh.div_ceil(2));
        if next.0.min(next.1) < MIN_SIDE {
            break;
        }
        sizes.push(next);
    }
    sizes
}

enum Slot {
    Free,
    /// Copy encoded during the current evaluation, not yet submitted.
    Encoded(u64),
    /// Mapping requested; the flag becomes 1 (ready) or 2 (failed).
    Mapping(u64, Arc<AtomicU8>),
}

/// Buffers of the channel reduction and their asynchronous readback.
struct Readback {
    partial: wgpu::Buffer,
    result: wgpu::Buffer,
    staging: Vec<wgpu::Buffer>,
    slots: Vec<Slot>,
}

impl Readback {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        Self {
            partial: buffer("optical_flow.partial", u64::from(GROUPS) * 16, wgpu::BufferUsages::STORAGE),
            result: buffer(
                "optical_flow.result",
                RESULT_SIZE,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            ),
            staging: (0..RING)
                .map(|_| {
                    buffer(
                        "optical_flow.staging",
                        RESULT_SIZE,
                        wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    )
                })
                .collect(),
            slots: (0..RING).map(|_| Slot::Free).collect(),
        }
    }
}

#[derive(Default)]
struct OpticalFlow {
    /// "state" buffer and "velocity" history (smoothed velocity at level 0).
    state: GpuState,
    work: Option<Work>,
    /// Index of the pyramid that receives the current frame.
    current: usize,
    readback: Option<Readback>,
    /// Number of the last copy encoded.
    sequence: u64,
    /// Most recent channel values read back: sequence number and (x, y, speed).
    latest: Option<(u64, [f32; 3])>,
    /// Output texture of the last evaluation (see the end of `evaluate`).
    output: Option<wgpu::Texture>,
}

impl OpticalFlow {
    /// Requests the mapping of the copies submitted since the last evaluation, then collects
    /// the finished ones.
    fn collect(&mut self, device: &wgpu::Device) {
        let Some(rb) = self.readback.as_mut() else { return };
        for (slot, buffer) in rb.slots.iter_mut().zip(&rb.staging) {
            if let Slot::Encoded(n) = *slot {
                let flag = Arc::new(AtomicU8::new(0));
                let done = flag.clone();
                buffer
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |r| done.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
                *slot = Slot::Mapping(n, flag);
            }
        }
        let _ = device.poll(wgpu::PollType::Poll);
        for (slot, buffer) in rb.slots.iter_mut().zip(&rb.staging) {
            let Slot::Mapping(n, flag) = &*slot else { continue };
            match flag.load(Ordering::Acquire) {
                0 => {}
                status => {
                    if status == 1 {
                        let data: Option<[f32; 4]> =
                            buffer.slice(..).get_mapped_range().ok().map(|view| bytemuck::pod_read_unaligned(&view));
                        buffer.unmap();
                        if let (Some(data), true) = (data, self.latest.is_none_or(|(old, _)| *n > old)) {
                            self.latest = Some((*n, [data[0], data[1], data[2]]));
                        }
                    }
                    *slot = Slot::Free;
                }
            }
        }
    }

    fn channels(&self) -> Vec<(String, f32)> {
        let values = self.latest.map_or([0.0; 3], |(_, v)| v);
        CHANNELS.iter().zip(values).map(|(n, v)| (n.to_string(), if v.is_finite() { v } else { 0.0 })).collect()
    }
}

/// Settings read from the parameters.
struct Settings {
    factor: u32,
    levels: usize,
    window: f32,
    iterations: f32,
    smoothing: f32,
    /// Noise threshold, input pixels per second.
    threshold: f32,
    encoding: f32,
    rate: f32,
    /// Speed at full brightness of the preview, input pixels per second.
    preview_range: f32,
}

impl Settings {
    fn read(p: &Params<'_>) -> Self {
        Self {
            factor: if p.int("working_resolution") == 0 { 2 } else { 4 },
            levels: p.int("levels").clamp(1, 6) as usize,
            window: p.int("window").clamp(1, 3) as f32,
            iterations: p.int("iterations").clamp(1, 8) as f32,
            smoothing: p.float("smoothing").max(0.0),
            threshold: p.float("threshold").max(0.0) * 60.0,
            encoding: p.int("encoding").clamp(0, 2) as f32,
            rate: p.int("rate").clamp(0, 1) as f32,
            preview_range: p.float("preview_range").max(0.001) * 60.0,
        }
    }
}

fn groups(t: &NodeTexture) -> [u32; 3] {
    [t.width.div_ceil(8), t.height.div_ceil(8), 1]
}

/// WGSL name of a storage format of the `flow` output.
fn storage_name(format: wgpu::TextureFormat) -> &'static str {
    match format {
        wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
        _ => "rgba16float",
    }
}

impl Operator for OpticalFlow {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let Some((input, in_w, in_h)) = ctx.texture("input").map(|t| (t.view.clone(), t.width, t.height)) else {
            return Err(projekt_i18n::t!("engine.texture.image_input_unlinked"));
        };
        let output = ctx.output_texture()?;
        self.collect(ctx.device);
        let s = Settings::read(&ctx.params);

        // Every pipeline is created before the first write: a compilation error leaves the
        // pyramids and the history intact.
        let fmt = ctx.output_format();
        let storage = |f| BindingKind::StorageTexture(f);
        let rw = BindingKind::Storage { read_only: false };
        let ro = BindingKind::Storage { read_only: true };
        let rgba16 = wgpu::TextureFormat::Rgba16Float;
        let p_level0 = ctx.compute_pipeline(
            "texture.optical_flow.level0",
            "level0",
            &[BindingKind::Uniform, BindingKind::Texture, BindingKind::Texture, storage(rgba16), rw],
            || LEVEL0.into(),
        )?;
        let p_reduce = ctx.compute_pipeline(
            "texture.optical_flow.reduce",
            "reduce",
            &[BindingKind::Texture, storage(rgba16)],
            || REDUCE.into(),
        )?;
        let p_track = ctx.compute_pipeline(
            "texture.optical_flow.track",
            "track",
            &[
                BindingKind::Uniform,
                BindingKind::Texture,
                BindingKind::FilterableTexture,
                BindingKind::FilterableTexture,
                BindingKind::Sampler,
                storage(rgba16),
            ],
            || format!("{TRACK}{MEDIAN}"),
        )?;
        let p_state = ctx.compute_pipeline(
            "texture.optical_flow.update_state",
            "update_state",
            &[BindingKind::Uniform, rw],
            || UPDATE_STATE.into(),
        )?;
        let p_temporal = ctx.compute_pipeline(
            "texture.optical_flow.temporal",
            "temporal",
            &[BindingKind::Uniform, BindingKind::Texture, BindingKind::Texture, ro, storage(rgba16)],
            || format!("const HOLD: f32 = {HOLD:?};\n{TEMPORAL}{STATE_ACCESS}{MEDIAN}"),
        )?;
        let encode_key = format!("texture.optical_flow.encode.{}", storage_name(fmt));
        let p_encode = ctx.compute_pipeline(
            &encode_key,
            "encode",
            &[BindingKind::Uniform, BindingKind::FilterableTexture, BindingKind::Sampler, ro, storage(fmt)],
            || format!("{}{STATE_ACCESS}", ENCODE.replace("FORMAT", storage_name(fmt))),
        )?;
        let p_preview = ctx.compute_pipeline(
            "texture.optical_flow.preview",
            "preview",
            &[BindingKind::Uniform, BindingKind::Texture, storage(wgpu::TextureFormat::Rgba8Unorm)],
            || PREVIEW.into(),
        )?;
        let p_reduce_motion = ctx.compute_pipeline(
            "texture.optical_flow.reduce_motion",
            "reduce_motion",
            &[BindingKind::Uniform, BindingKind::Texture, rw],
            || REDUCE_MOTION.into(),
        )?;
        let p_merge_motion = ctx.compute_pipeline(
            "texture.optical_flow.merge_motion",
            "merge_motion",
            &[BindingKind::Uniform, rw, rw],
            || MERGE_MOTION.into(),
        )?;

        // Working textures; a new size or a new pyramid restarts the estimation.
        let key = (in_w, in_h, s.factor, s.levels);
        let mut reset = false;
        if self.work.as_ref().is_none_or(|w| w.key != key) {
            self.work = Some(Work::new(ctx.device, key));
            reset = true;
        }
        let work = self.work.as_ref().expect("work textures");
        let (w0, h0) = (work.pyramids[0][0].width, work.pyramids[0][0].height);
        let (state, fresh_state) = self.state.storage_buffer(ctx.device, "state", 16);
        let state = state.clone();
        let (history, fresh_history) = self.state.history_texture(ctx.device, "velocity", w0, h0, FIELD_FORMAT);
        let (velocity_before, velocity) = (history.previous().view.clone(), history.write().view.clone());
        reset |= fresh_state || fresh_history;
        let sampler = ctx.sampler().clone();
        let current = &work.pyramids[self.current];
        let previous = &work.pyramids[1 - self.current];
        let dt = ctx.dt.max(0.0);

        // 1. Level 0 and change flag.
        ctx.encoder.clear_buffer(&state, 0, Some(4));
        let u = [s.factor as f32, 0.0, 0.0, 0.0];
        ctx.compute(
            &p_level0,
            &[
                Binding::Uniform(bytemuck::bytes_of(&u)),
                Binding::Texture(&input),
                Binding::Texture(&previous[0].view),
                Binding::StorageTexture(&current[0].view),
                Binding::Storage(&state),
            ],
            groups(&current[0]),
        );
        // 2. Pyramid.
        for l in 1..current.len() {
            ctx.compute(
                &p_reduce,
                &[Binding::Texture(&current[l - 1].view), Binding::StorageTexture(&current[l].view)],
                groups(&current[l]),
            );
        }
        // 3. Lucas-Kanade, coarse to fine.
        for l in (0..current.len()).rev() {
            let coarser = work.tracks.get(l + 1);
            let u = [s.window, s.iterations, if coarser.is_some() { 1.0 } else { 0.0 }, 0.0];
            ctx.compute(
                &p_track,
                &[
                    Binding::Uniform(bytemuck::bytes_of(&u)),
                    Binding::Texture(&current[l].view),
                    Binding::Texture(&previous[l].view),
                    Binding::Texture(&coarser.unwrap_or(&current[l]).view),
                    Binding::Sampler(&sampler),
                    Binding::StorageTexture(&work.tracks[l].view),
                ],
                groups(&current[l]),
            );
        }
        // 4. Timing state.
        let u = [dt, if reset { 1.0 } else { 0.0 }, 0.0, 0.0];
        ctx.compute(&p_state, &[Binding::Uniform(bytemuck::bytes_of(&u)), Binding::Storage(&state)], [1, 1, 1]);
        // 5. Temporal smoothing.
        let keep = if s.smoothing > 0.0 { (-dt / s.smoothing).exp() } else { 0.0 };
        let decay = (-dt / 0.1).exp();
        // Input pixels per level-0 pixel (exact for both axes up to the rounding of div_ceil).
        let scale = in_w as f32 / w0 as f32;
        let u = [keep, if reset { 1.0 } else { 0.0 }, scale, decay];
        ctx.compute(
            &p_temporal,
            &[
                Binding::Uniform(bytemuck::bytes_of(&u)),
                Binding::Texture(&work.tracks[0].view),
                Binding::Texture(&velocity_before),
                Binding::Storage(&state),
                Binding::StorageTexture(&velocity),
            ],
            groups(&work.tracks[0]),
        );
        // 6. Outputs.
        let u = [s.encoding, s.rate, s.threshold, 0.0, in_w as f32, in_h as f32, 0.0, 0.0];
        ctx.compute(
            &p_encode,
            &[
                Binding::Uniform(bytemuck::bytes_of(&u)),
                Binding::Texture(&velocity),
                Binding::Sampler(&sampler),
                Binding::Storage(&state),
                Binding::StorageTexture(&output.view),
            ],
            groups(output),
        );
        let u = [s.threshold, s.preview_range, 0.0, 0.0];
        ctx.compute(
            &p_preview,
            &[
                Binding::Uniform(bytemuck::bytes_of(&u)),
                Binding::Texture(&velocity),
                Binding::StorageTexture(&work.preview.view),
            ],
            groups(&work.preview),
        );
        let rb = self.readback.get_or_insert_with(|| Readback::new(ctx.device));
        let u = [s.threshold, 0.0, 0.0, 0.0];
        ctx.compute(
            &p_reduce_motion,
            &[Binding::Uniform(bytemuck::bytes_of(&u)), Binding::Texture(&velocity), Binding::Storage(&rb.partial)],
            [GROUPS, 1, 1],
        );
        let u = [(w0 * h0) as f32, in_h as f32, 0.0, 0.0];
        ctx.compute(
            &p_merge_motion,
            &[Binding::Uniform(bytemuck::bytes_of(&u)), Binding::Storage(&rb.partial), Binding::Storage(&rb.result)],
            [1, 1, 1],
        );
        // Copy into a free staging buffer; with none free (the GPU is late) skip this frame.
        if let Some(i) = rb.slots.iter().position(|s| matches!(s, Slot::Free)) {
            self.sequence += 1;
            ctx.encoder.copy_buffer_to_buffer(&rb.result, 0, &rb.staging[i], 0, RESULT_SIZE);
            rb.slots[i] = Slot::Encoded(self.sequence);
        }

        // The frames written become the previous ones (only after a complete evaluation).
        self.state.history_texture(ctx.device, "velocity", w0, h0, FIELD_FORMAT).0.swap();
        self.current = 1 - self.current;

        // The node publishes channels and draws its `flow` texture. The engine marks the image
        // valid only for `OpResult::Image`, and otherwise clears a newly allocated output after
        // the evaluation: the first evaluation into a given output texture reports the image (the
        // channels keep their previous values), the following ones report the channels.
        if self.output.as_ref() != Some(&output.texture) {
            self.output = Some(output.texture.clone());
            return Ok(OpResult::Image);
        }
        Ok(OpResult::Channels(self.channels()))
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.work.iter().map(|w| ("preview".to_string(), w.preview.clone())).collect()
    }
}

operator!("texture.optical_flow", OpticalFlow);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::tests::*;
    use crate::Engine;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Smooth textured pattern shifted by (p1, p2) pixels: `current(x) = pattern(x - shift)`.
    const PATTERN: &str = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
        let q = uv * u.globals.yz - vec2<f32>(p1, p2); \
        let l = 0.5 + 0.18 * sin(q.x * 0.21 + 1.3 * sin(q.y * 0.13)) \
            + 0.18 * sin(q.y * 0.17 + 0.9 * cos(q.x * 0.11)) \
            + 0.1 * sin((q.x + q.y) * 0.29); \
        return vec4<f32>(l, l * 0.8 + 0.1, 1.0 - l, 1.0); }";

    fn pattern(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(g, s, "code", ParamValue::Text(PATTERN.into()));
        s
    }

    fn shift(g: &mut History, s: NodeId, x: f32, y: f32) {
        param(g, s, "p1", ParamValue::Float(x));
        param(g, s, "p2", ParamValue::Float(y));
    }

    /// RGBA16F texture of a port, read back as (width, height, 4 floats per texel).
    fn read_rgba16f(e: &Engine, node: NodeId, port: &str) -> (u32, u32, Vec<f32>) {
        let t = e.port_texture(node, port).expect("texture of the port");
        let (w, h) = (t.width, t.height);
        let row = w * 8;
        let aligned = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.readback"),
            size: u64::from(aligned * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(aligned), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(enc.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for c in data[(y * aligned) as usize..][..row as usize].chunks_exact(2) {
                out.push(crate::f16_to_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        (w, h, out)
    }

    /// Median of the flow vectors (uv units turned into pixels) in the center of the image.
    fn median_flow(e: &Engine, n: NodeId) -> [f32; 2] {
        let (w, h, v) = read_rgba16f(e, n, "flow");
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for y in h / 4..h * 3 / 4 {
            for x in w / 4..w * 3 / 4 {
                let i = ((y * w + x) * 4) as usize;
                xs.push(v[i] * w as f32);
                ys.push(v[i + 1] * h as f32);
            }
        }
        let median = |mut a: Vec<f32>| {
            a.sort_by(f32::total_cmp);
            a[a.len() / 2]
        };
        [median(xs), median(ys)]
    }

    /// Links the `flow` output of `n` to `port` of `to`.
    fn link_flow(g: &mut History, n: NodeId, to: NodeId, port: &str) {
        g.apply(projekt_graph::Command::Connect { from: (n, "flow".into()), to: (to, port.into()) }).unwrap();
    }

    fn channel(e: &Engine, n: NodeId, name: &str) -> Option<f32> {
        e.channels(n).iter().find(|(k, _)| k == name).map(|(_, v)| *v)
    }

    /// Pattern moving (vx, vy) pixels per frame at 60 fps -> optical flow in uv units.
    fn moving_graph(working: i32) -> (History, NodeId, NodeId) {
        let mut g = History::new(Graph::new());
        let s = pattern(&mut g);
        let n = add_node(&mut g, "texture.optical_flow");
        link(&mut g, s, n, "input");
        int(&mut g, n, "encoding", 2);
        int(&mut g, n, "working_resolution", working);
        (g, s, n)
    }

    #[test]
    fn a_known_translation_is_found() {
        for working in [0, 1] {
            let Some(mut e) = engine() else { return };
            e.set_resolution(512, 288);
            let (mut g, s, n) = moving_graph(working);
            let (vx, vy) = (3.0, -2.0);
            for k in 0..40 {
                shift(&mut g, s, vx * k as f32, vy * k as f32);
                e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
                assert!(e.error(n).is_none(), "{:?}", e.error(n));
                std::thread::sleep(Duration::from_millis(1));
            }
            let [fx, fy] = median_flow(&e, n);
            assert!((fx - vx).abs() < 0.3 && (fy - vy).abs() < 0.3, "working {working}: found ({fx}, {fy})");
            // Channels: image heights per second.
            let (mx, my) = (channel(&e, n, "motion_x").unwrap(), channel(&e, n, "motion_y").unwrap());
            let (ex, ey) = (vx * 60.0 / 288.0, vy * 60.0 / 288.0);
            assert!((mx - ex).abs() < 0.2 * ex.abs() && (my - ey).abs() < 0.2 * ey.abs(), "channels ({mx}, {my})");
            let speed = channel(&e, n, "motion").unwrap();
            assert!((speed - ex.hypot(ey)).abs() < 0.25 * ex.hypot(ey), "speed {speed}");
            // Preview: colored where it moves.
            let preview = read_rgba16f_preview(&e, n);
            assert!(preview > 0.2, "dark preview: {preview}");
        }
    }

    /// Mean brightness of the preview (RGBA8), from 0 to 1.
    fn read_rgba16f_preview(e: &Engine, n: NodeId) -> f32 {
        let t = e.port_texture(n, "preview").expect("preview output");
        assert_eq!(t.format, projekt_graph::TextureFormat::Rgba8);
        let (w, h) = (t.width, t.height);
        let aligned = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.preview"),
            size: u64::from(aligned * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(aligned), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(enc.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let mut sum = 0.0;
        for y in 0..h {
            for p in data[(y * aligned) as usize..][..(w * 4) as usize].chunks_exact(4) {
                sum += f32::from(p[0].max(p[1]).max(p[2])) / 255.0;
            }
        }
        sum / (w * h) as f32
    }

    /// Per-pixel accuracy (center of the image), at both working resolutions and window sizes.
    #[test]
    fn vectors_are_accurate_per_pixel() {
        for working in [0, 1] {
            for (window, smoothing) in [(2, 0.05), (3, 0.05), (2, 0.0)] {
                let Some(mut e) = engine() else { return };
                e.set_resolution(512, 288);
                let (mut g, s, n) = moving_graph(working);
                int(&mut g, n, "window", window);
                param(&mut g, n, "smoothing", ParamValue::Float(smoothing));
                let (vx, vy) = (3.0, 1.5);
                for k in 0..30 {
                    shift(&mut g, s, vx * k as f32, vy * k as f32);
                    e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
                }
                let (w, h, v) = read_rgba16f(&e, n, "flow");
                let mut errs = Vec::new();
                for y in h / 4..h * 3 / 4 {
                    for x in w / 4..w * 3 / 4 {
                        let i = ((y * w + x) * 4) as usize;
                        errs.push(((v[i] * w as f32 - vx).powi(2) + (v[i + 1] * h as f32 - vy).powi(2)).sqrt());
                    }
                }
                errs.sort_by(f32::total_cmp);
                let mean: f32 = errs.iter().sum::<f32>() / errs.len() as f32;
                let (p90, max) = (errs[errs.len() * 9 / 10], errs[errs.len() - 1]);
                eprintln!("working {working} window {window} smoothing {smoothing}: mean {mean:.3} p90 {p90:.3} max {max:.3}");
                assert!(mean < 0.25 && p90 < 0.5 && max < 2.5, "working {working} window {window}: mean {mean} p90 {p90} max {max}");
            }
        }
    }

    #[test]
    fn a_still_image_has_no_motion() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(256, 144);
        let (g, _, n) = moving_graph(0);
        for k in 0..10 {
            e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
        }
        let [fx, fy] = median_flow(&e, n);
        assert!(fx.abs() < 0.05 && fy.abs() < 0.05, "({fx}, {fy})");
    }

    /// A source at 30 fps shown at 60 fps: the repeated frames keep the motion (no flicker
    /// to zero), the channels stay in heights per second and `rate` 1 halves the vector.
    #[test]
    fn repeated_frames_keep_the_motion() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(512, 288);
        let (mut g, s, n) = moving_graph(0);
        int(&mut g, n, "rate", 0);
        for k in 0..41 {
            let frame = (k / 2) as f32;
            shift(&mut g, s, 6.0 * frame, 0.0);
            e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
            std::thread::sleep(Duration::from_millis(1));
            if k >= 30 {
                let [fx, _] = median_flow(&e, n);
                assert!((fx - 6.0).abs() < 0.5, "frame {k}: {fx}");
            }
        }
        let mx = channel(&e, n, "motion_x").unwrap();
        let expected = 180.0 / 288.0;
        assert!((mx - expected).abs() < 0.2 * expected, "motion_x {mx}");
        int(&mut g, n, "rate", 1);
        for k in 41..44 {
            shift(&mut g, s, 6.0 * (k / 2) as f32, 0.0);
            e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
        }
        let [fx, _] = median_flow(&e, n);
        assert!((fx - 3.0).abs() < 0.4, "per frame at 60 fps: {fx}");
    }

    /// Mean absolute difference of the red channel of two nodes, in the center of the image.
    fn difference(e: &Engine, a: NodeId, b: NodeId) -> f32 {
        let (ia, ib) = (e.read_rgba8(a).unwrap(), e.read_rgba8(b).unwrap());
        let (w, h) = ia.dimensions();
        let mut sum = 0.0;
        let mut count = 0.0;
        for y in h / 4..h * 3 / 4 {
            for x in w / 4..w * 3 / 4 {
                sum += (f32::from(ia.get_pixel(x, y).0[0]) - f32::from(ib.get_pixel(x, y).0[0])).abs();
                count += 1.0;
            }
        }
        sum / count
    }

    /// RG map of `texture.displace`: the previous frame displaced by the flow gives the current one.
    #[test]
    fn displace_moves_the_previous_frame_onto_the_current_one() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(512, 288);
        let mut g = History::new(Graph::new());
        let current = pattern(&mut g);
        let previous = pattern(&mut g);
        let n = add_node(&mut g, "texture.optical_flow");
        link(&mut g, current, n, "input");
        let d = add_node(&mut g, "texture.displace");
        link(&mut g, previous, d, "input");
        link_flow(&mut g, n, d, "map");
        int(&mut g, d, "mode", 1);
        int(&mut g, d, "edge", 2);
        param(&mut g, d, "intensity", ParamValue::Float(1.0));
        let (vx, vy) = (4.0, 2.5);
        for k in 0..30 {
            shift(&mut g, current, vx * k as f32, vy * k as f32);
            shift(&mut g, previous, vx * (k - 1) as f32, vy * (k - 1) as f32);
            e.evaluate(g.graph(), k as f32 / 60.0, &[d, current, previous]).unwrap();
            assert!(e.error(d).is_none(), "{:?}", e.error(d));
        }
        let (moved, still) = (difference(&e, d, current), difference(&e, previous, current));
        assert!(moved < 0.2 * still, "displaced {moved} / not displaced {still}");
    }

    /// `motion` input of `texture.datamosh`: the frozen frame flows with the pattern.
    #[test]
    fn datamosh_follows_the_flow() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(512, 288);
        let mut g = History::new(Graph::new());
        let s = pattern(&mut g);
        let n = add_node(&mut g, "texture.optical_flow");
        link(&mut g, s, n, "input");
        int(&mut g, n, "encoding", 1);
        let still = add_node(&mut g, "texture.color");
        param(&mut g, still, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        let mut mosh = |motion: NodeId, port: &str| {
            let m = add_node(&mut g, "texture.datamosh");
            link(&mut g, s, m, "input");
            g.apply(projekt_graph::Command::Connect { from: (motion, port.into()), to: (m, "motion".into()) }).unwrap();
            param(&mut g, m, "freeze", ParamValue::Float(1.0));
            m
        };
        let (follows, frozen) = (mosh(n, "flow"), mosh(still, "output"));
        for k in 0..16 {
            shift(&mut g, s, 3.0 * k as f32, 1.5 * k as f32);
            e.evaluate(g.graph(), k as f32 / 60.0, &[follows, frozen, s]).unwrap();
            assert!(e.error(follows).is_none(), "{:?}", e.error(follows));
        }
        let (a, b) = (difference(&e, follows, s), difference(&e, frozen, s));
        assert!(a < 0.3 * b, "with the flow {a} / frozen {b}");
    }

    /// GPU cost of the node at a resolution, after 30 frames of a moving pattern. Measured on an
    /// NVIDIA GeForce RTX 4070 Laptop (Vulkan, default settings, window radius 2, 3 iterations,
    /// 4 levels): 1920x1080 about 0.7 ms at 1/4 and 0.7 ms at 1/2; 3840x2160 about 1.1 ms at 1/4
    /// and 2.7 ms at 1/2. Budgets below leave room for a shared GPU.
    ///
    /// Other tests share the GPU while this one runs: the cost is the best of three
    /// measurements, which filters out contention without loosening the budgets.
    fn cost(width: u32, height: u32, working: i32) -> Option<Duration> {
        let mut best: Option<Duration> = None;
        for _ in 0..3 {
            let c = cost_once(width, height, working)?;
            best = Some(best.map_or(c, |b| b.min(c)));
        }
        best
    }

    fn cost_once(width: u32, height: u32, working: i32) -> Option<Duration> {
        let mut e = engine()?;
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return None;
        }
        e.set_resolution(width, height);
        let (mut g, s, n) = moving_graph(working);
        int(&mut g, n, "encoding", 0);
        let o = add_node(&mut g, "output.screen");
        link_flow(&mut g, n, o, "input");
        for k in 0..30 {
            shift(&mut g, s, 2.0 * k as f32, 0.0);
            e.evaluate(g.graph(), k as f32 / 60.0, &[o]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 30.0 / 60.0, &[o]).unwrap();
        let cost = e.gpu_cost(n).expect("optical flow cost measured");
        let name = if working == 0 { "1/2" } else { "1/4" };
        eprintln!("texture.optical_flow in {width}x{height}, {name}: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
        Some(cost)
    }

    #[test]
    fn cost_in_1920x1080() {
        let Some(quarter) = cost(1920, 1080, 1) else { return };
        let Some(half) = cost(1920, 1080, 0) else { return };
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(quarter < Duration::from_millis(3), "optical flow too slow in 1080p (1/4): {quarter:?}");
        assert!(half < Duration::from_millis(4), "optical flow too slow in 1080p (1/2): {half:?}");
    }

    #[test]
    fn cost_in_3840x2160() {
        let Some(quarter) = cost(3840, 2160, 1) else { return };
        let Some(half) = cost(3840, 2160, 0) else { return };
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(quarter < Duration::from_millis(4), "optical flow too slow in UHD (1/4): {quarter:?}");
        assert!(half < Duration::from_millis(8), "optical flow too slow in UHD (1/2): {half:?}");
    }
}
