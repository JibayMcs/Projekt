//! `texture.corner_pin`: projective warp (homography) of an image onto a free quad.
//!
//! The four corners are given in normalized output coordinates (origin top-left, like `uv`).
//! The shader works in inverse mode: each output pixel is mapped back to the source through
//! the inverse homography, so there is no hole and no overlap. Pixels outside the quad are
//! transparent (optional mask). The quality parameter supersamples each pixel on a regular
//! 1x1, 2x2 or 4x4 grid, which also antialiases the quad edges.

use crate::{Context, OpResult, Operator, Uniforms, header, operator};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xyz, u.q.xyz, u.r.xyz = rows of the inverse homography (output -> source uv).
    // u.s.x = taps per axis, u.s.y = 1 to mask outside the quad.
    let n = i32(u.s.x);
    let mask = u.s.y > 0.5;
    let pixel = 1.0 / max(u.globals.yz, vec2<f32>(1.0));
    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    var covered = 0.0;
    for (var j = 0; j < n; j++) {
        for (var i = 0; i < n; i++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / f32(n) - 0.5;
            let p = in.uv + offset * pixel;
            let v = vec3<f32>(dot(u.p.xyz, vec3<f32>(p, 1.0)), dot(u.q.xyz, vec3<f32>(p, 1.0)), dot(u.r.xyz, vec3<f32>(p, 1.0)));
            if (v.z <= 1e-6) {
                continue;
            }
            let st = v.xy / v.z;
            let inside = all(st >= vec2<f32>(0.0)) && all(st <= vec2<f32>(1.0));
            if (mask && !inside) {
                continue;
            }
            let c = textureSampleLevel(input, smp, clamp(st, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
            rgb += c.rgb;
            alpha += c.a;
            covered += 1.0;
        }
    }
    if (covered < 0.5) {
        return vec4<f32>(0.0);
    }
    // Straight color averaged over the covered taps, alpha reduced by the coverage.
    return vec4<f32>(rgb / covered, alpha / f32(n * n));
}
"#;

type Matrix = [[f64; 3]; 3];

/// Homography mapping the unit square (0,0) (1,0) (1,1) (0,1) onto the quad `corners`
/// (top-left, top-right, bottom-right, bottom-left). `None` if the quad is degenerate or
/// not convex (the warp would fold).
pub(crate) fn unit_square_to_quad(corners: [[f32; 2]; 4]) -> Option<Matrix> {
    let c: Vec<[f64; 2]> = corners.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]).collect();
    // Convex and non-degenerate: all cross products of consecutive edges have the same sign.
    let mut sign = 0.0f64;
    for i in 0..4 {
        let (a, b, d) = (c[i], c[(i + 1) % 4], c[(i + 2) % 4]);
        let cross = (b[0] - a[0]) * (d[1] - b[1]) - (b[1] - a[1]) * (d[0] - b[0]);
        if cross.abs() < 1e-9 || (sign != 0.0 && cross.signum() != sign) {
            return None;
        }
        sign = cross.signum();
    }
    let (x0, y0, x1, y1, x2, y2, x3, y3) = (c[0][0], c[0][1], c[1][0], c[1][1], c[2][0], c[2][1], c[3][0], c[3][1]);
    let sx = x0 - x1 + x2 - x3;
    let sy = y0 - y1 + y2 - y3;
    if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
        return Some([[x1 - x0, x3 - x0, x0], [y1 - y0, y3 - y0, y0], [0.0, 0.0, 1.0]]);
    }
    let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
    let den = dx1 * dy2 - dx2 * dy1;
    if den.abs() < 1e-12 {
        return None;
    }
    let g = (sx * dy2 - dx2 * sy) / den;
    let h = (dx1 * sy - sx * dy1) / den;
    Some([[x1 - x0 + g * x1, x3 - x0 + h * x3, x0], [y1 - y0 + g * y1, y3 - y0 + h * y3, y0], [g, h, 1.0]])
}

/// Applies a homography to a point.
#[cfg(test)]
pub(crate) fn apply(m: &Matrix, p: [f64; 2]) -> [f64; 2] {
    let w = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2];
    [(m[0][0] * p[0] + m[0][1] * p[1] + m[0][2]) / w, (m[1][0] * p[0] + m[1][1] * p[1] + m[1][2]) / w]
}

/// Inverse by the adjugate, scaled so that `w` is positive at the quad centroid (a negative
/// scale would otherwise make the shader reject the whole quad).
fn inverse(m: &Matrix, centroid: [f64; 2]) -> Option<Matrix> {
    let a = m;
    let cof = [
        [a[1][1] * a[2][2] - a[1][2] * a[2][1], a[0][2] * a[2][1] - a[0][1] * a[2][2], a[0][1] * a[1][2] - a[0][2] * a[1][1]],
        [a[1][2] * a[2][0] - a[1][0] * a[2][2], a[0][0] * a[2][2] - a[0][2] * a[2][0], a[0][2] * a[1][0] - a[0][0] * a[1][2]],
        [a[1][0] * a[2][1] - a[1][1] * a[2][0], a[0][1] * a[2][0] - a[0][0] * a[2][1], a[0][0] * a[1][1] - a[0][1] * a[1][0]],
    ];
    let det = a[0][0] * cof[0][0] + a[0][1] * cof[1][0] + a[0][2] * cof[2][0];
    if det.abs() < 1e-12 {
        return None;
    }
    let w = cof[2][0] * centroid[0] + cof[2][1] * centroid[1] + cof[2][2];
    let k = if w < 0.0 { -1.0 } else { 1.0 };
    let mut out = cof;
    for row in &mut out {
        for v in row.iter_mut() {
            *v *= k;
        }
    }
    Some(out)
}

#[derive(Default)]
struct CornerPin;

impl Operator for CornerPin {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let p = &ctx.params;
        let corners = [p.vec2("top_left"), p.vec2("top_right"), p.vec2("bottom_right"), p.vec2("bottom_left")];
        let degenerate = || projekt_i18n::t!("engine.texture.corner_pin.degenerate");
        let forward = unit_square_to_quad(corners).ok_or_else(degenerate)?;
        let centroid = corners.iter().fold([0.0f64; 2], |s, c| [s[0] + f64::from(c[0]) / 4.0, s[1] + f64::from(c[1]) / 4.0]);
        let h = inverse(&forward, centroid).ok_or_else(degenerate)?;
        let taps = match p.int("quality") {
            0 => 1.0,
            1 => 2.0,
            _ => 4.0,
        };
        let row = |r: [f64; 3]| [r[0] as f32, r[1] as f32, r[2] as f32, 0.0];
        let uniforms = Uniforms {
            p: row(h[0]),
            q: row(h[1]),
            r: row(h[2]),
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
            s: [taps, if p.bool("mask") { 1.0 } else { 0.0 }, 0.0, 0.0],
            t: [0.0; 4],
            ..Default::default()
        };
        let pipeline = ctx.pipeline("texture.corner_pin", &["input"], || format!("{}{}", header(&["input"]), FRAGMENT))?;
        let input = ctx.view_or_empty("input");
        ctx.draw(&pipeline, &output.view, &uniforms, &[&input]);
        Ok(OpResult::Image)
    }
}

operator!("texture.corner_pin", CornerPin);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    const TRAPEZOID: [[f32; 2]; 4] = [[0.25, 0.0], [0.75, 0.0], [1.0, 1.0], [0.0, 1.0]];

    #[test]
    fn homography_maps_the_unit_corners_onto_the_quad() {
        let m = unit_square_to_quad(TRAPEZOID).unwrap();
        for (unit, quad) in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].iter().zip(TRAPEZOID) {
            let q = apply(&m, *unit);
            assert!((q[0] - f64::from(quad[0])).abs() < 1e-9 && (q[1] - f64::from(quad[1])).abs() < 1e-9, "{unit:?} -> {q:?}");
        }
        // The center of the square lands on the intersection of the diagonals (1/3 of the
        // height for these widths 0.5 and 1), not on the midpoint.
        let c = apply(&m, [0.5, 0.5]);
        assert!((c[0] - 0.5).abs() < 1e-9 && (c[1] - 1.0 / 3.0).abs() < 1e-9, "{c:?}");
    }

    #[test]
    fn a_concave_or_flat_quad_is_rejected() {
        assert!(unit_square_to_quad([[0.0, 0.0], [1.0, 0.0], [0.5, 0.2], [0.0, 1.0]]).is_none());
        assert!(unit_square_to_quad([[0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [0.0, 0.0]]).is_none());
    }

    /// Checkerboard of 8x8 cells, black and white.
    fn checker(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
                 let c = (u32(floor(uv.x * 8.0)) + u32(floor(uv.y * 8.0))) % 2u; \
                 return vec4<f32>(f32(c), f32(c), f32(c), 1.0); }"
                    .into(),
            ),
        );
        s
    }

    /// Source whose color is its own uv: red = x, green = y.
    fn gradient(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(g, s, "code", ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv.x, uv.y, 0.0, 1.0); }".into()));
        s
    }

    fn pin(g: &mut History, source: NodeId, corners: [[f32; 2]; 4]) -> NodeId {
        let n = add_node(g, "texture.corner_pin");
        link(g, source, n, "input");
        for (name, c) in ["top_left", "top_right", "bottom_right", "bottom_left"].iter().zip(corners) {
            param(g, n, name, ParamValue::Vec2(c));
        }
        n
    }

    #[test]
    fn identity_corners_reproduce_the_checkerboard() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = checker(&mut g);
        let n = pin(&mut g, c, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        e.evaluate(g.graph(), 0.0, &[c, n]).unwrap();
        assert_eq!(e.error(n), None);
        let (src, out) = (e.read_rgba8(c).unwrap(), e.read_rgba8(n).unwrap());
        // At the center of cells, away from the borders, the pixels are identical.
        for (x, y) in [(4u32, 2u32), (12, 2), (20, 7), (36, 11), (52, 25), (60, 29)] {
            let (a, b) = (src.get_pixel(x, y).0, out.get_pixel(x, y).0);
            assert!((0..4).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= 2), "({x},{y}) {a:?} {b:?}");
        }
    }

    #[test]
    fn an_inset_quad_masks_the_outside_and_keeps_the_pattern_inside() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let n = pin(&mut g, c, [[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        assert_eq!(img.get_pixel(2, 2).0[3], 0, "outside the quad is transparent");
        assert_eq!(img.get_pixel(61, 33).0[3], 0);
        // Output center = source center.
        let p = img.get_pixel(32, 18).0;
        assert!(p[3] == 255 && (i32::from(p[0]) - 128).abs() < 12 && (i32::from(p[1]) - 128).abs() < 12, "{p:?}");
    }

    #[test]
    fn a_perspective_quad_lands_where_the_forward_homography_says() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let n = pin(&mut g, c, TRAPEZOID);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        let m = unit_square_to_quad(TRAPEZOID).unwrap();
        for st in [[0.5, 0.5], [0.5, 0.8], [0.8, 0.7], [0.2, 0.9]] {
            let q = apply(&m, st);
            let (x, y) = ((q[0] * 64.0).floor() as u32, (q[1] * 36.0).floor() as u32);
            let p = img.get_pixel(x, y).0;
            let expected = [st[0] * 255.0, st[1] * 255.0];
            assert!(p[3] > 200, "{st:?} -> ({x},{y}) {p:?}");
            assert!((f64::from(p[0]) - expected[0]).abs() < 30.0 && (f64::from(p[1]) - expected[1]).abs() < 30.0, "{st:?} -> ({x},{y}) {p:?}");
        }
        // The top edge is narrower than the bottom one: the top-left corner is masked.
        assert_eq!(img.get_pixel(2, 0).0[3], 0);
        assert!(img.get_pixel(2, 35).0[3] > 200);
    }

    #[test]
    fn a_folded_quad_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let n = pin(&mut g, c, [[0.0, 0.0], [1.0, 0.0], [0.5, 0.1], [0.0, 1.0]]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
