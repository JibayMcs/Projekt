//! `texture.mirror`: horizontal, vertical or double symmetry, and a kaleidoscope with N segments.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Mirror;

impl Fullscreen for Mirror {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (mode, segments, angle in radians, 0), u.q.xy = center in uv.
    // Work is done in an aspect-corrected space (x scaled by width / height), rotated by the angle.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let aspect = u.globals.y / max(u.globals.z, 1.0);
    let mode = i32(round(u.p.x));
    let ca = cos(u.p.z);
    let sa = sin(u.p.z);
    var d = in.uv - u.q.xy;
    d.x = d.x * aspect;
    // Into the rotated frame.
    var r = vec2<f32>(d.x * ca + d.y * sa, -d.x * sa + d.y * ca);
    if (mode == 3) {
        let radius = length(r);
        let seg = 6.2831853 / max(u.p.y, 2.0);
        var a = atan2(r.y, r.x);
        a = a - seg * floor(a / seg);
        if (a > seg * 0.5) {
            a = seg - a;
        }
        r = radius * vec2<f32>(cos(a), sin(a));
    } else {
        if (mode == 0 || mode == 2) {
            r.x = -abs(r.x);
        }
        if (mode == 1 || mode == 2) {
            r.y = -abs(r.y);
        }
    }
    // Back to the image frame.
    var s = vec2<f32>(r.x * ca - r.y * sa, r.x * sa + r.y * ca);
    s.x = s.x / aspect;
    return textureSampleLevel(input, smp, u.q.xy + s, 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let c = p.vec2("center");
        Uniforms {
            p: [
                p.int("mode") as f32,
                p.int("segments") as f32,
                p.float("angle").to_radians(),
                0.0,
            ],
            q: [c[0], c[1], 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.mirror", Mirror);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Red on the left half, blue on the right half, green only in the upper-left quarter.
    fn pattern(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
                 if (uv.x < 0.5 && uv.y < 0.5) { return vec4<f32>(0.0, 1.0, 0.0, 1.0); } \
                 if (uv.x < 0.5) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); } \
                 return vec4<f32>(0.0, 0.0, 1.0, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn run(mode: i32) -> image::RgbaImage {
        let mut e = engine().expect("engine");
        let mut g = History::new(Graph::new());
        let p = pattern(&mut g);
        let n = add_node(&mut g, "texture.mirror");
        link(&mut g, p, n, "input");
        int(&mut g, n, "mode", mode);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        e.read_rgba8(n).unwrap()
    }

    #[test]
    fn horizontal_copies_the_left_half_to_the_right() {
        if engine().is_none() {
            return;
        }
        let img = run(0);
        // Right side shows the left side's content: green at the top, red at the bottom.
        assert_eq!(img.get_pixel(60, 3).0[1], 255, "{:?}", img.get_pixel(60, 3));
        assert_eq!(img.get_pixel(60, 32).0[0], 255);
        assert_eq!(img.get_pixel(3, 32).0[0], 255);
    }

    #[test]
    fn vertical_copies_the_top_half_to_the_bottom() {
        if engine().is_none() {
            return;
        }
        let img = run(1);
        // Top: green on the left, blue on the right; the bottom mirrors it.
        assert_eq!(img.get_pixel(3, 32).0[1], 255);
        assert_eq!(img.get_pixel(60, 32).0[2], 255);
    }

    #[test]
    fn both_gives_the_top_left_quarter_everywhere() {
        if engine().is_none() {
            return;
        }
        let img = run(2);
        for (x, y) in [(3, 3), (60, 3), (3, 32), (60, 32)] {
            let p = img.get_pixel(x, y).0;
            assert!(p[1] == 255 && p[0] == 0 && p[2] == 0, "({x},{y}) {p:?}");
        }
    }

    #[test]
    fn kaleidoscope_is_symmetric_about_the_segment_axis() {
        if engine().is_none() {
            return;
        }
        let mut e = engine().unwrap();
        let mut g = History::new(Graph::new());
        let p = pattern(&mut g);
        let n = add_node(&mut g, "texture.mirror");
        link(&mut g, p, n, "input");
        int(&mut g, n, "mode", 3);
        int(&mut g, n, "segments", 4);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let img = e.read_rgba8(n).unwrap();
        // 4 segments: mirror axes at 0 and 45 degrees, so the image is symmetric
        // under the swap of the axes x and y (offsets from the center, square test).
        for (k, y) in [(8u32, 20u32), (5, 27), (10, 10)] {
            let a = img.get_pixel(32 + k, y).0;
            let b = img.get_pixel(31 - k, y).0;
            assert_eq!(a, b, "left/right symmetry at ({k},{y})");
        }
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.mirror");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
