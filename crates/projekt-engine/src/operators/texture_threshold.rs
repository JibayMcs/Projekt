//! `texture.threshold`: each pixel takes the low or high color according to its luminance or a
//! channel, with an adjustable soft transition.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Threshold;

impl Fullscreen for Threshold {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (threshold, softness, channel, 0); channel: 0 luminance, 1 red, 2 green, 3 blue, 4 alpha.
    // u.q = low color, u.r = high color.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let channel = i32(round(u.p.z));
    var v = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (channel == 1) {
        v = e.r;
    } else if (channel == 2) {
        v = e.g;
    } else if (channel == 3) {
        v = e.b;
    } else if (channel == 4) {
        v = e.a;
    }
    let half = max(u.p.y * 0.5, 0.0001);
    let k = smoothstep(u.p.x - half, u.p.x + half, v);
    return mix(u.q, u.r, k);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.float("threshold"), p.float("softness"), p.int("channel") as f32, 0.0],
            q: p.color("low_color"),
            r: p.color("high_color"),
            ..Default::default()
        }
    }
}

fullscreen!("texture.threshold", Threshold);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn threshold_on_a_chosen_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([0.8, 0.2, 0.2, 1.0]));
        let s = add_node(&mut g, "texture.threshold");
        link(&mut g, c, s, "input");
        // Channel 1 = red (0.8 > 0.5): high color, white by default.
        param(&mut g, s, "channel", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(2, 2).0, [255, 255, 255, 255]);
        // Channel 2 = green (0.2 < 0.5): low color, black by default.
        param(&mut g, s, "channel", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.1, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(2, 2).0, [0, 0, 0, 255]);
    }
}
