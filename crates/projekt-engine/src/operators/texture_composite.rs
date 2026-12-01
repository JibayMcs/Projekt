//! `texture.composite`: blends the top over the bottom (9 modes) with top opacity.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Composite;

impl Fullscreen for Composite {
    const INPUTS: &'static [&'static str] = &["bottom", "top"];
    // u.p.x = mode, u.p.y = top opacity
    const FRAGMENT: &'static str = r#"
fn blend(mode: i32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch mode {
        case 1: { return b + s; }
        case 2: { return max(b - s, vec3<f32>(0.0)); }
        case 3: { return b * s; }
        case 4: { return b + s - b * s; }
        case 5: {
            let dark = 2.0 * b * s;
            let light = vec3<f32>(1.0) - 2.0 * (vec3<f32>(1.0) - b) * (vec3<f32>(1.0) - s);
            return select(light, dark, b < vec3<f32>(0.5));
        }
        case 6: { return abs(b - s); }
        case 7: { return max(b, s); }
        case 8: { return min(b, s); }
        default: { return s; }
    }
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let cb = textureSampleLevel(bottom, smp, in.uv, 0.0);
    let cs = textureSampleLevel(top, smp, in.uv, 0.0);
    let ab = cb.a;
    let as_ = cs.a * clamp(u.p.y, 0.0, 1.0);
    let ao = as_ + ab * (1.0 - as_);
    let f = blend(i32(u.p.x), cb.rgb, cs.rgb);
    let num = (1.0 - as_) * ab * cb.rgb + as_ * ((1.0 - ab) * cs.rgb + ab * f);
    return vec4<f32>(num / max(ao, 1e-6), ao);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.int("mode") as f32, ctx.params.float("opacity"), 0.0, 0.0])
    }
}

fullscreen!("texture.composite", Composite);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    const BOTTOM: [f32; 3] = [0.8, 0.4, 0.2];
    const TOP: [f32; 3] = [0.5, 0.6, 0.1];

    fn reference(mode: i32, b: f32, s: f32) -> f32 {
        match mode {
            0 => s,
            1 => b + s,
            2 => (b - s).max(0.0),
            3 => b * s,
            4 => b + s - b * s,
            5 => {
                if b < 0.5 {
                    2.0 * b * s
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - s)
                }
            }
            6 => (b - s).abs(),
            7 => b.max(s),
            _ => b.min(s),
        }
    }

    fn byte(v: f32) -> u8 {
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    }

    #[test]
    fn each_mode_gives_the_expected_color() {
        let Some(mut e) = engine() else { return };
        for mode in 0..9 {
            let mut g = History::new(Graph::new());
            let b = add_node(&mut g, "texture.color");
            let s = add_node(&mut g, "texture.color");
            param(&mut g, b, "color", ParamValue::Color([BOTTOM[0], BOTTOM[1], BOTTOM[2], 1.0]));
            param(&mut g, s, "color", ParamValue::Color([TOP[0], TOP[1], TOP[2], 1.0]));
            let c = add_node(&mut g, "texture.composite");
            param(&mut g, c, "mode", ParamValue::Int(mode));
            link(&mut g, b, c, "bottom");
            link(&mut g, s, c, "top");
            e.evaluate(g.graph(), 0.0, &[c]).unwrap();
            assert_eq!(e.error(c), None);
            let img = e.read_rgba8(c).unwrap();
            for p in img.pixels() {
                for k in 0..3 {
                    let expected = byte(reference(mode, BOTTOM[k], TOP[k]));
                    assert!(approx_eq(p.0[k], expected), "mode {mode} channel {k}: {} instead of {expected}", p.0[k]);
                }
                assert_eq!(p.0[3], 255);
            }
        }
    }

    #[test]
    fn opacity_blends_the_top() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "texture.color");
        let s = add_node(&mut g, "texture.color");
        param(&mut g, b, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(&mut g, s, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        let c = add_node(&mut g, "texture.composite");
        param(&mut g, c, "opacity", ParamValue::Float(0.25));
        link(&mut g, b, c, "bottom");
        link(&mut g, s, c, "top");
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        let img = e.read_rgba8(c).unwrap();
        for p in img.pixels() {
            assert!(approx_eq(p.0[0], 64) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
