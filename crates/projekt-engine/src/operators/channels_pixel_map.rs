//! `channels.pixel_map`: reads an image at N points (along a line, on a grid, or from a list)
//! and publishes the channels `r1`, `g1`, `b1`, `r2`... in the order of the points, ready for
//! `output.dmx`. Values are the linear ones of the texture, without clamping.
//!
//! A compute pass gathers the N pixels into a small buffer, copied into a ring of staging
//! buffers and mapped asynchronously: rendering never waits, the channels lag by one or two
//! frames (the previous values stay published meanwhile).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::bindings::{Binding, BindingKind};
use crate::{Context, OpResult, Operator, Params, operator};

/// Largest number of points of a node.
pub const MAX_POINTS: usize = 2048;
/// Staging buffers in flight.
const RING: usize = 3;
/// Threads of a workgroup of the shader.
const GROUP_SIZE: u32 = 64;

const SAMPLE: &str = r#"
@group(0) @binding(0) var input: texture_2d<f32>;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> colors: array<vec4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= arrayLength(&points)) {
        return;
    }
    let size = textureDimensions(input);
    let p = min(vec2<u32>(points[i] * vec2<f32>(size)), size - vec2<u32>(1u));
    colors[i] = textureLoad(input, vec2<i32>(p), 0);
}
"#;

/// Points of a list written `x,y; x,y` (or one per line), coordinates from 0 to 1.
pub fn parse_points(text: &str) -> Result<Vec<[f32; 2]>, String> {
    text.split([';', '\n'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .take(MAX_POINTS)
        .map(|item| {
            let values: Option<Vec<f32>> = item
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|v| !v.is_empty())
                .map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect();
            match values.as_deref() {
                Some([x, y]) => Ok([x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)]),
                _ => Err(projekt_i18n::t!("node.channels.pixel_map.error.position", item = item)),
            }
        })
        .collect()
}

/// `count` points at the centers of as many equal parts of the segment.
pub fn line(start: [f32; 2], end: [f32; 2], count: usize) -> Vec<[f32; 2]> {
    (0..count)
        .map(|i| {
            let t = (i as f32 + 0.5) / count as f32;
            [start[0] + (end[0] - start[0]) * t, start[1] + (end[1] - start[1]) * t]
        })
        .collect()
}

/// Cell centers of a grid in the rectangle, row by row from the top. With `serpentine`, every
/// other row runs from right to left, as LED matrices are often wired.
pub fn grid(origin: [f32; 2], extent: [f32; 2], columns: usize, rows: usize, serpentine: bool) -> Vec<[f32; 2]> {
    (0..columns * rows)
        .take(MAX_POINTS)
        .map(|i| {
            let (row, mut column) = (i / columns, i % columns);
            if serpentine && row % 2 == 1 {
                column = columns - 1 - column;
            }
            [
                origin[0] + extent[0] * (column as f32 + 0.5) / columns as f32,
                origin[1] + extent[1] * (row as f32 + 0.5) / rows as f32,
            ]
        })
        .collect()
}

fn points(params: &Params<'_>) -> Result<Vec<[f32; 2]>, String> {
    let size = |id: &str| params.int(id).clamp(1, MAX_POINTS as i32) as usize;
    match params.int("layout") {
        1 => Ok(grid(
            [params.float("x"), params.float("y")],
            [params.float("width"), params.float("height")],
            size("columns"),
            size("rows"),
            params.bool("serpentine"),
        )),
        2 => parse_points(&params.text("positions")),
        _ => Ok(line(params.vec2("start"), params.vec2("end"), size("count"))),
    }
}

enum Slot {
    Free,
    /// Copy encoded during the current evaluation, not yet submitted.
    Encoded(u64),
    /// Mapping requested; the flag becomes 1 (ready) or 2 (failed).
    Mapping(u64, Arc<AtomicU8>),
}

struct Gpu {
    points: wgpu::Buffer,
    colors: wgpu::Buffer,
    staging: Vec<wgpu::Buffer>,
    slots: Vec<Slot>,
}

impl Gpu {
    fn new(device: &wgpu::Device, count: usize) -> Self {
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let size = count as u64 * 16;
        Self {
            points: buffer("projekt.pixel_map.points", count as u64 * 8, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            colors: buffer("projekt.pixel_map.colors", size, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC),
            staging: (0..RING)
                .map(|_| buffer("projekt.pixel_map.staging", size, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST))
                .collect(),
            slots: (0..RING).map(|_| Slot::Free).collect(),
        }
    }
}

#[derive(Default)]
struct PixelMap {
    gpu: Option<Gpu>,
    /// Points uploaded to `gpu`.
    points: Vec<[f32; 2]>,
    /// Number of the last copy encoded.
    sequence: u64,
    /// Sequence number and channels of the most recent result read back.
    latest: Option<(u64, Vec<(String, f32)>)>,
}

impl PixelMap {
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
            let state = flag.load(Ordering::Acquire);
            if state == 0 {
                continue;
            }
            if state == 1 {
                if let Ok(view) = buffer.slice(..).get_mapped_range() {
                    if self.latest.as_ref().is_none_or(|(old, _)| *n > *old) {
                        let channels = view
                            .chunks_exact(16)
                            .enumerate()
                            .flat_map(|(i, pixel)| {
                                let color: [f32; 4] = bytemuck::pod_read_unaligned(pixel);
                                ["r", "g", "b"].into_iter().zip(color).map(move |(c, v)| (format!("{c}{}", i + 1), v))
                            })
                            .collect();
                        self.latest = Some((*n, channels));
                    }
                }
                buffer.unmap();
            }
            *slot = Slot::Free;
        }
    }
}

impl Operator for PixelMap {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if ctx.texture("input").is_none() {
            return Err(projekt_i18n::t!("engine.operator.no_texture_output"));
        }
        let points = points(&ctx.params)?;
        if points.is_empty() {
            return Ok(OpResult::Channels(Vec::new()));
        }
        self.collect(ctx.device);
        let pipeline = ctx.compute_pipeline(
            "channels.pixel_map",
            "main",
            &[BindingKind::Texture, BindingKind::Storage { read_only: true }, BindingKind::Storage { read_only: false }],
            || SAMPLE.to_string(),
        )?;
        // New buffers when the number of points changes: the results in flight are dropped.
        if self.gpu.is_none() || self.points.len() != points.len() {
            self.gpu = Some(Gpu::new(ctx.device, points.len()));
            self.points.clear();
            self.latest = None;
        }
        let Some(gpu) = self.gpu.as_mut() else { return Ok(OpResult::Channels(Vec::new())) };
        if self.points != points {
            ctx.queue.write_buffer(&gpu.points, 0, bytemuck::cast_slice(&points));
            self.points = points;
        }
        let input = ctx.view_or_empty("input");
        ctx.compute(
            &pipeline,
            &[Binding::Texture(&input), Binding::Storage(&gpu.points), Binding::Storage(&gpu.colors)],
            [(self.points.len() as u32).div_ceil(GROUP_SIZE), 1, 1],
        );
        // Copy into a free staging buffer; with none free (the GPU is late) skip this frame.
        if let Some(i) = gpu.slots.iter().position(|s| matches!(s, Slot::Free)) {
            self.sequence += 1;
            ctx.encoder.copy_buffer_to_buffer(&gpu.colors, 0, &gpu.staging[i], 0, gpu.colors.size());
            gpu.slots[i] = Slot::Encoded(self.sequence);
        }
        Ok(OpResult::Channels(self.latest.as_ref().map(|(_, c)| c.clone()).unwrap_or_default()))
    }

    fn info(&self) -> Option<String> {
        (!self.points.is_empty()).then(|| projekt_i18n::t!("node.channels.pixel_map.info.points", count = self.points.len()))
    }
}

operator!("channels.pixel_map", PixelMap);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    #[test]
    fn layouts() {
        assert_eq!(line([0.0, 0.5], [1.0, 0.5], 2), [[0.25, 0.5], [0.75, 0.5]]);
        assert_eq!(grid([0.0, 0.0], [1.0, 1.0], 2, 2, false), [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]]);
        assert_eq!(grid([0.0, 0.0], [1.0, 1.0], 2, 2, true)[2..], [[0.75, 0.75], [0.25, 0.75]]);
        assert_eq!(grid([0.0, 0.0], [1.0, 1.0], 100, 100, false).len(), MAX_POINTS);
        assert_eq!(parse_points("0,0; 0.5 1\n 2,-1;").unwrap(), [[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]]);
        assert!(parse_points("0.5").is_err());
        assert!(parse_points("a,b").is_err());
    }

    /// Evaluates until the expected channels come back (the readback is asynchronous).
    fn run(e: &mut crate::Engine, g: &History, n: NodeId, expected: &[f32]) {
        let mut got = Vec::new();
        for frame in 0..200 {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            got = e.channels(n).iter().map(|(_, v)| *v).collect::<Vec<_>>();
            if got.len() == expected.len() && got.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("expected {expected:?}, got {got:?}");
    }

    #[test]
    fn points_are_read_from_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.shader");
        // Left half red, right half blue.
        param(
            &mut g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { if (uv.x < 0.5) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); } return vec4<f32>(0.0, 0.0, 1.0, 1.0); }"
                    .into(),
            ),
        );
        let n = add_node(&mut g, "channels.pixel_map");
        link(&mut g, s, n, "input");
        int(&mut g, n, "count", 2);
        run(&mut e, &g, n, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        let names: Vec<&str> = e.channels(n).iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["r1", "g1", "b1", "r2", "g2", "b2"]);
        // A list of positions, with the points in the other order.
        int(&mut g, n, "layout", 2);
        param(&mut g, n, "positions", ParamValue::Text("0.9,0.5; 0.1,0.5; 1,1".into()));
        run(&mut e, &g, n, &[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    }
}
