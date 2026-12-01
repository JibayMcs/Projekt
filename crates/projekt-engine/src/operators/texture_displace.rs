//! `texture.displace`: each pixel of `input` is taken at a position shifted according to the
//! `map` texture. Displacement source: the luminance (vector along the chosen direction) or the
//! R and G channels (vector rotated by the direction). Intensity as a fraction of the height.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Displace;

impl Fullscreen for Displace {
    const INPUTS: &'static [&'static str] = &["input", "map"];
    // u.p = (cos, sin of the direction, intensity, mode); u.q.x = edge mode.
    // u.globals.y / .z = width / height: the shift is computed in image heights.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let aspect = u.globals.y / u.globals.z;
    let c = textureSampleLevel(map, smp, in.uv, 0.0);
    var d = vec2<f32>(0.0);
    if (i32(round(u.p.w)) == 1) {
        // RG channels: vector (R - 0.5, G - 0.5), rotated by the direction.
        let v = vec2<f32>(c.r - 0.5, c.g - 0.5) * 2.0 * u.p.z;
        d = vec2<f32>(u.p.x * v.x - u.p.y * v.y, u.p.y * v.x + u.p.x * v.y);
    } else {
        // Luminance: vector along the direction, signed depending on whether the map is light or dark.
        let l = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) - 0.5;
        d = vec2<f32>(u.p.x, u.p.y) * (2.0 * l * u.p.z);
    }
    var uv = in.uv - vec2<f32>(d.x / aspect, d.y);
    let edge = i32(round(u.q.x));
    if (edge == 0 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
        return vec4<f32>(0.0);
    }
    if (edge == 1) {
        uv = fract(uv);
    } else if (edge == 2) {
        uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    }
    return textureSampleLevel(input, smp, uv, 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let angle = p.float("direction").to_radians();
        Uniforms {
            p: [angle.cos(), angle.sin(), p.float("intensity"), p.int("mode") as f32],
            q: [p.int("edge") as f32, 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.displace", Displace);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// A 0.5 map (neutral luminance) displaces nothing; a white map shifts the image.
    #[test]
    fn a_neutral_map_displaces_nothing_a_white_map_shifts() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.gradient");
        let map = add_node(&mut g, "texture.color");
        param(&mut g, map, "color", ParamValue::Color([0.5, 0.5, 0.5, 1.0]));
        let displaced = add_node(&mut g, "texture.displace");
        link(&mut g, source, displaced, "input");
        link(&mut g, map, displaced, "map");
        param(&mut g, displaced, "intensity", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[displaced, source]).unwrap();
        let (before, neutral) = (e.read_rgba8(source).unwrap(), e.read_rgba8(displaced).unwrap());
        assert!(e.error(displaced).is_none(), "{:?}", e.error(displaced));
        for (a, b) in before.as_raw().iter().zip(neutral.as_raw()) {
            assert!(approx_eq(*a, *b), "neutral map: {a} != {b}");
        }

        param(&mut g, map, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[displaced]).unwrap();
        let shifted = e.read_rgba8(displaced).unwrap();
        assert_ne!(before.as_raw(), shifted.as_raw(), "the white map displaces nothing");
    }
}
