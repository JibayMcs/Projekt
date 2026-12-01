//! `texture.mix`: linear mix of `a` and `b` (fullscreen operator).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Mix;

impl Fullscreen for Mix {
    const INPUTS: &'static [&'static str] = &["a", "b"];
    // u.p.x = factor
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.float("factor"), 0.0, 0.0, 0.0])
    }
}

fullscreen!("texture.mix", Mix);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn mix_at_one_half() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "texture.color");
        let b = add_node(&mut g, "texture.color");
        param(&mut g, a, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, b, "color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        let m = add_node(&mut g, "texture.mix");
        link(&mut g, a, m, "a");
        link(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        for p in img.pixels() {
            assert!(approx_eq(p.0[0], 128) && p.0[1] == 0 && approx_eq(p.0[2], 128) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
