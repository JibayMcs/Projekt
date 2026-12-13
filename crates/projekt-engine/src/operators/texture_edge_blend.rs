//! `texture.edge_blend`: soft edge between two overlapping projectors (fullscreen operator).
//!
//! Each side has a blend width `w` (a fraction of the image, 0 to 0.5). For a pixel at
//! distance `d` from that outer edge (0 at the edge, `d = uv.x` on the left side):
//!
//! - ramp `r = clamp(d / w, 0, 1)`, then `s = smoothstep(r)` (`3r^2 - 2r^3`);
//! - shape `shape(r) = 0.5 + 0.5 * sign(u) * |u|^(1/curve)` with `u = 2s - 1`. For
//!   `curve = 1` the shape is `smoothstep(r)`; for other curves it bends the ramp, and it stays
//!   symmetric: `shape(r) + shape(1 - r) = 1`;
//! - the shapes of the sides are multiplied (`shape_x * shape_y`, the linear-light weight);
//! - the weight applied to the encoded signal is `pow(shape, 1 / gamma)`.
//!
//! A projector with gamma `g` emits `encoded^g`, so its light is `shape`. Two projectors
//! with complementary ramps (`r` and `1 - r`) then add up to `shape(r) + shape(1 - r) = 1`:
//! the overlap is uniform in linear light.
//!
//! `black_level` lifts the blacks of the blend zones: the output is
//! `color * weight + black_level * (1 - weight)`, so a pixel with weight 0 is `black_level`.
//! With all widths at 0 the weight is 1 everywhere and the output is the input.
//!
//! `show_zones` dims the image and colors the blend zones (red where the weight is 0, green
//! where it is 1) to set up the overlap.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct EdgeBlend;

impl Fullscreen for EdgeBlend {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (left, right, top, bottom) widths, u.q = (curve, gamma, black_level, show_zones).
    const FRAGMENT: &'static str = r#"
fn ramp_shape(d: f32, w: f32, curve: f32) -> f32 {
    if (w <= 0.0) {
        return 1.0;
    }
    let r = clamp(d / w, 0.0, 1.0);
    let s = r * r * (3.0 - 2.0 * r);
    let uu = 2.0 * s - 1.0;
    return 0.5 + 0.5 * sign(uu) * pow(abs(uu), 1.0 / curve);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let curve = max(u.q.x, 0.0001);
    let gamma = max(u.q.y, 0.0001);
    let shape = ramp_shape(in.uv.x, u.p.x, curve)
        * ramp_shape(1.0 - in.uv.x, u.p.y, curve)
        * ramp_shape(in.uv.y, u.p.z, curve)
        * ramp_shape(1.0 - in.uv.y, u.p.w, curve);
    let weight = pow(shape, 1.0 / gamma);
    var rgb = e.rgb * weight + vec3<f32>(u.q.z) * (1.0 - weight);
    if (u.q.w > 0.5) {
        let zone = select(0.0, 1.0, shape < 0.999);
        let zone_color = mix(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), shape);
        rgb = mix(e.rgb * 0.25, zone_color, zone);
    }
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), e.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.float("left"), p.float("right"), p.float("top"), p.float("bottom")],
            q: [
                p.float("curve"),
                p.float("gamma"),
                p.float("black_level"),
                if p.bool("show_zones") { 1.0 } else { 0.0 },
            ],
            ..Default::default()
        }
    }
}

fullscreen!("texture.edge_blend", EdgeBlend);

/// Shape of one side's ramp, the same formula as `ramp_shape` in the WGSL fragment.
/// `distance` is measured from the outer edge of the image, `width` is the blend width.
#[cfg(test)]
fn ramp_shape(distance: f32, width: f32, curve: f32) -> f32 {
    if width <= 0.0 {
        return 1.0;
    }
    let r = (distance / width).clamp(0.0, 1.0);
    let s = r * r * (3.0 - 2.0 * r);
    let u = 2.0 * s - 1.0;
    0.5 + 0.5 * u.signum() * u.abs().powf(1.0 / curve)
}

#[cfg(test)]
mod tests {
    use super::ramp_shape;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Weight applied to the encoded signal, and the light it gives once emitted.
    fn light(shape: f32, gamma: f32) -> f32 {
        shape.powf(1.0 / gamma).powf(gamma)
    }

    #[test]
    fn edge_blend_ramp_is_monotone() {
        for curve in [0.5_f32, 1.0, 2.0] {
            let width = 0.2;
            assert_eq!(ramp_shape(0.0, width, curve), 0.0, "curve {curve}");
            assert_eq!(ramp_shape(width, width, curve), 1.0, "curve {curve}");
            let mut previous = 0.0_f32;
            for i in 0..=100 {
                let d = width * i as f32 / 100.0;
                let v = ramp_shape(d, width, curve);
                assert!(v + 1e-6 >= previous, "not monotone at {d} (curve {curve}): {v} < {previous}");
                previous = v;
            }
        }
    }

    #[test]
    fn edge_blend_complementary_ramps_sum_to_one_in_linear_light() {
        // Two projectors overlap on a zone of width `w`: each one ramps down towards its own
        // outer edge, so at distance `x` from the left edge the right projector sits at `w - x`.
        let w = 0.3;
        for gamma in [1.0_f32, 2.2] {
            for curve in [0.5_f32, 1.0, 2.0] {
                for i in 0..=60 {
                    let x = w * i as f32 / 60.0;
                    let sum = light(ramp_shape(x, w, curve), gamma) + light(ramp_shape(w - x, w, curve), gamma);
                    assert!((sum - 1.0).abs() < 1e-4, "sum {sum} at x {x} (gamma {gamma}, curve {curve})");
                }
            }
        }
    }

    #[test]
    fn edge_blend_zero_widths_is_identity() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([0.2, 0.6, 0.9, 1.0]));
        let n = add_node(&mut g, "texture.edge_blend");
        link(&mut g, c, n, "input");
        param(&mut g, n, "black_level", ParamValue::Float(0.15));
        e.evaluate(g.graph(), 0.0, &[c, n]).unwrap();
        let input = e.read_rgba8(c).unwrap();
        let output = e.read_rgba8(n).unwrap();
        assert_eq!(input.as_raw(), output.as_raw());
    }

    #[test]
    fn edge_blend_ramp_on_gpu_is_monotone() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        let n = add_node(&mut g, "texture.edge_blend");
        link(&mut g, c, n, "input");
        param(&mut g, n, "left", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        let row: Vec<u8> = (0..img.width()).map(|x| img.get_pixel(x, img.height() / 2).0[0]).collect();
        assert!(row[0] < 30, "outer edge should be dark: {row:?}");
        assert!(row.windows(2).all(|p| u16::from(p[1]) + 1 >= u16::from(p[0])), "ramp not monotone: {row:?}");
        // Past the blend width (a quarter of the 64 pixels), the image is untouched.
        assert!(row[20..].iter().all(|&v| v >= 254), "{row:?}");
    }
}
