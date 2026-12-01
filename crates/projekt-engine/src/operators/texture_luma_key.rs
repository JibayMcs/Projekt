//! `texture.luma_key`: luma key. Pixels darker than `low` and lighter than `high` become
//! transparent, with a transition of width `softness`.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct LumaKey;

impl Fullscreen for LumaKey {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (low, high, softness, invert 0 or 1).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let l = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let d = max(u.p.z, 0.0001);
    // Nothing is turned off between low and high; the transition lies outside.
    let keep_low = smoothstep(u.p.x - d, u.p.x, l);
    let keep_high = 1.0 - smoothstep(u.p.y, u.p.y + d, l);
    var a = keep_low * keep_high;
    if (u.p.w > 0.5) {
        a = 1.0 - a;
    }
    return vec4<f32>(e.rgb, e.a * a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms::p([
            p.float("low"),
            p.float("high"),
            p.float("softness"),
            if p.bool("invert") { 1.0 } else { 0.0 },
        ])
    }
}

fullscreen!("texture.luma_key", LumaKey);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn image(g: &mut History, gray: f32) -> projekt_graph::NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([gray, gray, gray, 1.0]));
        c
    }

    #[test]
    fn luma_between_the_bounds_stays_opaque() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = image(&mut g, 0.5);
        let k = add_node(&mut g, "texture.luma_key");
        link(&mut g, c, k, "input");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(2, 2).0[3], 255);
    }

    #[test]
    fn black_below_low_and_white_above_high_are_transparent() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let black = image(&mut g, 0.0);
        let white = image(&mut g, 1.0);
        let kn = add_node(&mut g, "texture.luma_key");
        link(&mut g, black, kn, "input");
        let kb = add_node(&mut g, "texture.luma_key");
        link(&mut g, white, kb, "input");
        param(&mut g, kb, "high", ParamValue::Float(0.9));
        e.evaluate(g.graph(), 0.0, &[kn, kb]).unwrap();
        assert_eq!(e.read_rgba8(kn).unwrap().get_pixel(2, 2).0[3], 0);
        assert_eq!(e.read_rgba8(kb).unwrap().get_pixel(2, 2).0[3], 0);
    }

    #[test]
    fn invert_swaps_the_selection() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = image(&mut g, 0.5);
        let k = add_node(&mut g, "texture.luma_key");
        link(&mut g, c, k, "input");
        param(&mut g, k, "invert", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(2, 2).0[3], 0);
    }
}
