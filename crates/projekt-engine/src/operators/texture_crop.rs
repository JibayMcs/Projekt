//! `texture.crop`: keeps the part of the input delimited by proportions removed from each
//! edge. The output resolution follows the cropped area (see `NodeKindDef::with_framing`).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Crop;

impl Fullscreen for Crop {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (left, right, top, bottom), as proportions of the input.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let width = max(1.0 - u.p.x - u.p.y, 0.0001);
    let height = max(1.0 - u.p.z - u.p.w, 0.0001);
    let uv = vec2<f32>(u.p.x + in.uv.x * width, u.p.z + in.uv.y * height);
    return textureSampleLevel(input, smp, uv, 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.float("left"), p.float("right"), p.float("top"), p.float("bottom")],
            ..Default::default()
        }
    }
}

fullscreen!("texture.crop", Crop);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn cropping_the_left_half_gives_the_right_half_of_the_input() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        let r = add_node(&mut g, "texture.crop");
        link(&mut g, d, r, "input");
        param(&mut g, r, "left", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[d, r]).unwrap();
        let input = e.read_rgba8(d).unwrap();
        let output = e.read_rgba8(r).unwrap();
        // The resolution follows the cropped area: half the width of the input.
        assert_eq!(output.dimensions(), (32, 36));
        for (x, y, p) in output.enumerate_pixels() {
            let q = input.get_pixel(x + 32, y).0;
            for k in 0..3 {
                assert!(approx_eq(p.0[k], q[k]), "pixel ({x}, {y}): {:?} expected {:?}", p.0, q);
            }
        }
    }
}
