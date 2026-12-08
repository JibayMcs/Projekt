//! `channels.to_texture`: draws channels as a texture.
//!
//! Layouts: one column per channel (current values), or a scrolling history of `history`
//! samples covering `window` seconds, one horizontal band per channel. Displays: bars, curve, or
//! raw values (the value in `r`, `g` and `b`, alpha 1, for shaders: no normalization).
//!
//! The values are uploaded to a small half-float data texture (one texel per value, `width` x
//! `bands`) and drawn by a fullscreen pass at the node's resolution (`tex_*` parameters). The
//! history advances by one sample every `window / history` seconds of accumulated `dt` (several
//! samples when a frame lasts longer, holding the current value), so the speed of the scroll does
//! not depend on the frame rate. Nothing waits for the GPU.

use crate::{Context, OpResult, Operator, Params, Uniforms, header, operator};

const FRAGMENT: &str = r#"
fn load(x: i32, band: i32, w: i32) -> f32 {
    return textureLoad(data, vec2<i32>(clamp(x, 0, w - 1), band), 0).r;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // p = (width, bands, display, layout), q = (min, max, thickness, 0), r = color
    let w = i32(u.p.x);
    let h = i32(u.p.y);
    let display = i32(u.p.z);
    let span = u.q.y - u.q.x;
    let range = select(span, 1.0, abs(span) < 1e-9);
    let band_pos = in.uv.y * f32(h);
    let band = min(i32(floor(band_pos)), h - 1);
    let ly = 1.0 - (band_pos - f32(band));
    let fx = in.uv.x * f32(w);
    let i0 = min(i32(floor(fx)), w - 1);
    if (display == 2) {
        let v = load(i0, band, w);
        return vec4<f32>(v, v, v, 1.0);
    }
    var on = 0.0;
    if (display == 0) {
        let n = clamp((load(i0, band, w) - u.q.x) / range, 0.0, 1.0);
        on = select(0.0, 1.0, ly <= n);
        // A small gap between the bars of the columns.
        if (u.p.w < 0.5) {
            let f = fx - floor(fx);
            on = on * select(1.0, 0.0, f < 0.06 || f > 0.94);
        }
    } else {
        let s = fx - 0.5;
        let ia = i32(floor(s));
        let t = s - floor(s);
        let v = mix(load(ia, band, w), load(ia + 1, band, w), t);
        let n = clamp((v - u.q.x) / range, 0.0, 1.0);
        let half = 0.5 * u.q.z;
        on = 1.0 - smoothstep(half, half + 0.5 / max(f32(h) * u.globals.z, 1.0) + 0.002, abs(ly - n));
    }
    return vec4<f32>(u.r.rgb, u.r.a) * on;
}
"#;

#[derive(Default)]
struct ToTexture {
    /// Names of the drawn channels and history length they were allocated for.
    names: Vec<String>,
    /// History of each channel, oldest first (scrolling layout only).
    history: Vec<Vec<f32>>,
    /// Seconds accumulated towards the next history sample.
    pending: f32,
    data: Option<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
}

/// Half-float bits of `x` (round to nearest, overflow to infinity, subnormals flushed).
pub(crate) fn half_bits(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x7f_ffff;
    if exponent == 0xff {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    let e = exponent - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = (mantissa | 0x80_0000) >> (14 - e);
        return sign | ((m + 1) >> 1) as u16;
    }
    let rounded = (((e as u32) << 10) | (mantissa >> 13)) + ((mantissa >> 12) & 1);
    sign | rounded as u16
}

/// Names of the drawn channels: the `channels` list (spaces, commas, semicolons) or, when empty,
/// all the channels of the input.
fn selected(p: Params<'_>, available: &[(String, f32)]) -> Result<Vec<(String, f32)>, String> {
    let wanted = p.text("channels");
    let names: Vec<&str> = wanted.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|n| !n.is_empty()).collect();
    if names.is_empty() {
        return Ok(available.to_vec());
    }
    names
        .iter()
        .map(|n| {
            available
                .iter()
                .find(|(k, _)| k == n)
                .cloned()
                .ok_or_else(|| projekt_i18n::t!("engine.channels.to_texture.channel_missing", channel = *n))
        })
        .collect()
}

impl ToTexture {
    /// Updates the history with the current values and returns the data to upload:
    /// `(width, bands, values)`, the values band by band.
    fn data(&mut self, p: Params<'_>, dt: f32, current: &[(String, f32)]) -> (u32, u32, Vec<f32>) {
        if p.int("layout") == 0 {
            self.history.clear();
            return (current.len() as u32, 1, current.iter().map(|(_, v)| *v).collect());
        }
        let n = p.int("history").clamp(2, 2048) as usize;
        let names: Vec<String> = current.iter().map(|(k, _)| k.clone()).collect();
        if names != self.names || self.history.first().is_none_or(|h| h.len() != n) {
            self.names = names;
            self.history = current.iter().map(|(_, v)| vec![*v; n]).collect();
            self.pending = 0.0;
        }
        let interval = (p.float("window") / n as f32).max(1e-6);
        self.pending += dt.max(0.0);
        let pushes = ((self.pending / interval) as usize).min(n);
        self.pending = (self.pending - pushes as f32 * interval).min(interval);
        for _ in 0..pushes {
            for (h, (_, v)) in self.history.iter_mut().zip(current) {
                h.remove(0);
                h.push(*v);
            }
        }
        (n as u32, current.len() as u32, self.history.iter().flatten().copied().collect())
    }
}

impl Operator for ToTexture {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("layout") == 1
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let p = ctx.params;
        let current = selected(p, ctx.channels("input"))?;
        if current.is_empty() {
            return Err(projekt_i18n::t!("engine.channels.to_texture.no_channels"));
        }
        let (width, bands, values) = self.data(p, ctx.dt, &current);
        if self.data.as_ref().is_none_or(|d| (d.2, d.3) != (width, bands)) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.channels_data"),
                size: wgpu::Extent3d { width, height: bands, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.data = Some((texture, view, width, bands));
        }
        let (texture, view, ..) = self.data.as_ref().unwrap();
        let bytes: Vec<u8> = values
            .iter()
            .flat_map(|v| {
                let v = half_bits(if v.is_finite() { *v } else { 0.0 });
                let one = half_bits(1.0);
                [v, v, v, one].into_iter().flat_map(u16::to_le_bytes)
            })
            .collect();
        ctx.queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(bands) },
            wgpu::Extent3d { width, height: bands, depth_or_array_layers: 1 },
        );
        let pipeline = ctx.pipeline("channels.to_texture", &["data"], || format!("{}{}", header(&["data"]), FRAGMENT))?;
        let uniforms = Uniforms {
            p: [width as f32, bands as f32, p.int("display") as f32, p.int("layout") as f32],
            q: [p.float("min"), p.float("max"), p.float("thickness"), 0.0],
            r: p.color("color"),
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
            ..Default::default()
        };
        let view = view.clone();
        ctx.draw(&pipeline, &output.view, &uniforms, &[&view]);
        Ok(OpResult::Image)
    }
}

operator!("channels.to_texture", ToTexture);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Constant node (`a = 1; b = 0.5` style text) feeding a `channels.to_texture`.
    fn setup(g: &mut History, channels: &str) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text(channels.into()));
        let n = add_node(g, "channels.to_texture");
        link(g, c, n, "input");
        (c, n)
    }

    #[test]
    fn half_float_conversion() {
        assert_eq!(half_bits(0.0), 0);
        assert_eq!(half_bits(1.0), 0x3c00);
        assert_eq!(half_bits(0.5), 0x3800);
        assert_eq!(half_bits(-2.0), 0xc000);
        assert_eq!(half_bits(1.0e9), 0x7c00);
        assert_eq!(half_bits(0.25), 0x3400);
    }

    #[test]
    fn history_scrolls_with_the_time_not_the_frames() {
        let mut op = ToTexture::default();
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "a = 0");
        crate::tests::int(&mut g, n, "layout", 1);
        crate::tests::int(&mut g, n, "history", 4);
        param(&mut g, n, "window", ParamValue::Float(4.0));
        let node = g.graph().node(n).unwrap();
        let def = projekt_graph::registry().get("channels.to_texture");
        let p = Params::new(node, def);
        let one = |v: f32| vec![("a".to_string(), v)];
        assert_eq!(op.data(p, 0.0, &one(0.25)).2, [0.25; 4]);
        // Half an interval (1 s) twice: one sample in total, however the frames are cut.
        op.data(p, 0.5, &one(1.0));
        assert_eq!(op.data(p, 0.5, &one(1.0)).2, [0.25, 0.25, 0.25, 1.0]);
        // A long frame pushes several samples, holding the current value.
        assert_eq!(op.data(p, 2.0, &one(0.5)).2, [0.25, 1.0, 0.5, 0.5]);
    }

    #[test]
    fn selection_by_name_and_missing_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "a = 0.25; b = 0.5");
        param(&mut g, n, "channels", ParamValue::Text("b missing".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("missing"));
    }

    #[test]
    fn bars_one_column_per_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "a = 1; b = 0.5");
        param(&mut g, n, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        assert_eq!(img.dimensions(), (64, 36));
        // Column a (left half) is full height, column b (right half) reaches the middle.
        assert_eq!(img.get_pixel(16, 2).0[3], 255);
        assert_eq!(img.get_pixel(16, 33).0[3], 255);
        assert_eq!(img.get_pixel(48, 33).0[3], 255);
        assert_eq!(img.get_pixel(48, 5).0[3], 0);
    }

    #[test]
    fn raw_values_and_scrolling_history() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, n) = setup(&mut g, "a = 0.25");
        crate::tests::int(&mut g, n, "display", 2);
        crate::tests::int(&mut g, n, "layout", 1);
        crate::tests::int(&mut g, n, "history", 4);
        param(&mut g, n, "window", ParamValue::Float(4.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("a = 1".into()));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        // Four samples over 64 pixels: the first three hold 0.25, the last one 1.
        assert_eq!(img.get_pixel(5, 10).0, [64, 64, 64, 255]);
        assert_eq!(img.get_pixel(40, 10).0, [64, 64, 64, 255]);
        assert_eq!(img.get_pixel(60, 10).0, [255, 255, 255, 255]);
    }

    #[test]
    fn curve_draws_a_line_at_the_value() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "a = 0.5; b = 0.5");
        crate::tests::int(&mut g, n, "display", 1);
        param(&mut g, n, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        assert!(img.get_pixel(32, 18).0[3] > 128);
        assert_eq!(img.get_pixel(32, 2).0[3], 0);
        assert_eq!(img.get_pixel(32, 34).0[3], 0);
    }
}
