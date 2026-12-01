//! `texture.chroma_key`: chroma key. Pixels close to the key color become transparent; a soft
//! transition, spill suppression (the dominant component of the key is brought down to the level
//! of the other two) and a mask mode.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct ChromaKey;

impl Fullscreen for ChromaKey {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (tolerance, softness, spill, invert 0 or 1), u.q = key color,
    // u.r.x = output mode (0 image with alpha, 1 mask).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let key = u.q.rgb;
    // Distance normalized to [0, 1] (the diagonal of the RGB cube is the square root of 3).
    let d = distance(e.rgb, key) / sqrt(3.0);
    var a = smoothstep(u.p.x, u.p.x + max(u.p.y, 0.0001), d);
    if (u.p.w > 0.5) {
        a = 1.0 - a;
    }
    // Spill: on the dominant components of the key, the excess above the other components
    // is removed. A gray key (three dominant components) is left untouched.
    let mx = max(key.r, max(key.g, key.b));
    let km = step(vec3<f32>(mx - 0.0001), key);
    var c = e.rgb;
    if (dot(km, vec3<f32>(1.0)) < 2.5) {
        let om = vec3<f32>(1.0) - km;
        let limit = max(c.r * om.r, max(c.g * om.g, c.b * om.b));
        let excess = max(c - vec3<f32>(limit), vec3<f32>(0.0)) * km;
        c = c - excess * u.p.z;
    }
    if (u.r.x > 0.5) {
        return vec4<f32>(vec3<f32>(a), 1.0);
    }
    return vec4<f32>(c, e.a * a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [
                p.float("tolerance"),
                p.float("softness"),
                p.float("spill"),
                if p.bool("invert") { 1.0 } else { 0.0 },
            ],
            q: p.color("color"),
            r: [p.int("output_mode") as f32, 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.chroma_key", ChromaKey);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn source(g: &mut History, color: [f32; 4]) -> projekt_graph::NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color(color));
        c
    }

    #[test]
    fn key_pixel_becomes_transparent() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Default key color: pure green.
        let c = source(&mut g, [0.0, 1.0, 0.0, 1.0]);
        let k = add_node(&mut g, "texture.chroma_key");
        link(&mut g, c, k, "input");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let img = e.read_rgba8(k).unwrap();
        assert!(img.pixels().all(|p| p.0[3] == 0), "the key green must be transparent");
    }

    #[test]
    fn other_color_stays_opaque_and_unchanged() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let k = add_node(&mut g, "texture.chroma_key");
        link(&mut g, c, k, "input");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let p = e.read_rgba8(k).unwrap().get_pixel(3, 3).0;
        assert_eq!(p, [255, 0, 0, 255]);
    }

    #[test]
    fn invert_and_mask() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let k = add_node(&mut g, "texture.chroma_key");
        link(&mut g, c, k, "input");
        // Inverted: red (outside the key) becomes transparent.
        param(&mut g, k, "invert", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(3, 3).0[3], 0);
        // Mask mode, without inversion: red gives a white, opaque mask.
        param(&mut g, k, "invert", ParamValue::Bool(false));
        param(&mut g, k, "output_mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.1, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(3, 3).0, [255, 255, 255, 255]);
    }

    #[test]
    fn spill_removal() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Slightly washed-out green: its excess green above red and blue (0.8 - 0.2) is removed.
        let c = source(&mut g, [0.2, 0.8, 0.2, 1.0]);
        let k = add_node(&mut g, "texture.chroma_key");
        link(&mut g, c, k, "input");
        param(&mut g, k, "tolerance", ParamValue::Float(0.0));
        param(&mut g, k, "softness", ParamValue::Float(0.0));
        param(&mut g, k, "spill", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let p = e.read_rgba8(k).unwrap().get_pixel(3, 3).0;
        assert!(p[3] == 255, "visible pixel expected: {p:?}");
        assert!(approx_eq(p[0], 51) && approx_eq(p[1], 51) && approx_eq(p[2], 51), "{p:?}");
    }
}
