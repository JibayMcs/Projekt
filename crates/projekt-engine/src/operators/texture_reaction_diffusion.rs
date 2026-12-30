//! `texture.reaction_diffusion`: Gray-Scott model in compute passes.
//!
//! **State.** The concentrations (A, B) of every cell, 32-bit floats in two storage buffers that
//! alternate between read and written. 16-bit textures would lose the small increments of the
//! model.
//!
//! **One step** (time step 1): `A += Da lap(A) - A B^2 + f (1 - A)` and
//! `B += Db lap(B) + A B^2 - (k + f) B`, with a 9-point Laplacian (0.2 on the sides, 0.05 on the
//! diagonals), then both clamped to [0, 1].
//!
//! **Time.** [`RATE`] steps per second times `speed`, whatever the frame rate, at most
//! [`MAX_STEPS`] per evaluation: a slower frame rate drops the excess instead of spiraling.
//! See docs/dev/td/reaction-diffusion.md.

use crate::bindings::{Binding, BindingKind};
use crate::compute::ComputePipeline;
use crate::{Context, GpuState, OpResult, Operator, operator};

/// Simulation steps per second at speed 1.
const RATE: f64 = 600.0;
/// Steps of one evaluation at most: speed 4 at 30 frames per second.
const MAX_STEPS: u32 = 80;
/// Largest side of the simulation grid, in cells.
const MAX_SIDE: f32 = 2048.0;
/// Feed and kill of the presets 1 to 5: coral, spots, maze, waves, mitosis.
const PRESETS: [(f32, f32); 5] = [(0.0545, 0.062), (0.030, 0.062), (0.029, 0.057), (0.018, 0.047), (0.0367, 0.0649)];

/// Per evaluation: the inputs brought to the simulation grid, `drive = (seed luminance, feed
/// offset, kill offset, 0)` with offsets in [-1, 1].
/// u.grid = (W, H, seed linked, modulation linked).
const PREPARE: &str = r#"
struct U { grid: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var seed: texture_2d<f32>;
@group(0) @binding(2) var modulation: texture_2d<f32>;
@group(0) @binding(3) var<storage, read_write> drive: array<vec4<f32>>;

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
    let uv = (vec2<f32>(id.xy) + 0.5) / u.grid.xy;
    var out = vec4<f32>(0.0);
    if (u.grid.z > 0.5) {
        let s = read(seed, uv);
        out.x = clamp(dot(s.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) * clamp(s.a, 0.0, 1.0), 0.0, 1.0);
    }
    if (u.grid.w > 0.5) {
        let m = read(modulation, uv);
        let offset = clamp((m.rg - vec2<f32>(0.5)) * 2.0, vec2<f32>(-1.0), vec2<f32>(1.0));
        out.y = offset.x;
        out.z = offset.y;
    }
    drive[id.y * cells.x + id.x] = out;
}
"#;

/// Starting state: random blobs (or the seed input), over the current state when `keep` is set.
/// u.grid = (W, H, random seed, keep), u.more = (blobs, 0, 0, 0).
const INIT: &str = r#"
struct U { grid: vec4<f32>, more: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> drive: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> src: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> dst: array<vec2<f32>>;

const BLOBS: u32 = 40u;

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn rand01(v: u32) -> f32 {
    return f32(pcg(v) >> 8u) / 16777216.0;
}

@compute @workgroup_size(8, 8)
fn init(@builtin(global_invocation_id) id: vec3<u32>) {
    let cells = vec2<u32>(u.grid.xy);
    if (id.x >= cells.x || id.y >= cells.y) {
        return;
    }
    let i = id.y * cells.x + id.x;
    let base = pcg(u32(u.grid.z));
    var state = vec2<f32>(1.0, 0.0);
    if (u.grid.w > 0.5) {
        state = src[i];
    }
    if (u.more.x > 0.5) {
        let x = vec2<f32>(id.xy) + 0.5;
        for (var k = 0u; k < BLOBS; k++) {
            let h = pcg(base + k);
            let center = vec2<f32>(rand01(h), rand01(h + 1u)) * u.grid.xy;
            let radius = max(3.0, u.grid.y * (0.012 + 0.018 * rand01(h + 2u)));
            // Shortest distance on the torus.
            var d = x - center;
            d -= u.grid.xy * round(d / u.grid.xy);
            if (dot(d, d) < radius * radius) {
                // The noise breaks the symmetry: waves and dividing cells need it.
                state = vec2<f32>(0.5, 0.25 + 0.5 * rand01(base ^ (i * 2654435761u)));
                break;
            }
        }
    }
    let lum = drive[i].x;
    state = vec2<f32>(min(state.x, 1.0 - 0.5 * lum), max(state.y, 0.5 * lum));
    dst[i] = state;
}
"#;

/// One step. u.grid = (W, H, closed edges, seed injection per step),
/// u.rates = (feed, kill, diffusion A, diffusion B), u.more = (feed modulation, kill modulation).
const STEP: &str = r#"
struct U { grid: vec4<f32>, rates: vec4<f32>, more: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> drive: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> src: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> dst: array<vec2<f32>>;

@compute @workgroup_size(8, 8)
fn step_state(@builtin(global_invocation_id) id: vec3<u32>) {
    let cells = vec2<u32>(u.grid.xy);
    if (id.x >= cells.x || id.y >= cells.y) {
        return;
    }
    let closed = u.grid.z > 0.5;
    let last = cells - vec2<u32>(1u);
    // Neighbors: clamped (no flow through a closed edge) or wrapped.
    let l = select(select(id.x - 1u, last.x, id.x == 0u), select(id.x - 1u, 0u, id.x == 0u), closed);
    let r = select(select(id.x + 1u, 0u, id.x == last.x), min(id.x + 1u, last.x), closed);
    let t = select(select(id.y - 1u, last.y, id.y == 0u), select(id.y - 1u, 0u, id.y == 0u), closed);
    let b = select(select(id.y + 1u, 0u, id.y == last.y), min(id.y + 1u, last.y), closed);
    let w = cells.x;
    let row = id.y * w;
    let i = row + id.x;
    let c = src[i];
    let lap = 0.2 * (src[row + l] + src[row + r] + src[t * w + id.x] + src[b * w + id.x])
        + 0.05 * (src[t * w + l] + src[t * w + r] + src[b * w + l] + src[b * w + r]) - c;
    let d = drive[i];
    let feed = clamp(u.rates.x + d.y * u.more.x, 0.0, 0.1);
    let kill = clamp(u.rates.y + d.z * u.more.y, 0.0, 0.1);
    let reaction = c.x * c.y * c.y;
    var next = vec2<f32>(
        c.x + u.rates.z * lap.x - reaction + feed * (1.0 - c.x),
        c.y + u.rates.w * lap.y + reaction - (kill + feed) * c.y,
    );
    next.y += u.grid.w * d.x * (1.0 - next.y);
    dst[i] = clamp(next, vec2<f32>(0.0), vec2<f32>(1.0));
}
"#;

/// Output, upscaled from the simulation grid. u.grid = (W, H, raw, closed edges).
const SHOW: &str = r#"
struct U { grid: vec4<f32>, color_a: vec4<f32>, color_b: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> src: array<vec2<f32>>;
@group(0) @binding(2) var dest: texture_storage_2d<FORMAT, write>;

fn cell(p: vec2<i32>) -> vec2<f32> {
    let n = vec2<i32>(u.grid.xy);
    var q = clamp(p, vec2<i32>(0), n - vec2<i32>(1));
    if (u.grid.w < 0.5) {
        q = ((p % n) + n) % n;
    }
    return src[u32(q.y * n.x + q.x)];
}

@compute @workgroup_size(8, 8)
fn show(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let q = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(g) * u.grid.xy - 0.5;
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let v = mix(
        mix(cell(i), cell(i + vec2<i32>(1, 0)), f.x),
        mix(cell(i + vec2<i32>(0, 1)), cell(i + vec2<i32>(1, 1)), f.x),
        f.y,
    );
    var color = vec4<f32>(v, 0.0, 1.0);
    if (u.grid.z < 0.5) {
        color = mix(u.color_a, u.color_b, smoothstep(0.08, 0.3, v.y));
    }
    textureStore(dest, vec2<i32>(id.xy), color);
}
"#;

/// Size of the simulation grid for an output of `w x h` pixels.
fn grid_size(w: u32, h: u32, scale: f32) -> (u32, u32) {
    let scale = scale.clamp(0.05, 1.0).min(MAX_SIDE / w.max(h) as f32);
    let side = |n: u32| ((n as f32 * scale).round() as u32).max(8);
    (side(w), side(h))
}

struct Pipelines {
    prepare: std::rc::Rc<ComputePipeline>,
    init: std::rc::Rc<ComputePipeline>,
    step: std::rc::Rc<ComputePipeline>,
    show: std::rc::Rc<ComputePipeline>,
}

impl Pipelines {
    fn get(ctx: &mut Context<'_>) -> Result<Self, String> {
        use BindingKind::{Storage, Texture, Uniform};
        let read = Storage { read_only: true };
        let write = Storage { read_only: false };
        let prepare = ctx.compute_pipeline(
            "texture.reaction_diffusion.prepare",
            "prepare",
            &[Uniform, Texture, Texture, write],
            || PREPARE.into(),
        )?;
        let init =
            ctx.compute_pipeline("texture.reaction_diffusion.init", "init", &[Uniform, read, read, write], || INIT.into())?;
        let step = ctx.compute_pipeline("texture.reaction_diffusion.step", "step_state", &[Uniform, read, read, write], || {
            STEP.into()
        })?;
        let format = ctx.output_format();
        let name = match format {
            wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
            _ => "rgba16float",
        };
        let show = ctx.compute_pipeline(
            &format!("texture.reaction_diffusion.show.{name}"),
            "show",
            &[Uniform, read, BindingKind::StorageTexture(format)],
            || SHOW.replace("FORMAT", name),
        )?;
        Ok(Self { prepare, init, step, show })
    }
}

#[derive(Default)]
struct ReactionDiffusion {
    state: GpuState,
    /// Grid and random seed of the current state (`None`: no state yet).
    started: Option<((u32, u32), i32)>,
    /// Index of the current state in the pair of buffers.
    current: usize,
    /// Steps due and not simulated yet.
    pending: f64,
    /// The `seed` input was linked at the previous evaluation.
    seeded: bool,
    /// Bytes of the storage buffers of the states and of the drive, as last evaluated.
    gpu_bytes: u64,
}

impl ReactionDiffusion {
    /// Steps to simulate for `dt` more seconds. The tolerance absorbs the rounding of times.
    fn take_steps(&mut self, dt: f32, speed: f32) -> u32 {
        self.pending += f64::from(dt.max(0.0)) * RATE * f64::from(speed);
        let due = (self.pending + 0.05).floor().max(0.0);
        if due > f64::from(MAX_STEPS) {
            // Too long a frame: the excess is dropped.
            self.pending = 0.0;
            MAX_STEPS
        } else {
            self.pending -= due;
            due as u32
        }
    }
}

/// Buffer names of the two states.
const STATES: [&str; 2] = ["state.0", "state.1"];

impl Operator for ReactionDiffusion {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn gpu_bytes(&self) -> u64 {
        self.gpu_bytes
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipelines = Pipelines::get(ctx)?;
        let p = &ctx.params;
        let cells = grid_size(output.width, output.height, p.float("scale"));
        let preset = p.int("preset").clamp(0, PRESETS.len() as i32);
        let (feed, kill) = match preset {
            0 => (p.float("feed").clamp(0.0, 0.1), p.float("kill").clamp(0.0, 0.1)),
            n => PRESETS[n as usize - 1],
        };
        let rates = [feed, kill, p.float("diffusion_a").clamp(0.0, 1.2), p.float("diffusion_b").clamp(0.0, 1.2)];
        let speed = p.float("speed").clamp(0.0, 4.0);
        let closed = flag(p.int("edges") == 1);
        let random_seed = p.int("random_seed").clamp(0, 100_000);
        let reset = p.bool("reset");
        let modulation_amounts = [p.float("feed_modulation").max(0.0), p.float("kill_modulation").max(0.0)];
        let raw = flag(p.int("output_mode") == 1);
        let (color_a, color_b) = (p.color("color_a"), p.color("color_b"));

        let seed_linked = ctx.texture("seed").is_some();
        let fresh = reset || self.started != Some((cells, random_seed));
        // The seed input has just been unlinked: the random seeds are added to the state, which
        // may well be empty.
        let restamp = !fresh && self.seeded && !seed_linked;
        self.seeded = seed_linked;
        let steps = if fresh {
            self.pending = 0.0;
            self.started = Some((cells, random_seed));
            0
        } else {
            self.take_steps(ctx.dt, speed)
        };

        let count = u64::from(cells.0) * u64::from(cells.1);
        // Owned handles, so that the state is not borrowed while the passes are encoded.
        let states = STATES.map(|name| self.state.storage_buffer(ctx.device, name, count * 8).0.clone());
        let drive = self.state.storage_buffer(ctx.device, "drive", count * 16).0.clone();
        self.gpu_bytes = [&states[0], &states[1], &drive].into_iter().map(|b| b.size()).sum();

        let groups = [cells.0.div_ceil(8), cells.1.div_ceil(8), 1];
        let (w, h) = (cells.0 as f32, cells.1 as f32);
        if fresh || restamp || steps > 0 {
            let u = [w, h, flag(seed_linked), flag(ctx.texture("modulation").is_some())];
            let (s, m) = (ctx.view_or_empty("seed"), ctx.view_or_empty("modulation"));
            ctx.compute(
                &pipelines.prepare,
                &[
                    Binding::Uniform(bytemuck::cast_slice(&u)),
                    Binding::Texture(&s),
                    Binding::Texture(&m),
                    Binding::Storage(&drive),
                ],
                groups,
            );
        }
        if fresh || restamp {
            let u: [f32; 8] = [w, h, random_seed as f32, flag(restamp), flag(!seed_linked), 0.0, 0.0, 0.0];
            let from = self.current;
            ctx.compute(
                &pipelines.init,
                &[
                    Binding::Uniform(bytemuck::cast_slice(&u)),
                    Binding::Storage(&drive),
                    Binding::Storage(&states[from]),
                    Binding::Storage(&states[1 - from]),
                ],
                groups,
            );
            self.current = 1 - from;
        }

        let injection = if seed_linked { 0.05 } else { 0.0 };
        let u: [f32; 12] = [
            w, h, closed, injection,
            rates[0], rates[1], rates[2], rates[3],
            modulation_amounts[0], modulation_amounts[1], 0.0, 0.0,
        ];
        for _ in 0..steps {
            let from = self.current;
            ctx.compute(
                &pipelines.step,
                &[
                    Binding::Uniform(bytemuck::cast_slice(&u)),
                    Binding::Storage(&drive),
                    Binding::Storage(&states[from]),
                    Binding::Storage(&states[1 - from]),
                ],
                groups,
            );
            self.current = 1 - from;
        }

        let show: [[f32; 4]; 3] = [[w, h, raw, closed], color_a, color_b];
        ctx.compute(
            &pipelines.show,
            &[
                Binding::Uniform(bytemuck::cast_slice(&show)),
                Binding::Storage(&states[self.current]),
                Binding::StorageTexture(&output.view),
            ],
            [output.width.div_ceil(8), output.height.div_ceil(8), 1],
        );
        Ok(OpResult::Image)
    }
}

/// Boolean as a shader uniform.
fn flag(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

operator!("texture.reaction_diffusion", ReactionDiffusion);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::Engine;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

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
            // One submission per frame is waited for, so that long runs do not pile up.
            e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
    }

    /// RGBA16F output: 4 floats per texel.
    fn read(e: &Engine, node: NodeId) -> Vec<f32> {
        let t = e.port_texture(node, "output").expect("output texture");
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
        out
    }

    /// Concentrations of B of a node in raw output.
    fn b_of(e: &Engine, n: NodeId) -> Vec<f32> {
        read(e, n).iter().skip(1).step_by(4).copied().collect()
    }

    /// Share of the cells where the pattern is present.
    fn covered(b: &[f32]) -> f32 {
        b.iter().filter(|&&b| b > 0.15).count() as f32 / b.len() as f32
    }

    fn mean_difference(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32
    }

    /// A node in raw output, simulated at full resolution.
    fn scene(width: u32, height: u32) -> Option<(TestEngine, History, NodeId)> {
        let mut e = engine()?;
        e.set_resolution(width, height);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.reaction_diffusion");
        float(&mut g, n, "scale", 1.0);
        int(&mut g, n, "output_mode", 1);
        Some((e, g, n))
    }

    #[test]
    fn the_pattern_grows_from_a_single_seed() {
        let Some((mut e, mut g, n)) = scene(128, 128) else { return };
        let dot = shader(&mut g, "vec4<f32>(vec3<f32>(step(distance(uv, vec2<f32>(0.5)), 0.05)), 1.0)");
        link(&mut g, dot, n, "seed");
        run(&mut e, &g, n, 30, 0, 2);
        // The seed is only injected while the source shows it.
        let black = shader(&mut g, "vec4<f32>(0.0, 0.0, 0.0, 1.0)");
        g.apply(projekt_graph::Command::Disconnect { from: (dot, "output".into()), to: (n, "seed".into()) }).unwrap();
        link(&mut g, black, n, "seed");
        let start = covered(&b_of(&e, n));
        run(&mut e, &g, n, 30, 2, 150);
        let end = covered(&b_of(&e, n));
        eprintln!("coverage from a single seed: {start:.3} -> {end:.3}");
        assert!(start > 0.0 && start < 0.05, "seed {start}");
        assert!(end > 4.0 * start, "the pattern did not grow: {start} -> {end}");
    }

    #[test]
    fn the_five_presets_stay_alive_and_differ() {
        let mut images = Vec::new();
        for preset in 1..=5 {
            let Some((mut e, mut g, n)) = scene(192, 108) else { return };
            int(&mut g, n, "preset", preset);
            run(&mut e, &g, n, 30, 0, 300);
            let before = b_of(&e, n);
            run(&mut e, &g, n, 30, 300, 450);
            let b = b_of(&e, n);
            let share = covered(&b);
            let mean = b.iter().sum::<f32>() / b.len() as f32;
            let deviation = (b.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / b.len() as f32).sqrt();
            let motion = mean_difference(&before, &b);
            eprintln!("preset {preset}: coverage {share:.3}, deviation {deviation:.3}, motion over 5 s {motion:.4}");
            assert!(share > 0.02, "preset {preset} died: coverage {share}");
            assert!(deviation > 0.05, "preset {preset} is uniform: deviation {deviation}");
            images.push(b);
        }
        for i in 0..images.len() {
            for j in i + 1..images.len() {
                let d = mean_difference(&images[i], &images[j]);
                assert!(d > 0.03, "presets {} and {} look alike: {d}", i + 1, j + 1);
            }
        }
    }

    #[test]
    fn the_speed_does_not_depend_on_the_frame_rate() {
        for speed in [1.0, 4.0] {
            let images: Vec<_> = [30, 60, 120]
                .iter()
                .filter_map(|&rate| {
                    let (mut e, mut g, n) = scene(128, 72)?;
                    float(&mut g, n, "speed", speed);
                    run(&mut e, &g, n, rate, 0, 3 * rate + 1);
                    Some(b_of(&e, n))
                })
                .collect();
            let [a, b, c] = images.as_slice() else { return };
            for other in [a, c] {
                let d = mean_difference(b, other);
                assert!(d < 0.005, "speed {speed}: mean difference {d} between frame rates");
            }
        }
    }

    #[test]
    fn two_offline_renders_are_identical_and_the_random_seed_matters() {
        let images: Vec<_> = [7, 7, 8]
            .iter()
            .filter_map(|&seed| {
                let (mut e, mut g, n) = scene(128, 72)?;
                int(&mut g, n, "random_seed", seed);
                e.set_offline(true);
                run(&mut e, &g, n, 30, 0, 60);
                Some(read(&e, n))
            })
            .collect();
        let [a, b, c] = images.as_slice() else { return };
        assert!(a == b, "two offline renders differ");
        assert!(mean_difference(a, c) > 0.01, "the random seed changes nothing");
    }

    #[test]
    fn extreme_settings_and_inputs_stay_finite_and_bounded() {
        for edges in 0..2 {
            let Some((mut e, mut g, n)) = scene(96, 54) else { return };
            // Infinite and huge input values.
            let bad = shader(&mut g, "vec4<f32>(60000.0 / max(uv.x - 0.5, 0.0), -60000.0, 1.0, 1.0)");
            link(&mut g, bad, n, "seed");
            link(&mut g, bad, n, "modulation");
            int(&mut g, n, "preset", 0);
            int(&mut g, n, "edges", edges);
            let extremes = [("feed", 0.1), ("kill", 0.0), ("diffusion_a", 1.2), ("diffusion_b", 1.2), ("speed", 4.0)];
            for (name, value) in extremes.into_iter().chain([("feed_modulation", 0.05), ("kill_modulation", 0.02)]) {
                float(&mut g, n, name, value);
            }
            for k in 0..20 {
                evaluate(&mut e, &g, n, k as f32 * 1000.0);
            }
            let v = read(&e, n);
            assert!(v.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)), "edges {edges}: out of bounds");
        }
    }

    #[test]
    fn the_modulation_input_varies_the_pattern_across_the_image() {
        let Some((mut e, mut g, n)) = scene(192, 108) else { return };
        // Kill raised to its maximum on the right half: the coral dies there.
        let ramp = shader(&mut g, "vec4<f32>(0.5, step(0.5, uv.x), 0.0, 1.0)");
        link(&mut g, ramp, n, "modulation");
        int(&mut g, n, "edges", 1);
        float(&mut g, n, "kill_modulation", 0.012);
        run(&mut e, &g, n, 30, 0, 240);
        let b = b_of(&e, n);
        let half = |right: bool| {
            covered(&b.iter().enumerate().filter(|(i, _)| (i % 192 >= 96) == right).map(|(_, &b)| b).collect::<Vec<_>>())
        };
        assert!(half(false) > 4.0 * half(true), "left {}, right {}", half(false), half(true));
    }

    /// The state buffers are part of the memory of the node, and grow with the grid.
    #[test]
    fn the_state_buffers_are_counted_and_grow_with_the_grid() {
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
    fn reset_brings_back_the_starting_state() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        run(&mut e, &g, n, 30, 0, 1);
        let start = read(&e, n);
        assert!(covered(&b_of(&e, n)) > 0.0, "no seed at the start");
        run(&mut e, &g, n, 30, 1, 60);
        let evolved = read(&e, n);
        assert!(mean_difference(&start, &evolved) > 0.01, "no evolution");
        param(&mut g, n, "reset", ParamValue::Bool(true));
        run(&mut e, &g, n, 30, 60, 63);
        assert!(read(&e, n) == start, "reset does not restore the start");
        param(&mut g, n, "reset", ParamValue::Bool(false));
        run(&mut e, &g, n, 30, 63, 122);
        assert!(mean_difference(&read(&e, n), &evolved) < 0.005, "the replay differs");
    }

    #[test]
    fn the_two_colors_are_used() {
        let Some((mut e, mut g, n)) = scene(128, 72) else { return };
        int(&mut g, n, "output_mode", 0);
        param(&mut g, n, "color_a", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, n, "color_b", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        run(&mut e, &g, n, 30, 0, 30);
        let v = read(&e, n);
        let pixels = v.as_chunks::<4>().0;
        assert!(pixels.iter().any(|p| p[0] > 0.99 && p[2] < 0.01), "no background color");
        assert!(pixels.iter().any(|p| p[2] > 0.99 && p[0] < 0.01), "no pattern color");
    }

    #[test]
    fn the_grid_and_the_steps_are_capped() {
        assert_eq!(grid_size(1920, 1080, 0.5), (960, 540));
        assert_eq!(grid_size(8192, 4096, 1.0), (2048, 1024));
        assert_eq!(grid_size(16, 16, 0.05), (8, 8));
        let mut r = ReactionDiffusion::default();
        assert_eq!(r.take_steps(1.0, 1.0), MAX_STEPS);
        assert_eq!(r.take_steps(1.0 / 30.0, 4.0), MAX_STEPS);
        assert_eq!(r.take_steps(1.0 / 120.0, 1.0), 5);
        assert_eq!(r.take_steps(1.0 / 30.0, 1.0), 20);
        assert_eq!(r.take_steps(1.0, 0.0), 0);
    }

    /// GPU cost of one frame at 60 fps (10 steps at speed 1) in 1080p.
    /// See docs/dev/td/reaction-diffusion.md.
    fn cost(scale: f32, speed: f32) -> Option<Duration> {
        let mut e = exclusive_engine()?;
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return None;
        }
        e.set_resolution(1920, 1080);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.reaction_diffusion");
        float(&mut g, n, "scale", scale);
        float(&mut g, n, "speed", speed);
        run(&mut e, &g, n, 60, 0, 31);
        let cost = e.gpu_cost(n).expect("cost measured");
        let ms = cost.as_secs_f64() * 1000.0;
        eprintln!("texture.reaction_diffusion in 1920x1080, scale {scale}, speed {speed}: {ms:.3} ms of GPU");
        Some(cost)
    }

    #[test]
    fn cost_in_1920x1080() {
        let Some(half) = cost(0.5, 1.0) else { return };
        cost(0.5, 4.0);
        cost(1.0, 1.0);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(half < Duration::from_millis(8), "too slow in 1080p at half resolution: {half:?}");
    }
}
