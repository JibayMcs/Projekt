//! `texture.luma_blur`: a blur whose radius changes per pixel. The radius of each pixel is
//! the luminance of `map` at that pixel times `max_radius` (depth of field). A fixed set of
//! 32 taps on a golden-angle spiral keeps the cost constant whatever the radius.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct LumaBlur;

impl Fullscreen for LumaBlur {
    const INPUTS: &'static [&'static str] = &["input", "map"];
    // u.p.x = largest radius in pixels. u.globals.y / .z = width / height.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let m = textureSampleLevel(map, smp, in.uv, 0.0);
    let luma = clamp(dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let radius = luma * u.p.x;
    let texel = vec2<f32>(1.0 / u.globals.y, 1.0 / u.globals.z);
    // Vogel disc: the centre, then 31 taps spread over the disc by the square root of their index.
    var acc = textureSampleLevel(input, smp, in.uv, 0.0);
    for (var i = 1; i < 32; i++) {
        let fi = f32(i);
        let r = sqrt(fi / 32.0) * radius;
        let angle = fi * 2.3999632;
        acc += textureSampleLevel(input, smp, in.uv + vec2<f32>(cos(angle), sin(angle)) * r * texel, 0.0);
    }
    return acc / 32.0;
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.float("max_radius"), 0.0, 0.0, 0.0])
    }
}

fullscreen!("texture.luma_blur", LumaBlur);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::Duration;

    /// White 4x4 pixel square at the centre of the image, black background.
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

    fn colour(g: &mut History, v: f32) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([v, v, v, 1.0]));
        c
    }

    /// A black map has a radius of zero: the image is kept.
    #[test]
    fn a_dark_map_keeps_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let dark = colour(&mut g, 0.0);
        let n = add_node(&mut g, "texture.luma_blur");
        link(&mut g, s, n, "input");
        link(&mut g, dark, n, "map");
        e.evaluate(g.graph(), 0.0, &[s, n]).unwrap();
        assert!(e.error(n).is_none(), "{:?}", e.error(n));
        let (src, out) = (e.read_rgba8(s).unwrap(), e.read_rgba8(n).unwrap());
        for (a, b) in src.as_raw().iter().zip(out.as_raw()) {
            assert!(approx_eq(*a, *b), "{a} != {b}");
        }
    }

    /// A bright map spreads the square outwards up to the radius, and no further.
    #[test]
    fn a_bright_map_blurs_up_to_the_radius() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let bright = colour(&mut g, 1.0);
        let n = add_node(&mut g, "texture.luma_blur");
        link(&mut g, s, n, "input");
        link(&mut g, bright, n, "map");
        param(&mut g, n, "max_radius", ParamValue::Float(8.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let out = e.read_rgba8(n).unwrap();
        assert!(out.get_pixel(36, 18).0[0] > 0, "halo just outside the square");
        assert_eq!(out.get_pixel(20, 18).0[0], 0, "beyond the radius");
    }

    #[test]
    fn an_unconnected_map_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let n = add_node(&mut g, "texture.luma_blur");
        link(&mut g, s, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }

    /// Cost of the node in UHD (3840x2160) through the GPU timestamps. Skipped without timestamp
    /// queries; the budget is not checked on a software adapter.
    #[test]
    fn luma_blur_cost_in_uhd() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return;
        }
        e.set_resolution(3840, 2160);
        let mut g = History::new(Graph::new());
        let s = square(&mut g);
        let map = colour(&mut g, 1.0);
        let n = add_node(&mut g, "texture.luma_blur");
        link(&mut g, s, n, "input");
        link(&mut g, map, n, "map");
        let o = add_node(&mut g, "output.screen");
        link(&mut g, n, o, "input");
        for i in 0..30 {
            param(&mut g, n, "max_radius", ParamValue::Float(20.0 + i as f32 * 0.01));
            e.evaluate(g.graph(), 0.0, &[o]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 0.0, &[o]).unwrap();
        let cost = e.gpu_cost(n).expect("luma_blur cost measured");
        eprintln!("texture.luma_blur in 3840x2160: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(cost < Duration::from_millis(4), "luma_blur too slow in UHD: {cost:?}");
    }
}
