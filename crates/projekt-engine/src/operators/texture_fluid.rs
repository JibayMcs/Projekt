//! `texture.fluid`: 2D incompressible fluid ("stable fluids") in compute passes.
//!
//! **Grid.** The simulation has `W x H` square cells (output size times `scale`). Velocity is
//! staggered: the texel `(i, j)` of a `(W + 1) x (H + 1)` texture holds the horizontal speed on the
//! left face of the cell, the vertical speed on its top face and, in `z`, the heat of the cell.
//! Speeds are in image heights per second, positive towards the right and down. With this layout
//! the pressure Laplacian matches the divergence and the gradient exactly, and walls, obstacles and
//! open edges are all a question of which faces are blocked.
//!
//! **One step** of [`STEP`] seconds: semi-Lagrangian advection of the velocity (with injection,
//! velocity input, buoyancy, gravity and dissipation), viscosity (blend with the four neighbors),
//! vorticity confinement, divergence, pressure (Jacobi, warm started), projection, then advection
//! of the color by the projected velocity.
//!
//! **Time.** The elapsed time is cut into fixed steps, at most [`MAX_STEPS`] per evaluation (below
//! 15 frames per second the simulation slows down instead of blowing up). The state therefore only
//! depends on the number of steps, the same at 30, 60 or 144 frames per second. Every scheme is
//! bounded (interpolation, convex blends, clamped and checked values): no NaN, no explosion.
//!
//! **State.** Textures kept by the operator; a new simulation size restarts it, `reset` holds it
//! empty. See docs/dev/td/fluide.md for the encodings of the velocity field and the costs.

use crate::bindings::{Binding, BindingKind};
use crate::compute::ComputePipeline;
use crate::{Context, NodeTexture, OpResult, Operator, operator};
use projekt_graph::TextureFormat;

/// Duration of a simulation step, in seconds.
const STEP: f64 = 1.0 / 60.0;
/// Steps of one evaluation at most.
const MAX_STEPS: u32 = 4;
/// Largest side of the simulation grid, in cells.
const MAX_SIDE: f32 = 2048.0;
/// Format of every field of the simulation.
const FIELD: TextureFormat = TextureFormat::Rgba16Float;
/// Weight of the previous pressure in the first Jacobi iteration.
const WARM_START: f32 = 0.9;

/// Per evaluation: the inputs brought to the simulation grid. `solid_out.x` = 1 in obstacles,
/// `source_out` = emission color and luminance, `drive_out.xy` = velocity input in heights/s.
/// u = (input encoding, emission linked, velocity linked, obstacles linked), u2 = (W, H, 0, 0).
const PREPARE: &str = r#"
struct U { flags: vec4<f32>, grid: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var emission: texture_2d<f32>;
@group(0) @binding(2) var motion: texture_2d<f32>;
@group(0) @binding(3) var mask: texture_2d<f32>;
@group(0) @binding(4) var solid_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var source_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var drive_out: texture_storage_2d<rgba16float, write>;

// Removes NaN and infinities (tested on the bits: a comparison may be optimized away).
fn clean(x: vec4<f32>) -> vec4<f32> {
    let bad = (bitcast<vec4<u32>>(x) & vec4<u32>(0x7fffffffu)) >= vec4<u32>(0x7f800000u);
    return select(x, vec4<f32>(0.0), bad);
}

// Bilinear read at `uv`: the average of 2 x 2 texels for a half resolution grid.
fn read(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(t));
    let q = uv * vec2<f32>(size) - 0.5;
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let last = size - vec2<i32>(1);
    let a = clean(textureLoad(t, clamp(i, vec2<i32>(0), last), 0));
    let b = clean(textureLoad(t, clamp(i + vec2<i32>(1, 0), vec2<i32>(0), last), 0));
    let c = clean(textureLoad(t, clamp(i + vec2<i32>(0, 1), vec2<i32>(0), last), 0));
    let d = clean(textureLoad(t, clamp(i + vec2<i32>(1, 1), vec2<i32>(0), last), 0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

@compute @workgroup_size(8, 8)
fn prepare(@builtin(global_invocation_id) id: vec3<u32>) {
    let cells = vec2<u32>(u.grid.xy);
    if (id.x >= cells.x || id.y >= cells.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let uv = (vec2<f32>(id.xy) + 0.5) / u.grid.xy;

    var solid = 0.0;
    if (u.flags.w > 0.5) {
        let m = read(mask, uv);
        solid = select(0.0, 1.0, dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) * m.a > 0.5);
    }
    textureStore(solid_out, p, vec4<f32>(solid, 0.0, 0.0, 1.0));

    var source = vec4<f32>(0.0);
    if (u.flags.y > 0.5) {
        let e = read(emission, uv);
        let rgb = clamp(e.rgb * clamp(e.a, 0.0, 1.0), vec3<f32>(0.0), vec3<f32>(8.0));
        source = vec4<f32>(rgb, clamp(dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0));
    }
    textureStore(source_out, p, source);

    var drive = vec2<f32>(0.0);
    if (u.flags.z > 0.5) {
        let raw = read(motion, uv).xy;
        // Image heights per uv unit.
        let heights = vec2<f32>(u.grid.x / u.grid.y, 1.0);
        let mode = i32(u.flags.x);
        if (mode == 0) {
            drive = (raw - vec2<f32>(0.5)) * 120.0;
        } else if (mode == 1) {
            drive = raw / (8.0 * vec2<f32>(textureDimensions(motion))) * heights * 60.0;
        } else if (mode == 2) {
            drive = raw * heights * 60.0;
        } else {
            drive = raw * heights;
        }
    }
    textureStore(drive_out, p, vec4<f32>(drive, 0.0, 1.0));
}
"#;

/// Shared by the passes of a step: uniforms, obstacles and grid accesses.
const COMMON: &str = r#"
// grid = (W, H, edge mode: 0 closed, 1 open, 2 wrapping; simulated time)
// a = (step seconds, viscosity blend, vorticity, force)
// b = (injection, velocity kept per step, color kept per step, buoyancy)
// c = (gravity, 1 for the default jets, pressure weight, heat kept per step)
struct U { grid: vec4<f32>, a: vec4<f32>, b: vec4<f32>, c: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var solid_map: texture_2d<f32>;

const MAX_SPEED: f32 = 8.0;

fn cells() -> vec2<i32> {
    return vec2<i32>(u.grid.xy);
}

fn wrapping() -> bool {
    return u.grid.z > 1.5;
}

fn open_edges() -> bool {
    return u.grid.z > 0.5 && u.grid.z < 1.5;
}

fn modulo(p: vec2<i32>, n: vec2<i32>) -> vec2<i32> {
    return ((p % n) + n) % n;
}

fn outside(c: vec2<i32>) -> bool {
    return any(c < vec2<i32>(0)) || any(c >= cells());
}

// Obstacle, or the wall around a closed domain.
fn is_solid(c: vec2<i32>) -> bool {
    var q = c;
    if (wrapping()) {
        q = modulo(c, cells());
    } else if (outside(c)) {
        return !open_edges();
    }
    return textureLoad(solid_map, q, 0).x > 0.5;
}

// No flow through the left face (x) and the top face (y) of the cell `p`.
fn blocked(p: vec2<i32>) -> vec2<bool> {
    let here = is_solid(p);
    return vec2<bool>(here || is_solid(p - vec2<i32>(1, 0)), here || is_solid(p - vec2<i32>(0, 1)));
}

fn fetch(t: texture_2d<f32>, p: vec2<i32>, last: vec2<i32>) -> vec4<f32> {
    if (wrapping()) {
        return textureLoad(t, modulo(p, cells()), 0);
    }
    return textureLoad(t, clamp(p, vec2<i32>(0), last), 0);
}

// Bilinear interpolation at index coordinates `q` of a lattice whose last index is `last`.
fn bilinear(t: texture_2d<f32>, q: vec2<f32>, last: vec2<i32>) -> vec4<f32> {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    return mix(
        mix(fetch(t, i, last), fetch(t, i + vec2<i32>(1, 0), last), f.x),
        mix(fetch(t, i + vec2<i32>(0, 1), last), fetch(t, i + vec2<i32>(1, 1), last), f.x),
        f.y,
    );
}

// Velocity at the position `x`, in cells.
fn velocity_at(t: texture_2d<f32>, x: vec2<f32>) -> vec2<f32> {
    let n = cells();
    return vec2<f32>(
        bilinear(t, x - vec2<f32>(0.0, 0.5), vec2<i32>(n.x, n.y - 1)).x,
        bilinear(t, x - vec2<f32>(0.5, 0.0), vec2<i32>(n.x - 1, n.y)).y,
    );
}

fn center_velocity(t: texture_2d<f32>, c: vec2<i32>) -> vec2<f32> {
    let n = cells();
    let here = fetch(t, c, n);
    return 0.5 * vec2<f32>(
        here.x + fetch(t, c + vec2<i32>(1, 0), n).x,
        here.y + fetch(t, c + vec2<i32>(0, 1), n).y,
    );
}

// Departure point of a particle arriving at `x` after moving by `d` cells: walked back in short
// segments that stop before a solid, so that nothing jumps over an obstacle.
fn trace(x: vec2<f32>, d: vec2<f32>) -> vec2<f32> {
    let n = clamp(i32(ceil(length(d))), 1, 16);
    var q = x;
    for (var k = 1; k <= n; k++) {
        let next = x - d * (f32(k) / f32(n));
        if (is_solid(vec2<i32>(floor(next)))) {
            break;
        }
        q = next;
    }
    return q;
}

fn finite(x: f32) -> f32 {
    if ((bitcast<u32>(x) & 0x7fffffffu) >= 0x7f800000u) {
        return 0.0;
    }
    return x;
}

fn bounded(v: vec2<f32>) -> vec2<f32> {
    return clamp(vec2<f32>(finite(v.x), finite(v.y)), vec2<f32>(-MAX_SPEED), vec2<f32>(MAX_SPEED));
}

// Weight of a source of strength `w` over one step: the same result for any cut of the time.
fn blend(rate: f32, w: f32) -> f32 {
    return 1.0 - exp(-rate * w * u.a.x);
}

struct Jet { weight: f32, color: vec3<f32>, velocity: vec2<f32> };

// Default sources (no emission linked): three colored jets circling the center.
fn jet(x: vec2<f32>) -> Jet {
    var out = Jet(0.0, vec3<f32>(0.0), vec2<f32>(0.0));
    if (u.c.y < 0.5) {
        return out;
    }
    var colors = array<vec3<f32>, 3>(vec3<f32>(1.0, 0.28, 0.08), vec3<f32>(0.08, 0.6, 1.0), vec3<f32>(0.65, 0.12, 1.0));
    let p = x / u.grid.y;
    let center = vec2<f32>(0.5 * u.grid.x / u.grid.y, 0.5);
    for (var k = 0; k < 3; k++) {
        let a = u.grid.w * 0.6 + f32(k) * 2.0943951;
        let d = (p - center - 0.28 * vec2<f32>(cos(a), sin(a))) / 0.055;
        let w = exp(-dot(d, d));
        if (w > out.weight) {
            out = Jet(w, colors[k], -0.6 * vec2<f32>(cos(a + 0.7), sin(a + 0.7)));
        }
    }
    return out;
}
"#;

const ADVECT_VELOCITY: &str = r#"
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var dye: texture_2d<f32>;
@group(0) @binding(4) var source: texture_2d<f32>;
@group(0) @binding(5) var drive: texture_2d<f32>;
@group(0) @binding(6) var dest: texture_storage_2d<rgba16float, write>;

fn density(c: vec2<i32>) -> f32 {
    let d = fetch(dye, c, cells() - vec2<i32>(1)).rgb;
    return clamp(dot(d, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
}

fn heat_of(c: vec2<i32>) -> f32 {
    return fetch(old, c, cells() - vec2<i32>(1)).z;
}

// Speed of one face, pushed by the velocity input and by the default jets.
fn push(speed: f32, x: vec2<f32>, axis: i32) -> f32 {
    var s = speed;
    let wanted = bilinear(drive, x - 0.5, cells() - vec2<i32>(1)).xy;
    let w = smoothstep(0.0, 0.05, length(wanted));
    s = mix(s, wanted[axis] * u.a.w, blend(12.0, w));
    let j = jet(x);
    return mix(s, j.velocity[axis] * u.a.w, blend(12.0, j.weight * min(u.a.w, 1.0)));
}

@compute @workgroup_size(8, 8)
fn advect_velocity(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let to_cells = u.a.x * u.grid.y;
    let xu = vec2<f32>(p) + vec2<f32>(0.0, 0.5);
    let xv = vec2<f32>(p) + vec2<f32>(0.5, 0.0);
    let xc = vec2<f32>(p) + 0.5;
    var v = vec2<f32>(
        velocity_at(old, trace(xu, velocity_at(old, xu) * to_cells)).x,
        velocity_at(old, trace(xv, velocity_at(old, xv) * to_cells)).y,
    );
    let back = trace(xc, velocity_at(old, xc) * to_cells);
    var heat = bilinear(old, back - 0.5, cells() - vec2<i32>(1)).z;
    let last = cells() - vec2<i32>(1);
    let lum = textureLoad(source, clamp(p, vec2<i32>(0), last), 0).w;
    heat = mix(heat, lum, blend(u.b.x, lum));
    let j = jet(xc);
    heat = mix(heat, 0.6, blend(u.b.x, j.weight));

    v = vec2<f32>(push(v.x, xu, 0), push(v.y, xv, 1));
    // Vertical forces on the top face: heat rises, ink weighs.
    let above = p - vec2<i32>(0, 1);
    let weight = 0.5 * (density(above) + density(p));
    let warmth = 0.5 * (heat_of(above) + heat_of(p));
    v.y += u.a.x * (u.c.x * weight - u.b.w * warmth);
    v = bounded(v * u.b.y);
    textureStore(dest, p, vec4<f32>(v, clamp(finite(heat) * u.c.w, 0.0, 1.0), 1.0));
}
"#;

const VISCOSITY: &str = r#"
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn viscosity(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let n = cells();
    let c = fetch(old, p, n);
    let mean = 0.25 * (fetch(old, p - vec2<i32>(1, 0), n).xy + fetch(old, p + vec2<i32>(1, 0), n).xy
        + fetch(old, p - vec2<i32>(0, 1), n).xy + fetch(old, p + vec2<i32>(0, 1), n).xy);
    textureStore(dest, p, vec4<f32>(mix(c.xy, mean, u.a.y), c.z, 1.0));
}
"#;

const CURL: &str = r#"
@group(0) @binding(2) var velocity: texture_2d<f32>;
@group(0) @binding(3) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn curl(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    var w = 0.0;
    if (!is_solid(p)) {
        let right = center_velocity(velocity, p + vec2<i32>(1, 0)).y;
        let left = center_velocity(velocity, p - vec2<i32>(1, 0)).y;
        let bottom = center_velocity(velocity, p + vec2<i32>(0, 1)).x;
        let top = center_velocity(velocity, p - vec2<i32>(0, 1)).x;
        w = 0.5 * ((right - left) - (bottom - top)) * u.grid.y;
    }
    textureStore(dest, p, vec4<f32>(w, 0.0, 0.0, 1.0));
}
"#;

const CONFINE: &str = r#"
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var curl: texture_2d<f32>;
@group(0) @binding(4) var dest: texture_storage_2d<rgba16float, write>;

fn spin(c: vec2<i32>) -> f32 {
    return fetch(curl, c, cells() - vec2<i32>(1)).x;
}

// Confinement force of a cell. Its length scale is fixed (1/360 of the height), so that the
// setting looks alike at any simulation resolution.
fn confinement(c: vec2<i32>) -> vec2<f32> {
    let grad = vec2<f32>(
        abs(spin(c + vec2<i32>(1, 0))) - abs(spin(c - vec2<i32>(1, 0))),
        abs(spin(c + vec2<i32>(0, 1))) - abs(spin(c - vec2<i32>(0, 1))),
    );
    // The softening keeps the grid noise of a nearly still fluid from being amplified.
    let n = grad / (length(grad) + 1.0);
    return u.a.z / 360.0 * spin(c) * vec2<f32>(n.y, -n.x);
}

@compute @workgroup_size(8, 8)
fn confine(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let c = textureLoad(old, p, 0);
    let here = confinement(p);
    let f = 0.5 * vec2<f32>(
        here.x + confinement(p - vec2<i32>(1, 0)).x,
        here.y + confinement(p - vec2<i32>(0, 1)).y,
    );
    textureStore(dest, p, vec4<f32>(bounded(c.xy + u.a.x * f), c.z, 1.0));
}
"#;

const DIVERGENCE: &str = r#"
@group(0) @binding(2) var velocity: texture_2d<f32>;
@group(0) @binding(3) var dest: texture_storage_2d<rgba16float, write>;

// Speeds through the left and top faces of the cell `p`.
fn faces(p: vec2<i32>) -> vec2<f32> {
    return select(fetch(velocity, p, cells()).xy, vec2<f32>(0.0), blocked(p));
}

@compute @workgroup_size(8, 8)
fn divergence(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    var d = 0.0;
    if (!is_solid(p)) {
        let here = faces(p);
        d = faces(p + vec2<i32>(1, 0)).x - here.x + faces(p + vec2<i32>(0, 1)).y - here.y;
    }
    textureStore(dest, p, vec4<f32>(d, 0.0, 0.0, 1.0));
}
"#;

const PRESSURE: &str = r#"
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var divergence: texture_2d<f32>;
@group(0) @binding(4) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn pressure(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    var out = 0.0;
    if (!is_solid(p)) {
        var around = array<vec2<i32>, 4>(vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1));
        var sum = 0.0;
        var count = 0.0;
        for (var k = 0; k < 4; k++) {
            let q = p + around[k];
            // A wall gives nothing (no pressure gradient across it), an open edge holds 0.
            if (is_solid(q)) {
                continue;
            }
            count += 1.0;
            if (wrapping() || !outside(q)) {
                sum += fetch(old, q, cells() - vec2<i32>(1)).x;
            }
        }
        if (count > 0.0) {
            // Damped (weight 0.8): plain Jacobi never settles the checkerboard mode of the grid,
            // which would then depend on the parity of the iteration count.
            let next = (sum * u.c.z - textureLoad(divergence, p, 0).x) / count;
            out = finite(mix(textureLoad(old, p, 0).x * u.c.z, next, 0.8));
        }
    }
    textureStore(dest, p, vec4<f32>(out, 0.0, 0.0, 1.0));
}
"#;

const PROJECT: &str = r#"
@group(0) @binding(2) var old: texture_2d<f32>;
@group(0) @binding(3) var pressure: texture_2d<f32>;
@group(0) @binding(4) var dest: texture_storage_2d<rgba16float, write>;

fn pressure_of(c: vec2<i32>) -> f32 {
    if (!wrapping() && outside(c)) {
        return 0.0;
    }
    return fetch(pressure, c, cells() - vec2<i32>(1)).x;
}

@compute @workgroup_size(8, 8)
fn project(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let c = fetch(old, p, cells());
    let here = pressure_of(p);
    var v = c.xy - vec2<f32>(here - pressure_of(p - vec2<i32>(1, 0)), here - pressure_of(p - vec2<i32>(0, 1)));
    v = select(bounded(v), vec2<f32>(0.0), blocked(p));
    textureStore(dest, p, vec4<f32>(v, c.z, 1.0));
}
"#;

const ADVECT_COLOR: &str = r#"
@group(0) @binding(2) var velocity: texture_2d<f32>;
@group(0) @binding(3) var old: texture_2d<f32>;
@group(0) @binding(4) var source: texture_2d<f32>;
@group(0) @binding(5) var dest: texture_storage_2d<rgba16float, write>;

// Ink of a cell; nothing comes in through an open edge.
fn ink(c: vec2<i32>) -> vec3<f32> {
    if (open_edges() && outside(c)) {
        return vec3<f32>(0.0);
    }
    return fetch(old, c, cells() - vec2<i32>(1)).rgb;
}

@compute @workgroup_size(8, 8)
fn advect_color(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    var color = vec3<f32>(0.0);
    if (!is_solid(p)) {
        let x = vec2<f32>(p) + 0.5;
        let q = trace(x, velocity_at(velocity, x) * u.a.x * u.grid.y) - 0.5;
        let i = vec2<i32>(floor(q));
        let f = fract(q);
        color = mix(
            mix(ink(i), ink(i + vec2<i32>(1, 0)), f.x),
            mix(ink(i + vec2<i32>(0, 1)), ink(i + vec2<i32>(1, 1)), f.x),
            f.y,
        );
        let e = textureLoad(source, p, 0);
        color = mix(color, e.rgb, blend(u.b.x, e.w));
        let j = jet(x);
        color = mix(color, j.color, blend(u.b.x, j.weight));
        color = vec3<f32>(finite(color.r), finite(color.g), finite(color.b)) * u.b.z;
    }
    textureStore(dest, p, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(8.0)), 1.0));
}
"#;

/// Color output, upscaled from the simulation grid.
const SHOW: &str = r#"
@group(0) @binding(0) var color: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var dest: texture_storage_2d<FORMAT, write>;

@compute @workgroup_size(8, 8)
fn show(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(g);
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(textureSampleLevel(color, smp, uv, 0.0).rgb, 1.0));
}
"#;

/// Velocity output. u = (encoding, gain, 0, 0).
const ENCODE: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var velocity: texture_2d<f32>;
@group(0) @binding(2) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn encode(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let here = textureLoad(velocity, p, 0);
    let v = 0.5 * u.y * vec2<f32>(
        here.x + textureLoad(velocity, p + vec2<i32>(1, 0), 0).x,
        here.y + textureLoad(velocity, p + vec2<i32>(0, 1), 0).y,
    );
    let size = vec2<f32>(g);
    // uv units per second (the grid has the aspect ratio of the image).
    let uv = v * vec2<f32>(size.y / size.x, 1.0);
    let mode = i32(u.x);
    var rg = uv;
    if (mode == 0) {
        rg = vec2<f32>(0.5) + v / 120.0;
    } else if (mode == 1) {
        rg = uv / 60.0 * 8.0 * size;
    } else if (mode == 2) {
        rg = uv / 60.0;
    }
    textureStore(dest, p, vec4<f32>(rg, 0.0, 1.0));
}
"#;

/// Textures of a simulation of a given size. Pairs alternate between read and written.
struct Work {
    cells: (u32, u32),
    velocity: [NodeTexture; 2],
    color: [NodeTexture; 2],
    pressure: [NodeTexture; 2],
    curl: NodeTexture,
    divergence: NodeTexture,
    solid: NodeTexture,
    source: NodeTexture,
    drive: NodeTexture,
    /// Velocity output of the node.
    field: NodeTexture,
}

impl Work {
    fn new(device: &wgpu::Device, cells: (u32, u32)) -> Self {
        let (w, h) = cells;
        let make = |w, h| crate::create_texture(device, w, h, FIELD, "projekt.fluid");
        Self {
            cells,
            velocity: [make(w + 1, h + 1), make(w + 1, h + 1)],
            color: [make(w, h), make(w, h)],
            pressure: [make(w, h), make(w, h)],
            curl: make(w, h),
            divergence: make(w, h),
            solid: make(w, h),
            source: make(w, h),
            drive: make(w, h),
            field: make(w, h),
        }
    }

    /// Bytes of the textures but the field, which `secondary_textures` reports.
    fn bytes_without_field(&self) -> u64 {
        let textures = self
            .velocity
            .iter()
            .chain(&self.color)
            .chain(&self.pressure)
            .chain([&self.curl, &self.divergence, &self.solid, &self.source, &self.drive]);
        textures.map(|t| crate::texture_bytes(t.width, t.height, 1, crate::bytes_per_pixel(t.format))).sum()
    }
}

/// Size of the simulation grid for an output of `w x h` pixels.
fn grid_size(w: u32, h: u32, scale: f32) -> (u32, u32) {
    let scale = scale.clamp(0.05, 1.0).min(MAX_SIDE / w.max(h) as f32);
    let side = |n: u32| ((n as f32 * scale).round() as u32).max(8);
    (side(w), side(h))
}

struct Pipelines {
    prepare: std::rc::Rc<ComputePipeline>,
    advect_velocity: std::rc::Rc<ComputePipeline>,
    viscosity: std::rc::Rc<ComputePipeline>,
    curl: std::rc::Rc<ComputePipeline>,
    confine: std::rc::Rc<ComputePipeline>,
    divergence: std::rc::Rc<ComputePipeline>,
    pressure: std::rc::Rc<ComputePipeline>,
    project: std::rc::Rc<ComputePipeline>,
    advect_color: std::rc::Rc<ComputePipeline>,
    show: std::rc::Rc<ComputePipeline>,
    encode: std::rc::Rc<ComputePipeline>,
}

impl Pipelines {
    fn get(ctx: &mut Context<'_>) -> Result<Self, String> {
        use BindingKind::{FilterableTexture, Sampler, Texture, Uniform};
        let out = BindingKind::StorageTexture(wgpu::TextureFormat::Rgba16Float);
        // Passes of a step: uniforms and obstacles, `reads` textures, one written.
        let mut step = |name: &str, entry: &str, source: &str, reads: usize| {
            let mut types = vec![Uniform];
            types.resize(2 + reads, Texture);
            types.push(out);
            ctx.compute_pipeline(name, entry, &types, || format!("{COMMON}{source}"))
        };
        let advect_velocity = step("texture.fluid.advect_velocity", "advect_velocity", ADVECT_VELOCITY, 4)?;
        let viscosity = step("texture.fluid.viscosity", "viscosity", VISCOSITY, 1)?;
        let curl = step("texture.fluid.curl", "curl", CURL, 1)?;
        let confine = step("texture.fluid.confine", "confine", CONFINE, 2)?;
        let divergence = step("texture.fluid.divergence", "divergence", DIVERGENCE, 1)?;
        let pressure = step("texture.fluid.pressure", "pressure", PRESSURE, 2)?;
        let project = step("texture.fluid.project", "project", PROJECT, 2)?;
        let advect_color = step("texture.fluid.advect_color", "advect_color", ADVECT_COLOR, 3)?;
        let prepare = ctx.compute_pipeline(
            "texture.fluid.prepare",
            "prepare",
            &[Uniform, Texture, Texture, Texture, out, out, out],
            || PREPARE.into(),
        )?;
        let format = ctx.output_format();
        let name = match format {
            wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
            _ => "rgba16float",
        };
        let show = ctx.compute_pipeline(
            &format!("texture.fluid.show.{name}"),
            "show",
            &[FilterableTexture, Sampler, BindingKind::StorageTexture(format)],
            || SHOW.replace("FORMAT", name),
        )?;
        let encode = ctx.compute_pipeline("texture.fluid.encode", "encode", &[Uniform, Texture, out], || ENCODE.into())?;
        Ok(Self { prepare, advect_velocity, viscosity, curl, confine, divergence, pressure, project, advect_color, show, encode })
    }
}

#[derive(Default)]
struct Fluid {
    work: Option<Work>,
    /// Index of the current velocity, color and pressure in their pairs.
    velocity: usize,
    color: usize,
    pressure: usize,
    /// Elapsed time not simulated yet, in seconds.
    pending: f64,
    /// Steps simulated since the last reset: the clock of the default jets.
    steps: u64,
}

impl Fluid {
    /// Steps to simulate for `dt` more seconds. The tolerance absorbs the rounding of times.
    fn take_steps(&mut self, dt: f32) -> u32 {
        self.pending += f64::from(dt.max(0.0));
        let due = (self.pending / STEP + 0.01).floor().max(0.0);
        if due > f64::from(MAX_STEPS) {
            // Too long a frame: the excess is dropped.
            self.pending = 0.0;
            MAX_STEPS
        } else {
            self.pending -= due * STEP;
            due as u32
        }
    }
}

/// One pass of a step: uniforms, obstacles, the textures read, the texture written.
fn pass(
    ctx: &mut Context<'_>,
    pipeline: &ComputePipeline,
    uniforms: &[f32; 16],
    solid: &NodeTexture,
    reads: &[&NodeTexture],
    dest: &NodeTexture,
) {
    let mut bindings = vec![Binding::Uniform(bytemuck::cast_slice(uniforms)), Binding::Texture(&solid.view)];
    bindings.extend(reads.iter().map(|t| Binding::Texture(&t.view)));
    bindings.push(Binding::StorageTexture(&dest.view));
    ctx.compute(pipeline, &bindings, [dest.width.div_ceil(8), dest.height.div_ceil(8), 1]);
}

impl Operator for Fluid {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipelines = Pipelines::get(ctx)?;
        let p = &ctx.params;
        let cells = grid_size(output.width, output.height, p.float("scale"));
        let iterations = p.int("iterations").clamp(1, 80) as u32;
        let viscosity = p.float("viscosity").clamp(0.0, 1.0);
        let vorticity = p.float("vorticity").max(0.0);
        let h = STEP as f32;
        let edges = p.int("edges").clamp(0, 2) as f32;
        let force = p.float("force").max(0.0);
        let keep = |rate: f32| (-rate.max(0.0) * h).exp();
        let forces = [
            p.float("injection").max(0.0),
            keep(p.float("velocity_dissipation")),
            keep(p.float("color_dissipation")),
            p.float("buoyancy"),
        ];
        let gravity = p.float("gravity");
        let input_encoding = p.int("velocity_encoding").clamp(0, 3) as f32;
        let encode = [p.int("output_encoding").clamp(0, 3) as f32, p.float("velocity_scale").max(0.0), 0.0, 0.0];
        let reset = p.bool("reset");

        let fresh = self.work.as_ref().is_none_or(|w| w.cells != cells);
        if fresh {
            self.work = Some(Work::new(ctx.device, cells));
        }
        if fresh || reset {
            self.pending = 0.0;
            self.steps = 0;
        }
        // The first image already shows one step.
        let steps = match (reset, fresh) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => self.take_steps(ctx.dt),
        };

        let work = self.work.as_ref().expect("simulation textures");
        if reset {
            for t in work.velocity.iter().chain(&work.color).chain(&work.pressure) {
                ctx.clear(&t.view, [0.0; 4]);
            }
        }
        let emission = ctx.texture("emission").is_some();
        if steps > 0 {
            let flag = |b: bool| if b { 1.0f32 } else { 0.0 };
            let u = [
                input_encoding,
                flag(emission),
                flag(ctx.texture("velocity").is_some()),
                flag(ctx.texture("obstacles").is_some()),
                cells.0 as f32,
                cells.1 as f32,
                0.0,
                0.0,
            ];
            let (e, m, o) = (ctx.view_or_empty("emission"), ctx.view_or_empty("velocity"), ctx.view_or_empty("obstacles"));
            ctx.compute(
                &pipelines.prepare,
                &[
                    Binding::Uniform(bytemuck::cast_slice(&u)),
                    Binding::Texture(&e),
                    Binding::Texture(&m),
                    Binding::Texture(&o),
                    Binding::StorageTexture(&work.solid.view),
                    Binding::StorageTexture(&work.source.view),
                    Binding::StorageTexture(&work.drive.view),
                ],
                [cells.0.div_ceil(8), cells.1.div_ceil(8), 1],
            );
        }

        let solid = &work.solid;
        for _ in 0..steps {
            let time = (self.steps as f64 * STEP) as f32;
            self.steps += 1;
            let mut u: [f32; 16] = [
                cells.0 as f32, cells.1 as f32, edges, time,
                h, 1.0 - (-viscosity * 20.0 * h).exp(), vorticity, force,
                forces[0], forces[1], forces[2], forces[3],
                gravity, if emission { 0.0 } else { 1.0 }, 1.0, (-h).exp(),
            ];
            let v = self.velocity;
            pass(
                ctx,
                &pipelines.advect_velocity,
                &u,
                solid,
                &[&work.velocity[v], &work.color[self.color], &work.source, &work.drive],
                &work.velocity[1 - v],
            );
            self.velocity = 1 - v;
            if viscosity > 0.0 {
                let v = self.velocity;
                pass(ctx, &pipelines.viscosity, &u, solid, &[&work.velocity[v]], &work.velocity[1 - v]);
                self.velocity = 1 - v;
            }
            if vorticity > 0.0 {
                let v = self.velocity;
                pass(ctx, &pipelines.curl, &u, solid, &[&work.velocity[v]], &work.curl);
                pass(ctx, &pipelines.confine, &u, solid, &[&work.velocity[v], &work.curl], &work.velocity[1 - v]);
                self.velocity = 1 - v;
            }
            let v = self.velocity;
            pass(ctx, &pipelines.divergence, &u, solid, &[&work.velocity[v]], &work.divergence);
            for i in 0..iterations {
                u[14] = if i == 0 { WARM_START } else { 1.0 };
                let q = self.pressure;
                pass(ctx, &pipelines.pressure, &u, solid, &[&work.pressure[q], &work.divergence], &work.pressure[1 - q]);
                self.pressure = 1 - q;
            }
            pass(
                ctx,
                &pipelines.project,
                &u,
                solid,
                &[&work.velocity[v], &work.pressure[self.pressure]],
                &work.velocity[1 - v],
            );
            self.velocity = 1 - v;
            let c = self.color;
            pass(
                ctx,
                &pipelines.advect_color,
                &u,
                solid,
                &[&work.velocity[self.velocity], &work.color[c], &work.source],
                &work.color[1 - c],
            );
            self.color = 1 - c;
        }

        let sampler = ctx.sampler().clone();
        ctx.compute(
            &pipelines.show,
            &[
                Binding::Texture(&work.color[self.color].view),
                Binding::Sampler(&sampler),
                Binding::StorageTexture(&output.view),
            ],
            [output.width.div_ceil(8), output.height.div_ceil(8), 1],
        );
        ctx.compute(
            &pipelines.encode,
            &[
                Binding::Uniform(bytemuck::cast_slice(&encode)),
                Binding::Texture(&work.velocity[self.velocity].view),
                Binding::StorageTexture(&work.field.view),
            ],
            [cells.0.div_ceil(8), cells.1.div_ceil(8), 1],
        );
        Ok(OpResult::Image)
    }

    fn gpu_bytes(&self) -> u64 {
        self.work.as_ref().map_or(0, Work::bytes_without_field)
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        let Some(work) = &self.work else { return Vec::new() };
        let textures = vec![("velocity".to_string(), work.field.clone())];
        // The tests also read the staggered velocity and the divergence before projection.
        #[cfg(test)]
        let textures = {
            let mut textures = textures;
            textures.push(("mac".to_string(), work.velocity[self.velocity].clone()));
            textures.push(("divergence".to_string(), work.divergence.clone()));
            textures
        };
        textures
    }
}

operator!("texture.fluid", Fluid);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::Engine;
    use crate::tests::*;
    use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

    fn float(g: &mut History, n: NodeId, p: &str, v: f32) {
        param(g, n, p, ParamValue::Float(v));
    }

    /// A shader source whose pixel is `body` (WGSL expression of `uv`, with `t`).
    fn shader(g: &mut History, body: &str) -> NodeId {
        let s = add_node(g, "texture.shader");
        let code = format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ return {body}; }}");
        param(g, s, "code", ParamValue::Text(code));
        s
    }

    fn evaluate(e: &mut Engine, g: &History, n: NodeId, time: f32) {
        e.evaluate(g.graph(), time, &[n]).unwrap();
        assert_eq!(e.error(n), None);
    }

    /// Evaluates the frames `from..to` of a clock at `rate` frames per second.
    fn run(e: &mut Engine, g: &History, n: NodeId, rate: u32, from: u32, to: u32) {
        for k in from..to {
            evaluate(e, g, n, k as f32 / rate as f32);
        }
    }

    /// RGBA16F texture of a port: width, height, 4 floats per texel.
    fn read(e: &Engine, node: NodeId, port: &str) -> (u32, u32, Vec<f32>) {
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
            for c in data[(y * aligned) as usize..][..row as usize].as_chunks::<2>().0 {
                out.push(crate::f16_to_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        (w, h, out)
    }

    /// Sum of the color (red + green + blue) over the pixels kept by `keep(x, y)` in [0, 1].
    fn ink(e: &Engine, n: NodeId, keep: impl Fn(f32, f32) -> bool) -> f32 {
        let (w, h, v) = read(e, n, "output");
        let mut sum = 0.0;
        for y in 0..h {
            for x in 0..w {
                if keep((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32) {
                    sum += v[((y * w + x) * 4) as usize..][..3].iter().sum::<f32>();
                }
            }
        }
        sum
    }

    fn scene(width: u32, height: u32) -> Option<(TestEngine, History, NodeId)> {
        let mut e = engine()?;
        e.set_resolution(width, height);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.fluid");
        Some((e, g, n))
    }

    #[test]
    fn without_any_input_the_default_jets_are_visible_and_deterministic() {
        let images: Vec<_> = (0..2)
            .filter_map(|_| {
                let (mut e, g, n) = scene(192, 108)?;
                run(&mut e, &g, n, 30, 0, 30);
                Some((e.read_rgba8(n).unwrap(), read(&e, n, "velocity").2))
            })
            .collect();
        let [a, b] = images.as_slice() else { return };
        let lit = a.0.pixels().filter(|p| p.0[..3].iter().any(|&c| c > 40)).count();
        assert!(lit > 500, "{lit} lit pixels");
        assert!(a.0.as_raw() == b.0.as_raw(), "two offline renders differ");
        assert!(a.1 == b.1, "two velocity fields differ");
    }

    #[test]
    fn the_result_is_the_same_at_30_60_and_144_frames_per_second() {
        let images: Vec<_> = [30, 60, 144]
            .iter()
            .filter_map(|&rate| {
                let (mut e, g, n) = scene(160, 90)?;
                run(&mut e, &g, n, rate, 0, rate + 1);
                Some(e.read_rgba8(n).unwrap())
            })
            .collect();
        let [a, b, c] = images.as_slice() else { return };
        for other in [a, c] {
            let worst = b.as_raw().iter().zip(other.as_raw()).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
            assert!(worst <= 2, "difference of {worst} levels between frame rates");
        }
    }

    /// Root mean square of the divergence of the staggered velocity (interior cells).
    fn divergence_rms(w: u32, h: u32, v: &[f32]) -> f32 {
        let at = |x: u32, y: u32, c: usize| v[((y * w + x) * 4) as usize + c];
        let mut sum = 0.0;
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                sum += (at(x + 1, y, 0) - at(x, y, 0) + at(x, y + 1, 1) - at(x, y, 1)).powi(2);
            }
        }
        (sum / ((w - 1) * (h - 1)) as f32).sqrt()
    }

    #[test]
    fn the_projection_reduces_the_divergence() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        int(&mut g, n, "iterations", 80);
        run(&mut e, &g, n, 60, 0, 30);
        let (w, h, before) = read(&e, n, "divergence");
        let before = (before.iter().step_by(4).map(|d| d * d).sum::<f32>() / (w * h) as f32).sqrt();
        let (w, h, v) = read(&e, n, "mac");
        let after = divergence_rms(w, h, &v);
        assert!(before > 1e-3, "no divergence to remove: {before}");
        eprintln!("divergence (RMS): {before:.4} before the projection, {after:.4} after");
        assert!(after < 0.25 * before, "divergence {before} -> {after}");
    }

    #[test]
    fn the_color_is_reasonably_conserved() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        // A blob emitted for half a second, then a black emission; nothing dissipates.
        let blob = "vec4<f32>(vec3<f32>(step(distance(uv, vec2<f32>(0.5, 0.6)), 0.15)), 1.0)";
        let s = shader(&mut g, blob);
        link(&mut g, s, n, "emission");
        float(&mut g, n, "color_dissipation", 0.0);
        float(&mut g, n, "buoyancy", 0.5);
        run(&mut e, &g, n, 60, 0, 30);
        float(&mut g, n, "injection", 0.0);
        run(&mut e, &g, n, 60, 30, 31);
        let before = ink(&e, n, |_, _| true);
        run(&mut e, &g, n, 60, 31, 150);
        let after = ink(&e, n, |_, _| true);
        assert!(before > 50.0, "nothing emitted: {before}");
        let ratio = after / before;
        eprintln!("color: {before:.1} -> {after:.1} (x {ratio:.3})");
        assert!((0.7..1.3).contains(&ratio), "color {before} -> {after} (x {ratio})");
    }

    #[test]
    fn huge_time_steps_and_extreme_settings_stay_finite_and_bounded() {
        for edges in 0..3 {
            let Some((mut e, mut g, n)) = scene(96, 54) else { return };
            // Infinite and huge input values.
            let bad = shader(&mut g, "vec4<f32>(60000.0 / max(uv.x - 0.5, 0.0), -60000.0, 1.0, 1.0)");
            link(&mut g, bad, n, "velocity");
            int(&mut g, n, "edges", edges);
            int(&mut g, n, "velocity_encoding", 3);
            int(&mut g, n, "output_encoding", 3);
            for (name, value) in [("vorticity", 100.0), ("force", 10.0), ("buoyancy", 5.0), ("gravity", -5.0)] {
                float(&mut g, n, name, value);
            }
            for name in ["velocity_dissipation", "color_dissipation"] {
                float(&mut g, n, name, 0.0);
            }
            for k in 0..60 {
                evaluate(&mut e, &g, n, k as f32 * 1000.0);
            }
            for port in ["output", "velocity"] {
                let (_, _, v) = read(&e, n, port);
                assert!(v.iter().all(|x| x.is_finite()), "edges {edges}, {port}: not finite");
                let worst = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert!(worst <= 8.5, "edges {edges}, {port}: {worst}");
            }
        }
    }

    #[test]
    fn obstacles_stop_the_fluid_and_the_color() {
        let Some((mut e, mut g, n)) = scene(160, 90) else { return };
        // A wall across the whole height, ink on its left, a velocity pushing to the right.
        let wall = shader(&mut g, "vec4<f32>(vec3<f32>(step(abs(uv.x - 0.5), 0.04)), 1.0)");
        let paint = shader(&mut g, "vec4<f32>(vec3<f32>(step(abs(uv.x - 0.3), 0.08)), 1.0)");
        let push = shader(&mut g, "vec4<f32>(1.0, 0.0, 0.0, 1.0)");
        link(&mut g, wall, n, "obstacles");
        link(&mut g, paint, n, "emission");
        link(&mut g, push, n, "velocity");
        int(&mut g, n, "velocity_encoding", 3);
        int(&mut g, n, "output_encoding", 3);
        run(&mut e, &g, n, 30, 0, 60);
        assert!(ink(&e, n, |x, _| x < 0.45) > 100.0, "no color left of the wall");
        assert_eq!(ink(&e, n, |x, _| (x - 0.5).abs() < 0.03), 0.0, "color inside the wall");
        assert_eq!(ink(&e, n, |x, _| x > 0.55), 0.0, "color went through the wall");
        let (w, h, v) = read(&e, n, "velocity");
        for y in 0..h {
            let i = ((y * w + w / 2) * 4) as usize;
            assert_eq!(&v[i..i + 2], &[0.0, 0.0], "flow inside the wall at row {y}");
        }
    }

    #[test]
    fn the_velocity_output_follows_the_velocity_input_in_every_encoding() {
        for encoding in 0..4 {
            let Some((mut e, mut g, n)) = scene(128, 72) else { return };
            // Uniform motion of 0.25 heights per second to the right and 0.125 upwards, written
            // in the encoding for a 128 x 72 image by a shader.
            let (vx, vy): (f32, f32) = (0.25, -0.125);
            let uv = (vx * 72.0 / 128.0, vy);
            let rg = match encoding {
                0 => (0.5 + vx / 120.0, 0.5 + vy / 120.0),
                1 => (uv.0 / 60.0 * 8.0 * 128.0, uv.1 / 60.0 * 8.0 * 72.0),
                2 => (uv.0 / 60.0, uv.1 / 60.0),
                _ => uv,
            };
            let s = shader(&mut g, &format!("vec4<f32>({:?}, {:?}, 0.0, 1.0)", rg.0, rg.1));
            let black = shader(&mut g, "vec4<f32>(0.0, 0.0, 0.0, 1.0)");
            link(&mut g, s, n, "velocity");
            link(&mut g, black, n, "emission");
            int(&mut g, n, "velocity_encoding", encoding);
            int(&mut g, n, "output_encoding", 3);
            int(&mut g, n, "edges", 2);
            run(&mut e, &g, n, 60, 0, 90);
            let (w, h, v) = read(&e, n, "velocity");
            let i = ((h / 2 * w + w / 2) * 4) as usize;
            // Velocity grid at half resolution: same aspect, same uv per second.
            let got = (v[i] * w as f32 / h as f32, v[i + 1]);
            assert!((got.0 - vx).abs() < 0.03 && (got.1 - vy).abs() < 0.03, "encoding {encoding}: {got:?}");
        }
    }

    /// The `velocity` output linked to `texture.displace`: the image moves along the flow.
    #[test]
    fn the_velocity_output_drives_displace() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        let push = shader(&mut g, "vec4<f32>(1.0, 0.0, 0.0, 1.0)");
        let ramp = shader(&mut g, "vec4<f32>(uv.x, uv.x, uv.x, 1.0)");
        link(&mut g, push, n, "velocity");
        int(&mut g, n, "velocity_encoding", 3);
        int(&mut g, n, "edges", 2);
        float(&mut g, n, "velocity_scale", 60.0);
        let d = add_node(&mut g, "texture.displace");
        link(&mut g, ramp, d, "input");
        g.apply(Command::Connect { from: (n, "velocity".into()), to: (d, "map".into()) }).unwrap();
        int(&mut g, d, "mode", 1);
        float(&mut g, d, "intensity", 0.5);
        run(&mut e, &g, d, 60, 0, 90);
        assert_eq!(e.error(n), None);
        let (moved, source) = (e.read_rgba8(d).unwrap(), e.read_rgba8(ramp).unwrap());
        let (a, b) = (moved.get_pixel(64, 36).0[0], source.get_pixel(64, 36).0[0]);
        // A motion to the right shows values taken further left, darker on this ramp.
        assert!(a + 10 < b, "displaced {a}, source {b}");
    }

    /// The grids of the simulation are part of the memory of the node, and grow with the grid.
    #[test]
    fn the_simulation_memory_is_counted_and_grows_with_the_grid() {
        let small = {
            let Some((mut e, g, n)) = scene(192, 108) else { return };
            run(&mut e, &g, n, 30, 0, 1);
            node_gpu_bytes(&e, n)
        };
        let large = {
            let Some((mut e, g, n)) = scene(768, 432) else { return };
            run(&mut e, &g, n, 30, 0, 1);
            node_gpu_bytes(&e, n)
        };
        assert!(small > 0 && large > small, "{small} then {large}");
    }

    #[test]
    fn reset_empties_the_simulation_and_restarts_it() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        run(&mut e, &g, n, 60, 0, 20);
        let first = e.read_rgba8(n).unwrap();
        assert!(ink(&e, n, |_, _| true) > 1.0);
        param(&mut g, n, "reset", ParamValue::Bool(true));
        run(&mut e, &g, n, 60, 20, 22);
        assert_eq!(ink(&e, n, |_, _| true), 0.0);
        assert!(read(&e, n, "velocity").2.as_chunks::<4>().0.iter().all(|p| (p[0], p[1]) == (0.5, 0.5)));
        // Released: the same 20 steps as at the start give the same image.
        param(&mut g, n, "reset", ParamValue::Bool(false));
        run(&mut e, &g, n, 60, 22, 42);
        let again = e.read_rgba8(n).unwrap();
        let worst = first.as_raw().iter().zip(again.as_raw()).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        assert!(worst <= 2, "difference of {worst} levels after the reset");
    }

    #[test]
    fn the_simulation_grid_follows_the_scale_and_is_capped() {
        assert_eq!(grid_size(1920, 1080, 0.5), (960, 540));
        assert_eq!(grid_size(8192, 4096, 1.0), (2048, 1024));
        assert_eq!(grid_size(16, 16, 0.05), (8, 8));
        let mut f = Fluid::default();
        assert_eq!(f.take_steps(1.0), MAX_STEPS);
        assert_eq!(f.take_steps(1.0 / 144.0), 0);
        assert_eq!(f.take_steps(1.0 / 30.0), 2);
    }

    /// GPU cost of one frame at 60 fps (one step) in 1080p. See docs/dev/td/fluide.md.
    fn cost(scale: f32, iterations: i32) -> Option<Duration> {
        let mut e = exclusive_engine()?;
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return None;
        }
        e.set_resolution(1920, 1080);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.fluid");
        float(&mut g, n, "scale", scale);
        int(&mut g, n, "iterations", iterations);
        for k in 0..30 {
            e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 30.0 / 60.0, &[n]).unwrap();
        let cost = e.gpu_cost(n).expect("fluid cost measured");
        let ms = cost.as_secs_f64() * 1000.0;
        eprintln!("texture.fluid in 1920x1080, scale {scale}, {iterations} iterations: {ms:.3} ms of GPU");
        Some(cost)
    }

    /// GPU budget in 1080p: depends on what else uses the GPU, so it is not a normal check.
    #[test]
    #[ignore = "GPU speed test, run by hand on an idle GPU: cargo test -p projekt-engine --lib texture_fluid::tests::cost_in -- --ignored --nocapture"]
    fn cost_in_1920x1080() {
        let Some(half) = cost(0.5, 30) else { return };
        cost(0.25, 30);
        cost(0.5, 80);
        cost(1.0, 30);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(half < Duration::from_millis(8), "fluid too slow in 1080p at half resolution: {half:?}");
    }
}
