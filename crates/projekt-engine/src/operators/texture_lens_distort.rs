//! `texture.lens_distort`: Brown-Conrady lens model, the one of the usual camera calibrations.
//!
//! A pixel is expressed as `n = (uv - center) * size / (focal * width)`. The model maps an
//! ideal point to the point the lens shows (`D`):
//!
//! - `x_d = x (1 + k1 r2 + k2 r4 + k3 r6) + 2 p1 x y + p2 (r2 + 2 x2)`
//! - `y_d = y (1 + k1 r2 + k2 r4 + k3 r6) + p1 (r2 + 2 y2) + 2 p2 x y`
//!
//! The shader reads the input backwards from each output pixel. "Correct" reads `D(n / zoom)`
//! (undistorted picture of a camera). "Distort" reads `zoom * D^-1(n)`, solved by Newton
//! iterations (pre-warp for a projector): with the same settings the two modes cancel out.
//! Pixels with no source (outside the input, or beyond the fold of the polynomial) are
//! transparent.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

const FRAGMENT: &str = r#"
fn radial(p: vec2<f32>) -> f32 {
    let r2 = dot(p, p);
    return 1.0 + r2 * (u.p.x + r2 * (u.p.y + r2 * u.p.z));
}

fn distort(p: vec2<f32>) -> vec2<f32> {
    let r2 = dot(p, p);
    let t = u.q.xy;
    let xy = p.x * p.y;
    return p * radial(p) + vec2<f32>(
        2.0 * t.x * xy + t.y * (r2 + 2.0 * p.x * p.x),
        t.x * (r2 + 2.0 * p.y * p.y) + 2.0 * t.y * xy,
    );
}

// Jacobian of `distort`: columns are the derivatives along x and y.
fn jacobian(p: vec2<f32>) -> mat2x2<f32> {
    let r2 = dot(p, p);
    let t = u.q.xy;
    let d = u.p.x + r2 * (2.0 * u.p.y + r2 * 3.0 * u.p.z);
    let k = radial(p);
    let cross = 2.0 * p.x * p.y * d + 2.0 * t.x * p.x + 2.0 * t.y * p.y;
    return mat2x2<f32>(
        vec2<f32>(k + 2.0 * p.x * p.x * d + 2.0 * t.x * p.y + 6.0 * t.y * p.x, cross),
        vec2<f32>(cross, k + 2.0 * p.y * p.y * d + 6.0 * t.x * p.y + 2.0 * t.y * p.x),
    );
}

fn determinant2(m: mat2x2<f32>) -> f32 {
    return m[0].x * m[1].y - m[1].x * m[0].y;
}

fn undistort(target_point: vec2<f32>) -> vec2<f32> {
    var p = target_point;
    for (var i = 0; i < 12; i++) {
        let j = jacobian(p);
        let det = determinant2(j);
        if (abs(det) < 1e-6) {
            break;
        }
        let e = distort(p) - target_point;
        p -= vec2<f32>(j[1].y * e.x - j[1].x * e.y, j[0].x * e.y - j[0].y * e.x) / det;
    }
    return p;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p = (k1, k2, k3, mode), u.q = (p1, p2, center), u.r = (focal, zoom, 0, 0).
    let size = u.globals.yz;
    let scale = size / (u.r.x * size.x);
    let n = (in.uv - u.q.zw) * scale;
    var point = n / u.r.y;
    var source = distort(point);
    var valid = true;
    if (u.p.w > 0.5) {
        point = undistort(n);
        valid = length(distort(point) - n) < 1e-3;
        source = point * u.r.y;
    }
    valid = valid && radial(point) > 0.0 && determinant2(jacobian(point)) > 0.0;
    let uv = source / scale + u.q.zw;
    // Half a thousandth of tolerance: rounding must not eat the border pixels.
    let inside = all(uv >= vec2<f32>(-0.0005)) && all(uv <= vec2<f32>(1.0005));
    let color = textureSampleLevel(input, smp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return select(vec4<f32>(0.0), color, valid && inside);
}
"#;

struct LensDistort;

impl Fullscreen for LensDistort {
    const FRAGMENT: &'static str = FRAGMENT;
    const INPUTS: &'static [&'static str] = &["input"];

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let center = p.vec2("center");
        Uniforms {
            p: [p.float("k1"), p.float("k2"), p.float("k3"), p.int("mode").clamp(0, 1) as f32],
            q: [p.float("p1"), p.float("p2"), center[0], center[1]],
            r: [p.float("focal").max(0.01), p.float("zoom").max(0.01), 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.lens_distort", LensDistort);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    const WIDTH: u32 = 128;
    const HEIGHT: u32 = 72;

    /// Source whose color is its own uv: red = x, green = y.
    fn gradient(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(g, s, "code", ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv.x, uv.y, 0.0, 1.0); }".into()));
        s
    }

    fn lens(g: &mut History, source: NodeId, mode: i32, values: &[(&str, f32)]) -> NodeId {
        let n = add_node(g, "texture.lens_distort");
        link(g, source, n, "input");
        param(g, n, "mode", ParamValue::Int(mode));
        for (name, v) in values {
            param(g, n, name, ParamValue::Float(*v));
        }
        n
    }

    fn pixels(e: &mut crate::Engine, g: &History, n: NodeId) -> image::RgbaImage {
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        e.read_rgba8(n).unwrap()
    }

    /// Largest difference of red and green in the central part of two images.
    fn central_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> u8 {
        let mut worst = 0;
        for y in HEIGHT / 5..HEIGHT * 4 / 5 {
            for x in WIDTH / 5..WIDTH * 4 / 5 {
                let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
                assert_eq!(q[3], 255, "({x}, {y}) is transparent");
                worst = worst.max(p[0].abs_diff(q[0])).max(p[1].abs_diff(q[1]));
            }
        }
        worst
    }

    #[test]
    fn no_coefficient_is_the_identity() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(WIDTH, HEIGHT);
        let mut g = History::new(Graph::new());
        let s = gradient(&mut g);
        let source = pixels(&mut e, &g, s);
        for mode in [0, 1] {
            let n = lens(&mut g, s, mode, &[]);
            let out = pixels(&mut e, &g, n);
            for (a, b) in source.pixels().zip(out.pixels()) {
                assert!((0..4).all(|i| approx_eq(a.0[i], b.0[i])), "mode {mode}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn correction_reads_the_brown_conrady_point() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(WIDTH, HEIGHT);
        let mut g = History::new(Graph::new());
        let s = gradient(&mut g);
        let (k1, k2, p1, p2) = (-0.2f32, 0.05f32, 0.03f32, -0.02f32);
        let n = lens(&mut g, s, 0, &[("k1", k1), ("k2", k2), ("p1", p1), ("p2", p2)]);
        let out = pixels(&mut e, &g, n);
        for (px, py) in [(20u32, 10u32), (100, 20), (30, 60), (110, 64)] {
            let (u, v) = ((px as f32 + 0.5) / WIDTH as f32, (py as f32 + 0.5) / HEIGHT as f32);
            // Focal 0.5: n.x = 1 at the left and right edges.
            let (x, y) = ((u - 0.5) * 2.0, (v - 0.5) * 2.0 * HEIGHT as f32 / WIDTH as f32);
            let r2 = x * x + y * y;
            let radial = 1.0 + k1 * r2 + k2 * r2 * r2;
            let xd = x * radial + 2.0 * p1 * x * y + p2 * (r2 + 2.0 * x * x);
            let yd = y * radial + p1 * (r2 + 2.0 * y * y) + 2.0 * p2 * x * y;
            let expected = [(xd / 2.0 + 0.5) * 255.0, (yd / 2.0 * WIDTH as f32 / HEIGHT as f32 + 0.5) * 255.0];
            let got = out.get_pixel(px, py).0;
            assert!(
                (f32::from(got[0]) - expected[0]).abs() <= 2.0 && (f32::from(got[1]) - expected[1]).abs() <= 2.0,
                "({px}, {py}): {got:?}, expected {expected:?}"
            );
        }
    }

    #[test]
    fn distorting_a_corrected_image_gives_it_back() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(WIDTH, HEIGHT);
        let mut g = History::new(Graph::new());
        let s = gradient(&mut g);
        let settings = [("k1", -0.2), ("k2", 0.05), ("k3", -0.01), ("p1", 0.03), ("p2", -0.02), ("zoom", 1.1)];
        let corrected = lens(&mut g, s, 0, &settings);
        let back = lens(&mut g, corrected, 1, &settings);
        let source = pixels(&mut e, &g, s);
        let middle = pixels(&mut e, &g, corrected);
        let out = pixels(&mut e, &g, back);
        assert!(central_difference(&source, &middle) > 5, "the correction must move pixels");
        let worst = central_difference(&source, &out);
        assert!(worst <= 3, "difference after the round trip: {worst}");
    }
}
