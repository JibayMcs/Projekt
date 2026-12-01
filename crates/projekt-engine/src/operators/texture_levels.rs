//! `texture.levels`: input levels, gamma, brightness, contrast, saturation, hue,
//! inversion and opacity.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Levels;

impl Fullscreen for Levels {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (brightness, contrast, gamma, saturation), u.q = (hue in radians,
    // inversion 0 or 1, opacity, input black), u.r.x = input white.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let span = max(u.r.x - u.q.w, 0.0001);
    var c = clamp((e.rgb - vec3<f32>(u.q.w)) / span, vec3<f32>(0.0), vec3<f32>(1.0));
    c = pow(c, vec3<f32>(1.0 / max(u.p.z, 0.0001)));
    c = c + vec3<f32>(u.p.x);
    c = (c - vec3<f32>(0.5)) * (1.0 + u.p.y) + vec3<f32>(0.5);
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(lum), c, u.p.w);
    // Hue rotation in YIQ space, which preserves luminance.
    let yy = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    let ii = dot(c, vec3<f32>(0.596, -0.274, -0.322));
    let qq = dot(c, vec3<f32>(0.211, -0.523, 0.312));
    let cs = cos(u.q.x);
    let sn = sin(u.q.x);
    let i2 = ii * cs - qq * sn;
    let q2 = ii * sn + qq * cs;
    c = vec3<f32>(yy + 0.956 * i2 + 0.621 * q2, yy - 0.272 * i2 - 0.647 * q2, yy - 1.106 * i2 + 1.703 * q2);
    c = mix(c, vec3<f32>(1.0) - c, u.q.y);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), e.a * u.q.z);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.float("brightness"), p.float("contrast"), p.float("gamma"), p.float("saturation")],
            q: [
                p.float("hue").to_radians(),
                if p.bool("invert") { 1.0 } else { 0.0 },
                p.float("opacity"),
                p.float("black"),
            ],
            r: [p.float("white"), 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.levels", Levels);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn inversion_and_opacity() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let n = add_node(&mut g, "texture.levels");
        link(&mut g, c, n, "input");
        param(&mut g, n, "invert", ParamValue::Bool(true));
        param(&mut g, n, "opacity", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(3, 3).0;
        // Inverted red gives cyan; an opacity of 0.5 gives an alpha of 128.
        assert!(p[0] <= 1 && approx_eq(p[1], 255) && approx_eq(p[2], 255), "{p:?}");
        assert!(approx_eq(p[3], 128), "{p:?}");
    }
}
