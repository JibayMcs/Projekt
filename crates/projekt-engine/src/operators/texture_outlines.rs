//! `texture.outlines`: Sobel edges of the luminance, or level lines (contour lines of the
//! luminance, in an adjustable number, which can scroll). Strokes are drawn in `color` on
//! `background`. Both modes are computed in the same fragment: no branch on the derivatives
//! (`fwidth`), hence no uniform control flow constraint.

use crate::{Context, Params, Fullscreen, Uniforms, fullscreen};

struct Outlines;

impl Fullscreen for Outlines {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (thickness in pixels, edge threshold, mode 0 edges or 1 lines, number of levels),
    // u.q = stroke color, u.r = background color, u.s.x = scroll (levels per second),
    // u.globals.x = time, u.globals.y/z = image size.
    const FRAGMENT: &'static str = r#"
fn luma(uv: vec2<f32>) -> f32 {
    let c = textureSampleLevel(input, smp, uv, 0.0);
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = u.p.x / vec2<f32>(u.globals.y, u.globals.z);
    let dx = vec2<f32>(texel.x, 0.0);
    let dy = vec2<f32>(0.0, texel.y);
    // Sobel on the luminance, at a distance of u.p.x pixels.
    let tl = luma(in.uv - dx - dy);
    let tc = luma(in.uv - dy);
    let tr = luma(in.uv + dx - dy);
    let ml = luma(in.uv - dx);
    let mr = luma(in.uv + dx);
    let bl = luma(in.uv - dx + dy);
    let bc = luma(in.uv + dy);
    let br = luma(in.uv + dx + dy);
    let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
    let strength = length(vec2<f32>(gx, gy)) * 0.25;
    let edges = smoothstep(u.p.y, u.p.y + 0.02, strength);

    // Level lines: the luminance, multiplied by the number of levels and shifted over
    // time, is read modulo 1; a line is where the value passes close to an integer.
    let l = luma(in.uv);
    let level = l * u.p.w + u.s.x * u.globals.x;
    let t = fract(level);
    let level_distance = min(t, 1.0 - t);
    let fw = fwidth(level);
    // Half-thickness in levels: u.p.x pixels wide in total.
    let half = max(fw * u.p.x * 0.5, 0.00001);
    let lines = (1.0 - smoothstep(0.0, half, level_distance)) * step(0.00001, fw);

    let mark = mix(edges, lines, step(0.5, u.p.z));
    return mix(u.r, u.q, clamp(mark, 0.0, 1.0));
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [
                p.float("thickness"),
                p.float("threshold"),
                p.int("mode") as f32,
                p.int("levels") as f32,
            ],
            q: p.color("color"),
            r: p.color("background"),
            s: [p.float("scroll"), 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }

    fn time_dependent(params: &Params<'_>) -> bool {
        params.int("mode") == 1 && params.float("scroll") != 0.0
    }
}

fullscreen!("texture.outlines", Outlines);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Horizontal black -> white gradient, thresholded in the middle: a sharp vertical edge at the center.
    fn vertical_edge(g: &mut History) -> projekt_graph::NodeId {
        let d = add_node(g, "texture.gradient");
        param(g, d, "shape", ParamValue::Int(0));
        param(g, d, "repeat", ParamValue::Int(1));
        param(g, d, "angle", ParamValue::Float(0.0));
        let s = add_node(g, "texture.threshold");
        link(g, d, s, "input");
        param(g, s, "threshold", ParamValue::Float(0.5));
        param(g, s, "softness", ParamValue::Float(0.0));
        s
    }

    #[test]
    fn edge_detected_and_background_elsewhere() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let src = vertical_edge(&mut g);
        let c = add_node(&mut g, "texture.outlines");
        link(&mut g, src, c, "input");
        param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, c, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.error(c).is_none(), "{:?}", e.error(c));
        let img = e.read_rgba8(c).unwrap();
        // Far from the edge: black background.
        assert_eq!(img.get_pixel(2, 18).0, [0, 0, 0, 255]);
        // Near the central edge: red stroke.
        assert!((30..=34).any(|x| img.get_pixel(x, 18).0 == [255, 0, 0, 255]), "edge missing");
    }

    #[test]
    fn level_lines_cover_part_of_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        param(&mut g, d, "shape", ParamValue::Int(0));
        param(&mut g, d, "repeat", ParamValue::Int(1));
        param(&mut g, d, "angle", ParamValue::Float(0.0));
        let c = add_node(&mut g, "texture.outlines");
        link(&mut g, d, c, "input");
        param(&mut g, c, "mode", ParamValue::Int(1));
        param(&mut g, c, "levels", ParamValue::Int(4));
        param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, c, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.error(c).is_none(), "{:?}", e.error(c));
        let img = e.read_rgba8(c).unwrap();
        let strokes = img.pixels().filter(|p| p.0[0] > 200).count();
        assert!(strokes > 0, "no level line");
        assert!(strokes < img.pixels().count() / 2, "too many strokes: {strokes}");
    }
}
