//! `texture.time_cache`: circular buffer of past frames on the GPU (Time Machine / Cache TOP).
//!
//! Each new evaluation instant records the input into the next layer of a texture array (the
//! ring, resampled to the cache resolution). The output is the frame from `delay` frames ago,
//! blended between the two nearest frames when `interpolate` is set. With a `delay_map` linked,
//! the delay of each pixel is the map luminance times `delay` (slit-scan, echoes): each pixel
//! reads its own two frames in a single pass, whatever the number of stored frames. `freeze`
//! stops the recording. The ring is bounded by `memory_limit`: beyond it the node reports an
//! error instead of allocating.

use crate::{Context, NodeTextureArray, OpResult, Operator, Params, Uniforms, header, operator};
use projekt_graph::TextureFormat;

const COPY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(input, smp, in.uv, 0.0);
}
"#;

// The ring is a texture array (binding 2), the delay map a 2D texture (binding 3).
// u.p.x = frames in the ring, u.p.y = slot of the newest frame, u.p.z = interpolate (0/1),
// u.p.w = maximum delay (frames). u.q.x = delay, u.q.y = 1 when a delay map is linked.
const GATHER: &str = r#"
@group(0) @binding(2) var ring: texture_2d_array<f32>;
@group(0) @binding(3) var delay_map: texture_2d<f32>;

fn frame(back: f32, uv: vec2<f32>) -> vec4<f32> {
    let n = i32(u.p.x);
    let slot = (i32(u.p.y) - i32(back) + n) % n;
    return textureSampleLevel(ring, smp, uv, slot, 0.0);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    var d = u.q.x;
    if u.q.y > 0.5 {
        let m = textureSampleLevel(delay_map, smp, in.uv, 0.0);
        let lum = clamp(dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
        d = min(lum * u.q.x, u.p.w);
    }
    if u.p.z < 0.5 {
        d = round(d);
    }
    let older = min(floor(d) + 1.0, u.p.w);
    return mix(frame(floor(d), in.uv), frame(older, in.uv), d - floor(d));
}
"#;

const MIB: f64 = 1024.0 * 1024.0;

#[derive(Default)]
struct TimeCache {
    ring: Option<NodeTextureArray>,
    /// Slot of the newest frame.
    head: usize,
    /// Frames recorded so far (at most the number of layers).
    count: usize,
    last_time: Option<f32>,
}

impl TimeCache {
    /// Memory held by the ring, in bytes.
    fn bytes(&self) -> u64 {
        self.ring.as_ref().map_or(0, |r| {
            r.layers.len() as u64 * u64::from(r.width) * u64::from(r.height) * bytes_per_pixel(r.format)
        })
    }
}

fn bytes_per_pixel(f: TextureFormat) -> u64 {
    match f {
        TextureFormat::Rgba16Float => 8,
        TextureFormat::Rgba8 => 4,
    }
}

/// Size of the cache for an output of `width` x `height` at `scale` of it.
fn cache_size(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let s = scale.clamp(0.1, 1.0);
    (((width as f32 * s).round() as u32).max(1), ((height as f32 * s).round() as u32).max(1))
}

impl Operator for TimeCache {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn info(&self) -> Option<String> {
        let (w, h) = self.ring.as_ref().map_or((0, 0), |r| (r.width, r.height));
        let capacity = self.ring.as_ref().map_or(0, |r| r.layers.len());
        let mib = self.bytes() as f64 / MIB;
        Some(projekt_i18n::t!(
            "node.texture.time_cache.info",
            frames = self.count,
            capacity = capacity,
            size = format!("{w}x{h}"),
            memory = format!("{mib:.1}")
        ))
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let frames = ctx.params.int("frames").clamp(2, 128) as usize;
        let (cw, ch) = cache_size(output.width, output.height, ctx.params.float("cache_scale"));
        let limit_mb = ctx.params.int("memory_limit").max(1) as u64;
        let needed = frames as u64 * u64::from(cw) * u64::from(ch) * bytes_per_pixel(output.format);
        if needed > limit_mb * 1024 * 1024 {
            self.ring = None;
            return Err(projekt_i18n::t!(
                "node.texture.time_cache.error.memory",
                frames = frames,
                size = format!("{cw}x{ch}"),
                memory = format!("{:.0}", needed as f64 / MIB),
                limit = limit_mb
            ));
        }
        let max_side = ctx.device.limits().max_texture_dimension_2d;
        if cw > max_side || ch > max_side {
            self.ring = None;
            return Err(projekt_i18n::t!("node.texture.time_cache.error.size", size = format!("{cw}x{ch}"), max = max_side));
        }

        let fits = self.ring.as_ref().is_some_and(|r| {
            (r.width, r.height, r.format, r.layers.len()) == (cw, ch, output.format, frames)
        });
        if !fits {
            self.ring = Some(ctx.create_texture_array(cw, ch, frames as u32, output.format));
            self.head = 0;
            self.count = 0;
            self.last_time = None;
        }

        let copy = ctx.pipeline("texture.time_cache.copy", &["input"], || format!("{}{}", header(&["input"]), COPY))?;
        let gather = ctx.pipeline_dims(
            "texture.time_cache.gather",
            &[wgpu::TextureViewDimension::D2Array, wgpu::TextureViewDimension::D2],
            || format!("{}{}", header(&[]), GATHER),
        )?;
        let input = ctx.view_or_empty("input");
        let ring = self.ring.as_ref().expect("ring allocated above");
        let new_instant = self.last_time != Some(ctx.time);
        if (new_instant && !ctx.params.bool("freeze")) || self.count == 0 {
            if self.count > 0 {
                self.head = (self.head + 1) % frames;
            }
            ctx.draw(&copy, &ring.layers[self.head], &Uniforms::default(), &[&input]);
            self.count = (self.count + 1).min(frames);
            self.last_time = Some(ctx.time);
        }

        let max_delay = (self.count - 1) as f32;
        let delay = ctx.params.float("delay").clamp(0.0, max_delay.max(0.0));
        let interpolate = ctx.params.bool("interpolate");
        let has_map = ctx.texture("delay_map").is_some();
        let map = ctx.view_or_empty("delay_map");
        let uniforms = Uniforms {
            p: [frames as f32, self.head as f32, f32::from(u8::from(interpolate)), max_delay],
            q: [delay, f32::from(u8::from(has_map)), 0.0, 0.0],
            ..Default::default()
        };
        ctx.draw(&gather, &output.view, &uniforms, &[&ring.view, &map]);
        Ok(OpResult::Image)
    }
}

operator!("texture.time_cache", TimeCache);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::Duration;

    fn red(e: &crate::Engine, n: projekt_graph::NodeId, x: u32) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(x, 10).0[0]
    }

    fn color(g: &mut History, n: projekt_graph::NodeId, r: f32) {
        param(g, n, "color", ParamValue::Color([r, 0.0, 0.0, 1.0]));
    }

    fn square(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.color");
        param(g, s, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        s
    }

    #[test]
    fn a_delay_of_one_frame_returns_the_previous_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let t = add_node(&mut g, "texture.time_cache");
        link(&mut g, c, t, "input");
        param(&mut g, t, "delay", ParamValue::Float(1.0));
        param(&mut g, t, "cache_scale", ParamValue::Float(1.0));
        let values = [0.2, 0.4, 0.6, 0.8];
        for (i, v) in values.into_iter().enumerate() {
            color(&mut g, c, v);
            e.evaluate(g.graph(), i as f32, &[t]).unwrap();
            // Before the second frame exists, the delay is clamped to the only frame.
            let expected = values[i.saturating_sub(1)];
            assert!(approx_eq(red(&e, t, 10), (expected * 255.0).round() as u8), "frame {i}");
        }
        assert!(e.info(t).is_some_and(|s| s.contains("Mo")), "{:?}", e.info(t));
    }

    #[test]
    fn freeze_stops_the_recording_and_fractional_delay_blends() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let t = add_node(&mut g, "texture.time_cache");
        link(&mut g, c, t, "input");
        param(&mut g, t, "cache_scale", ParamValue::Float(1.0));
        color(&mut g, c, 0.2);
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        color(&mut g, c, 0.6);
        e.evaluate(g.graph(), 1.0, &[t]).unwrap();
        param(&mut g, t, "delay", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 1.0, &[t]).unwrap();
        assert!(red(&e, t, 10).abs_diff(102) <= 2, "{}", red(&e, t, 10));
        param(&mut g, t, "freeze", ParamValue::Bool(true));
        color(&mut g, c, 1.0);
        e.evaluate(g.graph(), 2.0, &[t]).unwrap();
        assert!(red(&e, t, 10).abs_diff(102) <= 2, "frozen: {}", red(&e, t, 10));
    }

    /// Left half of the map black (no delay), right half white (full delay).
    #[test]
    fn a_delay_map_gives_each_pixel_its_own_delay() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let map = add_node(&mut g, "texture.gradient");
        let t = add_node(&mut g, "texture.time_cache");
        link(&mut g, c, t, "input");
        link(&mut g, map, t, "delay_map");
        param(&mut g, t, "delay", ParamValue::Float(2.0));
        param(&mut g, t, "cache_scale", ParamValue::Float(1.0));
        let values = [0.2, 0.4, 0.6, 0.8];
        for (i, v) in values.into_iter().enumerate() {
            color(&mut g, c, v);
            e.evaluate(g.graph(), i as f32, &[t]).unwrap();
        }
        let left = red(&e, t, 1);
        let right = red(&e, t, 62);
        // The gradient goes from dark to light: the left is close to the newest frame (0.8),
        // the right close to the frame 2 back (0.4).
        assert!(left > right, "left {left}, right {right}");
        assert!(left >= 190 && right <= 125, "left {left}, right {right}");
    }

    /// 128 frames at full UHD resolution need about 8.5 GB: beyond the default limit, so the node
    /// reports it instead of allocating.
    #[test]
    fn a_cache_beyond_the_memory_limit_is_refused() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let t = add_node(&mut g, "texture.time_cache");
        link(&mut g, c, t, "input");
        e.set_resolution(3840, 2160);
        param(&mut g, t, "frames", ParamValue::Int(128));
        param(&mut g, t, "cache_scale", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert!(e.error(t).is_some_and(|m| m.contains("2048")), "{:?}", e.error(t));
    }

    /// Cost of the per-pixel delay in UHD, through the GPU timestamps (the same measure as the
    /// Performance panel). Skipped without timestamp queries.
    #[test]
    fn delay_map_cost_in_uhd() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return;
        }
        e.set_resolution(3840, 2160);
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let map = add_node(&mut g, "texture.gradient");
        let t = add_node(&mut g, "texture.time_cache");
        link(&mut g, s, t, "input");
        link(&mut g, map, t, "delay_map");
        param(&mut g, t, "frames", ParamValue::Int(64));
        param(&mut g, t, "cache_scale", ParamValue::Float(0.5));
        param(&mut g, t, "delay", ParamValue::Float(63.0));
        let o = add_node(&mut g, "output.screen");
        link(&mut g, t, o, "input");
        for i in 0..30 {
            param(&mut g, t, "delay", ParamValue::Float(63.0 - i as f32 * 0.01));
            e.evaluate(g.graph(), i as f32, &[o]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 30.0, &[o]).unwrap();
        let cost = e.gpu_cost(t).expect("time cache cost measured");
        eprintln!("texture.time_cache with delay map in 3840x2160: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(cost < Duration::from_millis(16), "time cache too slow in UHD: {cost:?}");
    }
}
