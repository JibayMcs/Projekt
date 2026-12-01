//! `texture.chromatic_shift`: chromatic aberration. Red and blue are shifted in opposite
//! directions on either side of green: radially (from the image center) or along an angle.
//! The shift is a fraction of the image (UV coordinates).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct ChromaticShift;

impl Fullscreen for ChromaticShift {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (intensity, mode 0 radial or 1 directional, angle in radians, 0).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    var d = vec2<f32>(0.0);
    if (u.p.y < 0.5) {
        d = (in.uv - vec2<f32>(0.5)) * u.p.x;
    } else {
        d = vec2<f32>(cos(u.p.z), sin(u.p.z)) * u.p.x;
    }
    let r = textureSampleLevel(input, smp, in.uv + d, 0.0);
    let v = textureSampleLevel(input, smp, in.uv, 0.0);
    let b = textureSampleLevel(input, smp, in.uv - d, 0.0);
    return vec4<f32>(r.r, v.g, b.b, v.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms::p([
            p.float("intensity"),
            p.int("mode") as f32,
            p.float("angle").to_radians(),
            0.0,
        ])
    }
}

fullscreen!("texture.chromatic_shift", ChromaticShift);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Horizontal black -> white gradient: luminance grows from left to right.
    fn gradient(g: &mut History) -> projekt_graph::NodeId {
        let d = add_node(g, "texture.gradient");
        param(g, d, "shape", ParamValue::Int(0));
        param(g, d, "repeat", ParamValue::Int(1));
        param(g, d, "angle", ParamValue::Float(0.0));
        d
    }

    #[test]
    fn directional_separates_red_and_blue() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = gradient(&mut g);
        let k = add_node(&mut g, "texture.chromatic_shift");
        link(&mut g, d, k, "input");
        param(&mut g, k, "mode", ParamValue::Int(1));
        param(&mut g, k, "intensity", ParamValue::Float(0.1));
        param(&mut g, k, "angle", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        // Red is read on the right (lighter), blue on the left (darker).
        let p = e.read_rgba8(k).unwrap().get_pixel(32, 18).0;
        assert!(p[0] as i32 - p[2] as i32 > 20, "red and blue not separated: {p:?}");
    }

    #[test]
    fn radial_leaves_a_uniform_color_unchanged() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([0.4, 0.6, 0.2, 1.0]));
        let k = add_node(&mut g, "texture.chromatic_shift");
        link(&mut g, c, k, "input");
        param(&mut g, k, "intensity", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let img = e.read_rgba8(k).unwrap();
        assert!(img.pixels().all(|p| approx_eq(p.0[0], 102) && approx_eq(p.0[1], 153) && approx_eq(p.0[2], 51)));
    }
}
