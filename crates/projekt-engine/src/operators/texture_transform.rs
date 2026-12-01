//! `texture.transform`: position, scale (uniform and per axis), rotation around a pivot, and
//! edge handling (transparent, repeat, mirror, stretch).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Transformation;

impl Fullscreen for Transformation {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (cos, sin, scale X, scale Y) of the rotation, u.q.x = edge mode,
    // u.r = (pivot.x, pivot.y, position.x, position.y) as fractions of the image.
    const FRAGMENT: &'static str = r#"
fn mirror(x: f32) -> f32 {
    let m = x - 2.0 * floor(x * 0.5);
    return 1.0 - abs(1.0 - m);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // Computed in image-height units (x corrected by the aspect ratio): rotation without distortion.
    let aspect = u.globals.y / u.globals.z;
    let pivot = vec2<f32>(u.r.x * aspect, u.r.y);
    let pos = vec2<f32>(u.r.z * aspect, u.r.w);
    let c = vec2<f32>(in.uv.x * aspect, in.uv.y);
    // Inverse of: output = pivot + position + R(rotation) * S(scale) * (input - pivot).
    let d = c - pivot - pos;
    let cs = u.p.x;
    let sn = u.p.y;
    let r = vec2<f32>(cs * d.x + sn * d.y, -sn * d.x + cs * d.y);
    let e = r / vec2<f32>(max(u.p.z, 0.000001), max(u.p.w, 0.000001));
    var uv = vec2<f32>(u.r.x + e.x / aspect, pivot.y + e.y);
    let mode = i32(round(u.q.x));
    if (mode == 0 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
        return vec4<f32>(0.0);
    }
    if (mode == 1) {
        uv = fract(uv);
    } else if (mode == 2) {
        uv = vec2<f32>(mirror(uv.x), mirror(uv.y));
    } else if (mode == 3) {
        uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    }
    return textureSampleLevel(input, smp, uv, 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let angle = p.float("rotation").to_radians();
        let s = p.float("scale");
        let pivot = p.vec2("pivot");
        let pos = p.vec2("position");
        Uniforms {
            p: [angle.cos(), angle.sin(), s * p.float("scale_x"), s * p.float("scale_y")],
            q: [p.int("edge") as f32, 0.0, 0.0, 0.0],
            r: [pivot[0], pivot[1], pos[0], pos[1]],
            ..Default::default()
        }
    }
}

fullscreen!("texture.transform", Transformation);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn translation_leaves_the_edge_transparent() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let t = add_node(&mut g, "texture.transform");
        link(&mut g, c, t, "input");
        param(&mut g, t, "position", ParamValue::Vec2([0.5, 0.0]));
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        let img = e.read_rgba8(t).unwrap();
        // Shifted by half a width: the left half is empty, the right half is red.
        for x in 0..32 {
            assert_eq!(img.get_pixel(x, 18).0[3], 0, "column {x} not transparent");
        }
        for x in 32..64 {
            assert_eq!(img.get_pixel(x, 18).0, [255, 0, 0, 255], "column {x}");
        }
    }
}
