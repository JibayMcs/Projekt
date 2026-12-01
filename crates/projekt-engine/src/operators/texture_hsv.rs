//! `texture.hsv`: hue shift (in turns), saturation and value multipliers, and a colorize mode.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Hsv;

impl Fullscreen for Hsv {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (hue in turns, saturation, value, colorize 0 or 1).
    const FRAGMENT: &'static str = r#"
fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
    let mx = max(c.r, max(c.g, c.b));
    let mn = min(c.r, min(c.g, c.b));
    let d = mx - mn;
    var h = 0.0;
    if (d > 1e-6) {
        if (mx == c.r) {
            h = ((c.g - c.b) / d) / 6.0;
        } else if (mx == c.g) {
            h = (2.0 + (c.b - c.r) / d) / 6.0;
        } else {
            h = (4.0 + (c.r - c.g) / d) / 6.0;
        }
    }
    let s = select(0.0, d / mx, mx > 1e-6);
    return vec3<f32>(fract(h + 1.0), s, mx);
}

fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let k = vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0);
    let p = abs(fract(vec3<f32>(c.x) + k) * 6.0 - vec3<f32>(3.0));
    return c.z * mix(vec3<f32>(1.0), clamp(p - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0)), c.y);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    var hsv = rgb_to_hsv(e.rgb);
    if (u.p.w > 0.5) {
        let lum = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        hsv = vec3<f32>(fract(u.p.x + 1.0), clamp(u.p.y, 0.0, 1.0), lum * u.p.z);
    } else {
        hsv = vec3<f32>(fract(hsv.x + u.p.x + 1.0), clamp(hsv.y * u.p.y, 0.0, 1.0), hsv.z * u.p.z);
    }
    return vec4<f32>(hsv_to_rgb(hsv), e.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [
                p.float("hue"),
                p.float("saturation").max(0.0),
                p.float("value").max(0.0),
                if p.bool("colorize") { 1.0 } else { 0.0 },
            ],
            ..Default::default()
        }
    }
}

fullscreen!("texture.hsv", Hsv);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn source(g: &mut History, color: [f32; 4]) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color(color));
        c
    }

    #[test]
    fn hue_shift_by_a_third_of_a_turn_turns_red_into_green() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let n = add_node(&mut g, "texture.hsv");
        link(&mut g, c, n, "input");
        param(&mut g, n, "hue", ParamValue::Float(1.0 / 3.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(3, 3).0;
        assert!(p[0] <= 2 && p[1] >= 253 && p[2] <= 2 && p[3] == 255, "{p:?}");
    }

    #[test]
    fn zero_saturation_gives_gray_and_value_scales() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let n = add_node(&mut g, "texture.hsv");
        link(&mut g, c, n, "input");
        param(&mut g, n, "saturation", ParamValue::Float(0.0));
        param(&mut g, n, "value", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(3, 3).0;
        // The HSV value of pure red is 1, halved: a gray of 0.5 (188 in sRGB).
        assert!(p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1, "{p:?}");
        assert!(p[0] > 100 && p[0] < 200, "{p:?}");
    }

    #[test]
    fn colorize_tints_a_gray_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 1.0, 1.0, 1.0]);
        let n = add_node(&mut g, "texture.hsv");
        link(&mut g, c, n, "input");
        param(&mut g, n, "colorize", ParamValue::Bool(true));
        param(&mut g, n, "hue", ParamValue::Float(2.0 / 3.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(3, 3).0;
        assert!(p[0] <= 2 && p[1] <= 2 && p[2] >= 253, "blue expected: {p:?}");
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.hsv");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
