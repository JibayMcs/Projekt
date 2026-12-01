//! `texture.to_channels`: analyzes a rectangle of an image and publishes channels `r`, `g`,
//! `b` (mean color), `luma` (mean luminance), `max_luma`, `max_x`, `max_y` (brightest
//! pixel, normalized position of its center).
//!
//! The reduction runs entirely on the GPU: a first compute pass reduces the region into
//! [`GROUPS`] partial results (sum of colors, brightest pixel), a second pass in a single
//! workgroup merges them into 32 bytes. Only these 32 bytes travel to the CPU, copied into
//! a ring of staging buffers and mapped asynchronously: rendering never waits, the
//! channels lag by one or two frames (the previous results stay published meanwhile).
//! The optional smoothing is a one-pole low-pass filter driven by `dt`, so it does not
//! depend on the frame rate.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::bindings::{Binding, BindingKind};
use crate::{Context, OpResult, Operator, Params, operator};

/// Workgroups of the first pass (and threads of the second one).
const GROUPS: u32 = 64;
/// Staging buffers in flight.
const RING: usize = 3;
/// Bytes of a result: two `vec4<f32>`.
const RESULT_SIZE: u64 = 32;
const NAMES: [&str; 7] = ["r", "g", "b", "luma", "max_luma", "max_x", "max_y"];

const REDUCE: &str = r#"
@group(0) @binding(0) var<uniform> region: vec4<u32>;
@group(0) @binding(1) var input: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> partial: array<vec4<f32>>;

var<workgroup> sums: array<vec3<f32>, 256>;
var<workgroup> best: array<f32, 256>;
var<workgroup> best_index: array<u32, 256>;

fn better(l: f32, i: u32, other_l: f32, other_i: u32) -> bool {
    return l > other_l || (l == other_l && i < other_i);
}

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) li: u32, @builtin(workgroup_id) wg: vec3<u32>) {
    let size = region.zw - region.xy;
    let count = size.x * size.y;
    var sum = vec3<f32>(0.0);
    var max_l = -3.0e38;
    var max_i = 0xffffffffu;
    var i = wg.x * 256u + li;
    while (i < count) {
        let p = vec2<i32>(vec2<u32>(region.x + i % size.x, region.y + i / size.x));
        let c = textureLoad(input, p, 0).rgb;
        sum += c;
        let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
        if (better(l, i, max_l, max_i)) {
            max_l = l;
            max_i = i;
        }
        i += 256u * 64u;
    }
    sums[li] = sum;
    best[li] = max_l;
    best_index[li] = max_i;
    workgroupBarrier();
    for (var s = 128u; s > 0u; s = s >> 1u) {
        if (li < s) {
            sums[li] += sums[li + s];
            if (better(best[li + s], best_index[li + s], best[li], best_index[li])) {
                best[li] = best[li + s];
                best_index[li] = best_index[li + s];
            }
        }
        workgroupBarrier();
    }
    if (li == 0u) {
        partial[wg.x * 2u] = vec4<f32>(sums[0], best[0]);
        partial[wg.x * 2u + 1u] = vec4<f32>(bitcast<f32>(best_index[0]), 0.0, 0.0, 0.0);
    }
}
"#;

const MERGE: &str = r#"
@group(0) @binding(0) var<uniform> region: vec4<u32>;
@group(0) @binding(1) var<storage, read_write> partial: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> result: array<vec4<f32>>;

var<workgroup> sums: array<vec3<f32>, 64>;
var<workgroup> best: array<f32, 64>;
var<workgroup> best_index: array<u32, 64>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) li: u32) {
    let a = partial[li * 2u];
    sums[li] = a.xyz;
    best[li] = a.w;
    best_index[li] = bitcast<u32>(partial[li * 2u + 1u].x);
    workgroupBarrier();
    for (var s = 32u; s > 0u; s = s >> 1u) {
        if (li < s) {
            sums[li] += sums[li + s];
            let l = best[li + s];
            let i = best_index[li + s];
            if (l > best[li] || (l == best[li] && i < best_index[li])) {
                best[li] = l;
                best_index[li] = i;
            }
        }
        workgroupBarrier();
    }
    if (li == 0u) {
        let size = region.zw - region.xy;
        let count = f32(size.x * size.y);
        let i = best_index[0];
        let x = f32(region.x + i % size.x) + 0.5;
        let y = f32(region.y + i / size.x) + 0.5;
        result[0] = vec4<f32>(sums[0] / count, best[0]);
        result[1] = vec4<f32>(x, y, 0.0, 0.0);
    }
}
"#;

/// Pixel rectangle `[x0, y0, x1, y1)` (at least one pixel) of the normalized region.
fn pixel_region(params: &Params<'_>, width: u32, height: u32) -> [u32; 4] {
    let axis = |origin: f32, extent: f32, size: u32| {
        let s = size as f32;
        let start = ((origin.clamp(0.0, 1.0) * s).floor() as u32).min(size - 1);
        let end = (((origin + extent).clamp(0.0, 1.0) * s).ceil() as u32).clamp(start + 1, size);
        (start, end)
    };
    let (x0, x1) = axis(params.float("x"), params.float("width"), width);
    let (y0, y1) = axis(params.float("y"), params.float("height"), height);
    [x0, y0, x1, y1]
}

enum Slot {
    Free,
    /// Copy encoded during the current evaluation, not yet submitted.
    Encoded(u64),
    /// Mapping requested; the flag becomes 1 (ready) or 2 (failed).
    Mapping(u64, Arc<AtomicU8>),
}

struct Gpu {
    partial: wgpu::Buffer,
    result: wgpu::Buffer,
    staging: Vec<wgpu::Buffer>,
    slots: Vec<Slot>,
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        Self {
            partial: buffer("projekt.to_channels.partial", u64::from(GROUPS) * 32, wgpu::BufferUsages::STORAGE),
            result: buffer("projekt.to_channels.result", RESULT_SIZE, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC),
            staging: (0..RING)
                .map(|_| buffer("projekt.to_channels.staging", RESULT_SIZE, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST))
                .collect(),
            slots: (0..RING).map(|_| Slot::Free).collect(),
        }
    }
}

#[derive(Default)]
struct ToChannels {
    gpu: Option<Gpu>,
    /// Number of the last copy encoded.
    sequence: u64,
    /// Sequence number and values of the most recent result read back.
    latest: Option<(u64, [f32; 7])>,
    smoothed: Option<[f32; 7]>,
    /// Region (pixels) and size of the input, to turn the result into channels.
    size: (u32, u32),
}

impl ToChannels {
    /// Requests the mapping of the copies submitted since the last evaluation, then collects
    /// the finished ones.
    fn collect(&mut self, device: &wgpu::Device) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        for (slot, buffer) in gpu.slots.iter_mut().zip(&gpu.staging) {
            if let Slot::Encoded(n) = *slot {
                let flag = Arc::new(AtomicU8::new(0));
                let done = flag.clone();
                buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| done.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
                *slot = Slot::Mapping(n, flag);
            }
        }
        let _ = device.poll(wgpu::PollType::Poll);
        for (slot, buffer) in gpu.slots.iter_mut().zip(&gpu.staging) {
            let Slot::Mapping(n, flag) = &*slot else { continue };
            match flag.load(Ordering::Acquire) {
                0 => {}
                state => {
                    if state == 1 {
                        let data: Option<[f32; 8]> =
                            buffer.slice(..).get_mapped_range().ok().map(|view| bytemuck::pod_read_unaligned(&view));
                        buffer.unmap();
                        if let (Some(data), true) = (data, self.latest.is_none_or(|(old, _)| *n > old)) {
                            // result[0] = (mean rgb, max luma), result[1] = (max x, max y) in pixels.
                            let (w, h) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
                            let luma = data[0] * 0.2126 + data[1] * 0.7152 + data[2] * 0.0722;
                            self.latest = Some((*n, [data[0], data[1], data[2], luma, data[3], data[4] / w, data[5] / h]));
                        }
                    }
                    *slot = Slot::Free;
                }
            }
        }
    }
}

impl Operator for ToChannels {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let (width, height) = ctx.texture("input").map(|t| (t.width, t.height)).ok_or_else(|| projekt_i18n::t!("engine.operator.no_texture_output"))?;
        self.collect(ctx.device);
        self.size = (width, height);
        let region = pixel_region(&ctx.params, width, height);
        let reduce = ctx.compute_pipeline(
            "texture.to_channels.reduce",
            "main",
            &[BindingKind::Uniform, BindingKind::Texture, BindingKind::Storage { read_only: false }],
            || REDUCE.to_string(),
        )?;
        let merge = ctx.compute_pipeline(
            "texture.to_channels.merge",
            "main",
            &[BindingKind::Uniform, BindingKind::Storage { read_only: false }, BindingKind::Storage { read_only: false }],
            || MERGE.to_string(),
        )?;
        let gpu = self.gpu.get_or_insert_with(|| Gpu::new(ctx.device));
        let input = ctx.view_or_empty("input");
        ctx.compute(
            &reduce,
            &[Binding::Uniform(bytemuck::bytes_of(&region)), Binding::Texture(&input), Binding::Storage(&gpu.partial)],
            [GROUPS, 1, 1],
        );
        ctx.compute(
            &merge,
            &[Binding::Uniform(bytemuck::bytes_of(&region)), Binding::Storage(&gpu.partial), Binding::Storage(&gpu.result)],
            [1, 1, 1],
        );
        // Copy into a free staging buffer; with none free (the GPU is late) skip this frame.
        if let Some(i) = gpu.slots.iter().position(|s| matches!(s, Slot::Free)) {
            self.sequence += 1;
            ctx.encoder.copy_buffer_to_buffer(&gpu.result, 0, &gpu.staging[i], 0, RESULT_SIZE);
            gpu.slots[i] = Slot::Encoded(self.sequence);
        }
        let Some((_, raw)) = self.latest else {
            return Ok(OpResult::Channels(Vec::new()));
        };
        let tau = ctx.params.float("smoothing").max(0.0);
        let alpha = if tau > 0.0 { 1.0 - (-ctx.dt / tau).exp() } else { 1.0 };
        let smoothed = match self.smoothed {
            Some(previous) if tau > 0.0 => std::array::from_fn(|i| previous[i] + (raw[i] - previous[i]) * alpha),
            _ => raw,
        };
        self.smoothed = Some(smoothed);
        Ok(OpResult::Channels(NAMES.iter().zip(smoothed).map(|(n, v)| (n.to_string(), v)).collect()))
    }
}

operator!("texture.to_channels", ToChannels);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn source(g: &mut History, code: &str) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(g, s, "code", ParamValue::Text(code.into()));
        s
    }

    /// Evaluates until the first results come back (the readback is asynchronous).
    fn run(e: &mut crate::Engine, g: &History, n: NodeId) -> Vec<(String, f32)> {
        for frame in 0..200 {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            let c = e.channels(n);
            if !c.is_empty() {
                return c.to_vec();
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("no result read back");
    }

    fn get(c: &[(String, f32)], name: &str) -> f32 {
        c.iter().find(|(k, _)| k == name).unwrap().1
    }

    fn near(a: f32, b: f32, tolerance: f32) {
        assert!((a - b).abs() < tolerance, "{a} != {b}");
    }

    #[test]
    fn mean_of_a_constant_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = source(&mut g, "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(0.25, 0.5, 0.75, 1.0); }");
        let n = add_node(&mut g, "texture.to_channels");
        link(&mut g, s, n, "input");
        let c = run(&mut e, &g, n);
        near(get(&c, "r"), 0.25, 1e-3);
        near(get(&c, "g"), 0.5, 1e-3);
        near(get(&c, "b"), 0.75, 1e-3);
        near(get(&c, "luma"), 0.25 * 0.2126 + 0.5 * 0.7152 + 0.75 * 0.0722, 1e-3);
    }

    #[test]
    fn region_mean_and_brightest_pixel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Left half red, right half dark blue, a white pixel at (40, 10) of the 64x36 image.
        let s = source(
            &mut g,
            "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
             if (abs(uv.x - 40.5 / 64.0) < 0.4 / 64.0 && abs(uv.y - 10.5 / 36.0) < 0.4 / 36.0) { return vec4<f32>(4.0, 4.0, 4.0, 1.0); } \
             if (uv.x < 0.5) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); } \
             return vec4<f32>(0.0, 0.0, 0.5, 1.0); }",
        );
        let n = add_node(&mut g, "texture.to_channels");
        link(&mut g, s, n, "input");
        // Left half, rows 18 to 36: no bright pixel inside.
        param(&mut g, n, "width", ParamValue::Float(0.5));
        param(&mut g, n, "y", ParamValue::Float(0.5));
        param(&mut g, n, "height", ParamValue::Float(0.5));
        let c = run(&mut e, &g, n);
        near(get(&c, "r"), 1.0, 1e-3);
        near(get(&c, "b"), 0.0, 1e-3);
        near(get(&c, "max_luma"), 0.2126, 1e-3);
        // Whole image: the brightest pixel is the white one.
        param(&mut g, n, "x", ParamValue::Float(0.0));
        param(&mut g, n, "y", ParamValue::Float(0.0));
        param(&mut g, n, "width", ParamValue::Float(1.0));
        param(&mut g, n, "height", ParamValue::Float(1.0));
        let mut c = Vec::new();
        for frame in 0..30 {
            e.evaluate(g.graph(), 1.0 + frame as f32 / 60.0, &[n]).unwrap();
            c = e.channels(n).to_vec();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        near(get(&c, "max_luma"), 4.0, 1e-2);
        near(get(&c, "max_x"), 40.5 / 64.0, 1e-3);
        near(get(&c, "max_y"), 10.5 / 36.0, 1e-3);
    }

    #[test]
    fn smoothing_does_not_depend_on_the_frame_rate() {
        // One second of a step from 0 to 1 through the same filter at 30 and 144 frames per second.
        let tau = 0.5f32;
        let run = |fps: f32| {
            let mut value = 0.0f32;
            for _ in 0..fps as u32 {
                value += (1.0 - value) * (1.0 - (-(1.0 / fps) / tau).exp());
            }
            value
        };
        near(run(30.0), run(144.0), 1e-4);
    }
}
