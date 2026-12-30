//! `texture.antialias`: FXAA in one fullscreen pass.
//!
//! Written for Projekt after the published FXAA technique (luminance edge detection, search of
//! both ends of the edge, sub-pixel offset across it). The luminance is bounded to `[0, 1)` so
//! that HDR values do not dominate the contrast tests. A pixel without local contrast, and the
//! alpha of every pixel, come out as they went in.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Antialias;

impl Fullscreen for Antialias {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (quality, threshold, intensity, 0)
    const FRAGMENT: &'static str = r#"
// Perceptual luminance, bounded whatever the dynamic range.
fn luma(c: vec3<f32>) -> f32 {
    let l = dot(max(c, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    return sqrt(l / (1.0 + l));
}

fn tap(uv: vec2<f32>) -> f32 {
    return luma(textureSampleLevel(input, smp, uv, 0.0).rgb);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let t = 1.0 / vec2<f32>(textureDimensions(input));
    let center = textureSampleLevel(input, smp, uv, 0.0);
    let m = luma(center.rgb);
    let n = tap(uv + vec2<f32>(0.0, -t.y));
    let s = tap(uv + vec2<f32>(0.0, t.y));
    let w = tap(uv + vec2<f32>(-t.x, 0.0));
    let e = tap(uv + vec2<f32>(t.x, 0.0));
    let hi = max(m, max(max(n, s), max(w, e)));
    let lo = min(m, min(min(n, s), min(w, e)));
    let range = hi - lo;
    // Flat area (a range of 0 always ends here): the pixel is copied as it is.
    if (u.p.z <= 0.0 || range <= max(min(u.p.y, 0.0312), hi * u.p.y)) {
        return center;
    }
    let nw = tap(uv + vec2<f32>(-t.x, -t.y));
    let ne = tap(uv + vec2<f32>(t.x, -t.y));
    let sw = tap(uv + vec2<f32>(-t.x, t.y));
    let se = tap(uv + vec2<f32>(t.x, t.y));

    // Sub-pixel term, for details thinner than a pixel.
    let average = (2.0 * (n + s + w + e) + nw + ne + sw + se) / 12.0;
    let k = smoothstep(0.0, 1.0, clamp(abs(average - m) / range, 0.0, 1.0));
    let subpixel = k * k * 0.75;

    let edge_h = abs(nw + sw - 2.0 * w) + 2.0 * abs(n + s - 2.0 * m) + abs(ne + se - 2.0 * e);
    let edge_v = abs(nw + ne - 2.0 * n) + 2.0 * abs(w + e - 2.0 * m) + abs(sw + se - 2.0 * s);
    let horizontal = edge_h >= edge_v;

    // Side of the edge: the neighbor across it with the steepest gradient.
    let a = select(w, n, horizontal);
    let b = select(e, s, horizontal);
    let first = abs(a - m) >= abs(b - m);
    let gradient = 0.25 * max(abs(a - m), abs(b - m));
    let local = 0.5 * (m + select(b, a, first));
    let across = select(t.x, t.y, horizontal) * select(1.0, -1.0, first);
    let normal = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), horizontal);
    let along = select(vec2<f32>(0.0, t.y), vec2<f32>(t.x, 0.0), horizontal);

    // Walks on the boundary between the two sides, in both directions, up to the ends.
    var steps = array<f32, 12>(1.0, 1.0, 1.0, 1.0, 1.0, 1.5, 2.0, 2.0, 2.0, 2.0, 4.0, 8.0);
    let count = 4 + 4 * clamp(i32(u.p.x), 0, 2);
    let start = uv + normal * (across * 0.5);
    var p0 = start;
    var p1 = start;
    var end0 = 0.0;
    var end1 = 0.0;
    var done0 = false;
    var done1 = false;
    for (var i = 0; i < count; i = i + 1) {
        if (!done0) {
            p0 -= along * steps[i];
            end0 = tap(p0) - local;
            done0 = abs(end0) >= gradient;
        }
        if (!done1) {
            p1 += along * steps[i];
            end1 = tap(p1) - local;
            done1 = abs(end1) >= gradient;
        }
        if (done0 && done1) {
            break;
        }
    }
    let d0 = select(uv.y - p0.y, uv.x - p0.x, horizontal);
    let d1 = select(p1.y - uv.y, p1.x - uv.x, horizontal);
    // Offset only if the nearest end goes the other way than the pixel.
    let end = select(end1, end0, d0 < d1);
    var offset = 0.0;
    if ((end < 0.0) != (m - local < 0.0)) {
        offset = 0.5 - min(d0, d1) / max(d0 + d1, 1e-6);
    }
    let moved = uv + normal * (across * max(offset, subpixel));
    let smoothed = textureSampleLevel(input, smp, moved, 0.0).rgb;
    return vec4<f32>(mix(center.rgb, smoothed, u.p.z), center.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = ctx.params;
        Uniforms::p([p.int("quality") as f32, p.float("threshold"), p.float("intensity"), 0.0])
    }
}

fullscreen!("texture.antialias", Antialias);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// A `texture.shader` with this image function, then the antialiasing.
    fn setup(g: &mut History, body: &str) -> (NodeId, NodeId) {
        let s = add_node(g, "texture.shader");
        let code = format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ {body} }}");
        param(g, s, "code", ParamValue::Text(code));
        let a = add_node(g, "texture.antialias");
        link(g, s, a, "input");
        (s, a)
    }

    /// Black below a slanted line, white above, with a horizontal alpha ramp.
    const EDGE: &str = "let v = select(0.0, 1.0, uv.y < 0.2 + 0.3 * uv.x); return vec4<f32>(v, v, v, 0.5 + 0.5 * uv.x);";

    #[test]
    fn a_uniform_image_is_unchanged() {
        let Some(mut e) = engine() else { return };
        for body in ["return vec4<f32>(0.2, 0.4, 0.6, 0.8);", "return vec4<f32>(7.0, 3.0, 0.0, 1.0);"] {
            let mut g = History::new(Graph::new());
            let (s, a) = setup(&mut g, body);
            param(&mut g, a, "threshold", ParamValue::Float(0.0));
            e.evaluate(g.graph(), 0.0, &[a]).unwrap();
            assert_eq!(e.error(a), None);
            assert_eq!(e.read_rgba8(a).unwrap(), e.read_rgba8(s).unwrap());
        }
    }

    #[test]
    fn edges_are_softened_and_flat_areas_and_alpha_kept() {
        let Some(mut e) = engine() else { return };
        for quality in 0..3 {
            let mut g = History::new(Graph::new());
            let (s, a) = setup(&mut g, EDGE);
            int(&mut g, a, "quality", quality);
            e.evaluate(g.graph(), 0.0, &[a]).unwrap();
            assert_eq!(e.error(a), None);
            let (before, after) = (e.read_rgba8(s).unwrap(), e.read_rgba8(a).unwrap());
            let soft = after.pixels().filter(|p| p.0[0] > 8 && p.0[0] < 247).count();
            assert!(soft >= 16, "quality {quality}: {soft} intermediate pixels");
            for (x, y, p) in after.enumerate_pixels() {
                assert_eq!(p.0[3], before.get_pixel(x, y).0[3], "alpha at {x},{y}");
                // Three pixels or more away from the line: untouched.
                let line = (0.2 + 0.3 * (x as f32 + 0.5) / 64.0) * 36.0;
                if (y as f32 + 0.5 - line).abs() > 3.0 {
                    assert_eq!(p, before.get_pixel(x, y), "flat pixel {x},{y}");
                }
            }
        }
    }

    #[test]
    fn hdr_edges_are_softened_and_zero_intensity_changes_nothing() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // HDR step between 0 and 8, read back through an eighth of its value.
        let (s, a) = setup(&mut g, "let v = select(0.0, 8.0, uv.y < 0.2 + 0.3 * uv.x); return vec4<f32>(v, v, v, 1.0);");
        let m = add_node(&mut g, "texture.shader");
        let code = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(sample_texture(a, uv).rgb / 8.0, 1.0); }";
        param(&mut g, m, "code", ParamValue::Text(code.into()));
        link(&mut g, a, m, "a");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(e.error(m), None);
        assert!(e.read_rgba8(m).unwrap().pixels().any(|p| p.0[0] > 8 && p.0[0] < 247));
        param(&mut g, a, "intensity", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        assert_eq!(e.read_rgba8(a).unwrap(), e.read_rgba8(s).unwrap());
    }
}
