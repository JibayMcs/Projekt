//! `texture.gradient`: linear, radial or angular gradient between two colors
//! (fullscreen operator, no input).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Gradient;

impl Fullscreen for Gradient {
    // u.p = (shape, repeats, angle in radians, midpoint); u.q.xy = center;
    // u.r = color A; u.s = color B. The coordinates are corrected by the aspect ratio
    // (u.globals.y / u.globals.z) so that the radial one is round.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let aspect = u.globals.y / u.globals.z;
    // Half-diagonal of the image, in image heights: brings distances back into [0, 1].
    let half = 0.5 * sqrt(aspect * aspect + 1.0);
    let p = vec2<f32>(in.uv.x * aspect, in.uv.y) - vec2<f32>(u.q.x * aspect, u.q.y);
    let rep = u.p.y;
    var t = 0.5;
    let shape = i32(round(u.p.x));
    if (shape == 1) {
        t = length(p) / half * rep;
    } else if (shape == 2) {
        t = (atan2(p.y, p.x) - u.p.z) / 6.283185307 * rep + 0.5;
    } else {
        let dir = vec2<f32>(cos(u.p.z), sin(u.p.z));
        t = dot(p, dir) / (2.0 * half) * rep + 0.5;
    }
    // Midpoint position: color B is reached at 1 and the middle (0.5) falls at u.p.w.
    let f = fract(t);
    let m = clamp(u.p.w, 0.01, 0.99);
    let k = select(0.5 + 0.5 * (f - m) / (1.0 - m), 0.5 * f / m, f < m);
    return mix(u.r, u.s, k);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let c = p.vec2("center");
        Uniforms {
            p: [p.int("shape") as f32, p.int("repeat") as f32, p.float("angle").to_radians(), p.float("midpoint")],
            q: [c[0], c[1], 0.0, 0.0],
            r: p.color("color_a"),
            s: p.color("color_b"),
            ..Default::default()
        }
    }
}

fullscreen!("texture.gradient", Gradient);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn linear_gradient_from_red_to_blue() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        param(&mut g, d, "color_a", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, d, "color_b", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        let img = e.read_rgba8(d).unwrap();
        let left = img.get_pixel(0, 18).0;
        let right = img.get_pixel(63, 18).0;
        let middle = img.get_pixel(31, 18).0;
        assert!(left[0] > 200 && left[2] < 60, "left edge: {left:?}");
        assert!(right[0] < 60 && right[2] > 200, "right edge: {right:?}");
        assert!(middle[0].abs_diff(128) <= 4 && middle[2].abs_diff(128) <= 4, "middle: {middle:?}");
        assert_eq!(middle[3], 255);
    }
}
