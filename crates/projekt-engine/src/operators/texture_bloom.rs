//! `texture.bloom`: bright areas glow. A luminance threshold with a soft knee feeds a
//! pyramid of progressively halved textures (downsample), then the chain is rebuilt from the
//! smallest level up (tent upsample, added level by level) and the tinted halo is added to the
//! original image.

use crate::{Context, NodeTexture, OpResult, Operator, Params, Uniforms, header, operator};

const PREFILTER: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xy = texel size of the source, u.q = (threshold, knee, 0, 0).
    let o = u.p.xy * 0.5;
    var c = vec3<f32>(0.0);
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(-o.x, -o.y), 0.0).rgb;
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(o.x, -o.y), 0.0).rgb;
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(-o.x, o.y), 0.0).rgb;
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(o.x, o.y), 0.0).rgb;
    c = c * 0.25;
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let knee = max(u.q.y * u.q.x, 1e-4);
    var soft = clamp(lum - u.q.x + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee);
    let k = max(soft, lum - u.q.x) / max(lum, 1e-4);
    return vec4<f32>(c * max(k, 0.0), 1.0);
}
"#;

const DOWN: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xy = texel size of the source.
    let o = u.p.xy;
    var c = textureSampleLevel(input, smp, in.uv, 0.0) * 4.0;
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(-o.x, -o.y), 0.0);
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(o.x, -o.y), 0.0);
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(-o.x, o.y), 0.0);
    c += textureSampleLevel(input, smp, in.uv + vec2<f32>(o.x, o.y), 0.0);
    return c * 0.125;
}
"#;

const UP: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xy = texel size of `low`, u.p.z = weight of the lower (blurrier) level.
    let o = u.p.xy;
    var c = textureSampleLevel(low, smp, in.uv, 0.0) * 4.0;
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(-o.x, 0.0), 0.0) * 2.0;
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(o.x, 0.0), 0.0) * 2.0;
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(0.0, -o.y), 0.0) * 2.0;
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(0.0, o.y), 0.0) * 2.0;
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(-o.x, -o.y), 0.0);
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(o.x, -o.y), 0.0);
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(-o.x, o.y), 0.0);
    c += textureSampleLevel(low, smp, in.uv + vec2<f32>(o.x, o.y), 0.0);
    let high = textureSampleLevel(high, smp, in.uv, 0.0);
    return high + c * (u.p.z / 16.0);
}
"#;

const COMPOSITE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p = (intensity, hue in turns, saturation, 0).
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    var h = textureSampleLevel(halo, smp, in.uv, 0.0).rgb;
    let lum = dot(h, vec3<f32>(0.2126, 0.7152, 0.0722));
    h = mix(vec3<f32>(lum), h, u.p.z);
    // Hue rotation in YIQ space, which preserves luminance.
    let a = u.p.y * 6.2831853;
    let yy = dot(h, vec3<f32>(0.299, 0.587, 0.114));
    let ii = dot(h, vec3<f32>(0.596, -0.274, -0.322));
    let qq = dot(h, vec3<f32>(0.211, -0.523, 0.312));
    let i2 = ii * cos(a) - qq * sin(a);
    let q2 = ii * sin(a) + qq * cos(a);
    h = vec3<f32>(yy + 0.956 * i2 + 0.621 * q2, yy - 0.272 * i2 - 0.647 * q2, yy - 1.106 * i2 + 1.703 * q2);
    return vec4<f32>(e.rgb + max(h, vec3<f32>(0.0)) * u.p.x, e.a);
}
"#;

#[derive(Default)]
struct Bloom {
    /// Halved pyramid (`down[0]` is half the output size), kept from one frame to the next.
    down: Vec<NodeTexture>,
    /// Upsample chain: `up[i]` adds the blurred `up[i + 1]` onto `down[i]`.
    up: Vec<NodeTexture>,
    size: (u32, u32, usize),
}

fn texel(t: &NodeTexture) -> [f32; 2] {
    [1.0 / t.width as f32, 1.0 / t.height as f32]
}

impl Operator for Bloom {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        false
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let prefilter = ctx.pipeline("texture.bloom.prefilter", &["input"], || format!("{}{}", header(&["input"]), PREFILTER))?;
        let down_pipe = ctx.pipeline("texture.bloom.down", &["input"], || format!("{}{}", header(&["input"]), DOWN))?;
        let up_pipe = ctx.pipeline("texture.bloom.up", &["low", "high"], || format!("{}{}", header(&["low", "high"]), UP))?;
        let final_pipe = ctx.pipeline("texture.bloom.composite", &["input", "halo"], || {
            format!("{}{}", header(&["input", "halo"]), COMPOSITE)
        })?;

        let levels = ctx.params.int("levels").clamp(1, 8) as usize;
        let (w, h) = (output.width, output.height);
        if self.size != (w, h, levels) || self.down.len() != levels || self.down[0].format != output.format {
            let make = |ctx: &Context<'_>| -> Vec<NodeTexture> {
                (0..levels)
                    .map(|i| ctx.create_texture((w >> (i + 1)).max(1), (h >> (i + 1)).max(1), output.format))
                    .collect()
            };
            self.down = make(ctx);
            self.up = make(ctx);
            self.size = (w, h, levels);
        }

        let input = ctx.view_or_empty("input");
        let threshold = ctx.params.float("threshold").max(0.0);
        let knee = ctx.params.float("knee").clamp(0.0, 1.0);
        let radius = ctx.params.float("radius").clamp(0.0, 1.0);

        // Threshold and first halving.
        let u = Uniforms { p: [1.0 / w as f32, 1.0 / h as f32, 0.0, 0.0], q: [threshold, knee, 0.0, 0.0], ..Default::default() };
        ctx.draw(&prefilter, &self.down[0].view, &u, &[&input]);
        for i in 1..levels {
            let t = texel(&self.down[i - 1]);
            ctx.draw(&down_pipe, &self.down[i].view, &Uniforms::p([t[0], t[1], 0.0, 0.0]), &[&self.down[i - 1].view]);
        }
        // Rebuild from the smallest level up. `radius` weights the blurrier levels: at 0 only
        // the sharpest halo remains, at 1 every scale counts fully.
        let weight = 0.3 + 0.7 * radius;
        let weight = if radius <= 0.0 { 0.0 } else { weight };
        let last = levels - 1;
        // The smallest level has no lower level: it is its own accumulation.
        ctx.draw(&up_pipe, &self.up[last].view, &Uniforms::p([0.0; 4]), &[&self.down[last].view, &self.down[last].view]);
        for i in (0..last).rev() {
            let t = texel(&self.up[i + 1]);
            ctx.draw(
                &up_pipe,
                &self.up[i].view,
                &Uniforms::p([t[0], t[1], weight, 0.0]),
                &[&self.up[i + 1].view, &self.down[i].view],
            );
        }
        let u = Uniforms {
            p: [
                ctx.params.float("intensity").max(0.0),
                ctx.params.float("hue"),
                ctx.params.float("saturation").max(0.0),
                0.0,
            ],
            ..Default::default()
        };
        ctx.draw(&final_pipe, &output.view, &u, &[&input, &self.up[0].view]);
        Ok(OpResult::Image)
    }
}

operator!("texture.bloom", Bloom);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::Duration;

    /// White 4x4 pixel square at the center of the image, black background.
    fn square(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let d = abs(uv - vec2<f32>(0.5)); \
                 let v = select(0.0, 1.0, d.x < 2.0 / 64.0 && d.y < 2.0 / 36.0); return vec4<f32>(v, v, v, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn gray(g: &mut History, v: f32) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([v, v, v, 1.0]));
        c
    }

    #[test]
    fn a_bright_point_glows_and_the_far_background_stays_dark() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let n = add_node(&mut g, "texture.bloom");
        link(&mut g, s, n, "input");
        e.evaluate(g.graph(), 0.0, &[s, n]).unwrap();
        assert_eq!(e.error(n), None);
        let src = e.read_rgba8(s).unwrap();
        let out = e.read_rgba8(n).unwrap();
        assert_eq!(src.get_pixel(24, 18).0[0], 0);
        assert!(out.get_pixel(24, 18).0[0] > 0, "halo next to the square");
        assert!(out.get_pixel(24, 18).0[0] >= out.get_pixel(18, 18).0[0], "fades with distance");
        assert_eq!(out.get_pixel(32, 18).0[0], 255, "original image is kept");
    }

    #[test]
    fn zero_intensity_and_dark_images_are_unchanged() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let n = add_node(&mut g, "texture.bloom");
        link(&mut g, s, n, "input");
        param(&mut g, n, "intensity", ParamValue::Float(0.0));
        let d = gray(&mut g, 0.3);
        let m = add_node(&mut g, "texture.bloom");
        link(&mut g, d, m, "input");
        e.evaluate(g.graph(), 0.0, &[s, n, d, m]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap(), e.read_rgba8(n).unwrap());
        // Below the threshold (0.8) nothing glows.
        assert_eq!(e.read_rgba8(d).unwrap(), e.read_rgba8(m).unwrap());
    }

    #[test]
    fn halo_saturation_zero_gives_a_gray_halo_on_a_colored_source() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([2.0, 1.0, 0.0, 1.0]));
        let n = add_node(&mut g, "texture.bloom");
        link(&mut g, c, n, "input");
        param(&mut g, n, "saturation", ParamValue::Float(0.0));
        param(&mut g, n, "threshold", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(32, 18).0;
        // Blue is only the (gray) halo: with the source blue at 0 it must be > 0.
        assert!(p[2] > 0, "{p:?}");
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.bloom");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }

    /// Measures the node in UHD (3840x2160) through the GPU timestamps (the same measure as the
    /// Performance panel). Skipped without timestamp queries.
    #[test]
    fn bloom_cost_in_uhd() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return;
        }
        e.set_resolution(3840, 2160);
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let n = add_node(&mut g, "texture.bloom");
        link(&mut g, s, n, "input");
        let o = add_node(&mut g, "output.screen");
        link(&mut g, n, o, "input");
        for i in 0..30 {
            param(&mut g, n, "threshold", ParamValue::Float(0.5 + i as f32 * 0.001));
            e.evaluate(g.graph(), 0.0, &[o]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 0.0, &[o]).unwrap();
        let cost = e.gpu_cost(n).expect("bloom cost measured");
        eprintln!("texture.bloom in 3840x2160: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(cost < Duration::from_millis(16), "bloom too slow in UHD: {cost:?}");
    }
}
