//! `texture.time_cache`: circular buffer of past frames on the GPU (Time Machine / Cache TOP).
//!
//! Each new evaluation instant records the input into the next slot of the ring (resampled to
//! the cache resolution). The output is the frame from `delay` frames ago, blended between the
//! two nearest frames when `interpolate` is set. With a `delay_map` linked, the delay of each
//! pixel is the map luminance times `delay` (slit-scan, echoes): the output is then the sum,
//! over the stored frames, of each frame weighted by how close it is to the pixel delay, one
//! accumulation pass per stored frame. `freeze` stops the recording.

use crate::{Context, Operator, OpResult, NodeTexture, Params, Uniforms, header, operator};
use projekt_graph::TextureFormat;

const COPY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(input, smp, in.uv, 0.0);
}
"#;

const BLEND: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return mix(textureSampleLevel(a, smp, in.uv, 0.0), textureSampleLevel(b, smp, in.uv, 0.0), u.p.x);
}
"#;

// u.p.x = frames back of `frame`, u.p.y = maximum delay (frames), u.p.z = interpolate (0/1),
// u.p.w = first pass (0/1).
const ACCUMULATE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let m = textureSampleLevel(delay_map, smp, in.uv, 0.0);
    let lum = clamp(dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let d = min(lum * u.q.x, u.p.y);
    var w = 0.0;
    if u.p.z > 0.5 {
        w = max(0.0, 1.0 - abs(d - u.p.x));
    } else if round(d) == u.p.x {
        w = 1.0;
    }
    var acc = vec4<f32>(0.0);
    if u.p.w < 0.5 {
        acc = textureSampleLevel(previous, smp, in.uv, 0.0);
    }
    return acc + w * textureSampleLevel(frame, smp, in.uv, 0.0);
}
"#;

#[derive(Default)]
struct TimeCache {
    ring: Vec<NodeTexture>,
    /// Slot of the newest frame.
    head: usize,
    /// Frames recorded so far (at most `ring.len()`).
    count: usize,
    last_time: Option<f32>,
    /// Ping-pong textures of the per-pixel accumulation.
    work: Vec<NodeTexture>,
}

impl TimeCache {
    /// Slot of the frame recorded `back` frames ago.
    fn slot(&self, back: usize) -> usize {
        (self.head + self.ring.len() - back % self.ring.len()) % self.ring.len()
    }

    fn bytes(&self) -> u64 {
        self.ring.iter().map(|t| u64::from(t.width) * u64::from(t.height) * bytes_per_pixel(t.format)).sum()
    }
}

fn bytes_per_pixel(f: TextureFormat) -> u64 {
    match f {
        TextureFormat::Rgba16Float => 8,
        TextureFormat::Rgba8 => 4,
    }
}

/// Size of the cache for `frames` frames of `scale` times `width` x `height`.
fn cache_size(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let s = scale.clamp(0.1, 1.0);
    (((width as f32 * s).round() as u32).max(1), ((height as f32 * s).round() as u32).max(1))
}

impl Operator for TimeCache {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn info(&self) -> Option<String> {
        let (w, h) = self.ring.first().map_or((0, 0), |t| (t.width, t.height));
        let mib = self.bytes() as f64 / (1024.0 * 1024.0);
        Some(projekt_i18n::t!(
            "node.texture.time_cache.info",
            frames = self.count,
            capacity = self.ring.len(),
            size = format!("{w}x{h}"),
            memory = format!("{mib:.1}")
        ))
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let frames = ctx.params.int("frames").clamp(2, 128) as usize;
        let (cw, ch) = cache_size(output.width, output.height, ctx.params.float("cache_scale"));
        let same = |t: &NodeTexture| (t.width, t.height, t.format) == (cw, ch, output.format);
        if self.ring.len() != frames || !self.ring.iter().all(same) {
            self.ring = (0..frames).map(|_| ctx.create_texture(cw, ch, output.format)).collect();
            self.head = 0;
            self.count = 0;
            self.last_time = None;
        }

        let copy = ctx.pipeline("texture.time_cache.copy", &["input"], || format!("{}{}", header(&["input"]), COPY))?;
        let input = ctx.view_or_empty("input");
        let new_instant = self.last_time != Some(ctx.time);
        if (new_instant && !ctx.params.bool("freeze")) || self.count == 0 {
            if self.count > 0 {
                self.head = (self.head + 1) % frames;
            }
            ctx.draw(&copy, &self.ring[self.head].view, &Uniforms::default(), &[&input]);
            self.count = (self.count + 1).min(frames);
            self.last_time = Some(ctx.time);
        }

        let max_delay = (self.count - 1) as f32;
        let delay = ctx.params.float("delay").clamp(0.0, max_delay.max(0.0));
        let interpolate = ctx.params.bool("interpolate");

        if ctx.texture("delay_map").is_none() {
            let blend = ctx.pipeline("texture.time_cache.blend", &["a", "b"], || format!("{}{}", header(&["a", "b"]), BLEND))?;
            let d = if interpolate { delay } else { delay.round() };
            let (newer, older) = (d.floor() as usize, (d.ceil() as usize).min(self.count - 1));
            let (a, b) = (self.slot(newer), self.slot(older));
            let t = d - d.floor();
            ctx.draw(&blend, &output.view, &Uniforms::p([t, 0.0, 0.0, 0.0]), &[&self.ring[a].view, &self.ring[b].view]);
            return Ok(OpResult::Image);
        }

        // Per-pixel delay: one accumulation pass per stored frame, the last into the output.
        let accumulate = ctx.pipeline("texture.time_cache.accumulate", &["previous", "frame", "delay_map"], || {
            format!("{}{}", header(&["previous", "frame", "delay_map"]), ACCUMULATE)
        })?;
        if self.work.len() != 2 || !self.work.iter().all(|t| (t.width, t.height, t.format) == (output.width, output.height, output.format)) {
            self.work = (0..2).map(|_| ctx.create_texture(output.width, output.height, output.format)).collect();
        }
        let map = ctx.view_or_empty("delay_map");
        let passes = self.count;
        for k in 0..passes {
            let last = k + 1 == passes;
            // Targets alternate so that the last pass lands in the output.
            let target = if last { &output.view } else { &self.work[(passes - 1 - k) % 2].view };
            // Never the target; ignored by the shader on the first pass.
            let previous = &self.work[(passes - k) % 2].view;
            let mut u = Uniforms::p([k as f32, max_delay, f32::from(u8::from(interpolate)), f32::from(u8::from(k == 0))]);
            u.q[0] = delay;
            ctx.draw(&accumulate, target, &u, &[previous, &self.ring[self.slot(k)].view, &map]);
        }
        Ok(OpResult::Image)
    }
}

operator!("texture.time_cache", TimeCache);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn red(e: &crate::Engine, n: projekt_graph::NodeId, x: u32) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(x, 10).0[0]
    }

    fn color(g: &mut History, n: projekt_graph::NodeId, r: f32) {
        param(g, n, "color", ParamValue::Color([r, 0.0, 0.0, 1.0]));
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
}
