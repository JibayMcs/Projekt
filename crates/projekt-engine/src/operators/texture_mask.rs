//! `texture.mask`: applies a mask texture to the image. The mask is taken by its luminance.
//! Alpha mode: the luminance sets the opacity. Multiply mode: the luminance multiplies the
//! colors, the opacity does not change. Inversion swaps the direction of the mask.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Mask;

impl Fullscreen for Mask {
    const INPUTS: &'static [&'static str] = &["input", "mask"];
    // u.p = (mode 0 alpha or 1 multiply, invert 0 or 1, 0, 0).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let m = textureSampleLevel(mask, smp, in.uv, 0.0);
    var mv = dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (u.p.y > 0.5) {
        mv = 1.0 - mv;
    }
    if (u.p.x < 0.5) {
        return vec4<f32>(e.rgb, e.a * mv);
    }
    return vec4<f32>(e.rgb * mv, e.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms::p([
            p.int("mode") as f32,
            if p.bool("invert") { 1.0 } else { 0.0 },
            0.0,
            0.0,
        ])
    }
}

fullscreen!("texture.mask", Mask);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn color(g: &mut History, c: [f32; 4]) -> projekt_graph::NodeId {
        let n = add_node(g, "texture.color");
        param(g, n, "color", ParamValue::Color(c));
        n
    }

    #[test]
    fn black_mask_makes_transparent_and_white_makes_opaque() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let image = color(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let black = color(&mut g, [0.0, 0.0, 0.0, 1.0]);
        let white = color(&mut g, [1.0, 1.0, 1.0, 1.0]);
        let m1 = add_node(&mut g, "texture.mask");
        link(&mut g, image, m1, "input");
        link(&mut g, black, m1, "mask");
        let m2 = add_node(&mut g, "texture.mask");
        link(&mut g, image, m2, "input");
        link(&mut g, white, m2, "mask");
        e.evaluate(g.graph(), 0.0, &[m1, m2]).unwrap();
        assert_eq!(e.read_rgba8(m1).unwrap().get_pixel(2, 2).0[3], 0);
        assert_eq!(e.read_rgba8(m2).unwrap().get_pixel(2, 2).0, [255, 0, 0, 255]);
    }

    #[test]
    fn multiply_and_invert() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let image = color(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let gray = color(&mut g, [0.5, 0.5, 0.5, 1.0]);
        let m = add_node(&mut g, "texture.mask");
        link(&mut g, image, m, "input");
        link(&mut g, gray, m, "mask");
        param(&mut g, m, "mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let p = e.read_rgba8(m).unwrap().get_pixel(2, 2).0;
        assert!(approx_eq(p[0], 128) && p[1] == 0 && p[3] == 255, "{p:?}");
        // Inverted: gray 0.5 also becomes 0.5; black becomes white (neutral multiply).
        param(&mut g, m, "invert", ParamValue::Bool(true));
        param(&mut g, m, "mode", ParamValue::Int(0));
        e.evaluate(g.graph(), 0.1, &[m]).unwrap();
        assert!(approx_eq(e.read_rgba8(m).unwrap().get_pixel(2, 2).0[3], 128));
    }
}
