//! `texture.color_map`: gradient of 2 to 5 colors over the luminance. The colors form a ring
//! (the last one wraps back to the first): an animated offset scrolls the bands seamlessly.
//! Posterization reduces the luminance to N levels before the gradient is read.
//!
//! Hand-written operator (not `Fullscreen`): the 5 colors do not fit in the free vec4s of a
//! standard `Uniforms`. `globals` therefore carries the 5th color, and the time is already
//! folded into the phase computed on the CPU.

use crate::{Context, Operator, Params, OpResult, Uniforms, header, operator};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p = (phase, posterization, color count, 0), u.q, u.r, u.s, u.t, u.globals = colors 1 to 5.
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    var l = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let n = u.p.y;
    if (n >= 2.0) {
        l = floor(clamp(l, 0.0, 0.99999) * n) / (n - 1.0);
    }
    let nb = u.p.z;
    let x = l * (nb - 1.0) / nb + u.p.x;
    let rho = fract(x) * nb;
    let k = min(i32(floor(rho)), i32(nb) - 1);
    let f = rho - floor(rho);
    var cs = array<vec4<f32>, 5>(u.q, u.r, u.s, u.t, u.globals);
    let c = mix(cs[k], cs[(k + 1) % i32(nb)], f);
    return vec4<f32>(c.rgb, c.a * e.a);
}
"#;

#[derive(Default)]
struct ColorMap;

impl Operator for ColorMap {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.float("speed") != 0.0
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline = ctx.pipeline("texture.color_map", &["input"], || format!("{}{}", header(&["input"]), FRAGMENT))?;
        let (phase, poster, count, c) = {
            let p = &ctx.params;
            (
                p.float("offset") + ctx.time * p.float("speed"),
                p.int("posterize").max(0) as f32,
                p.int("count").clamp(2, 5) as f32,
                [p.color("color_1"), p.color("color_2"), p.color("color_3"), p.color("color_4"), p.color("color_5")],
            )
        };
        let u = Uniforms {
            p: [phase.rem_euclid(1.0), poster, count, 0.0],
            q: c[0],
            r: c[1],
            s: c[2],
            t: c[3],
            globals: c[4],
            ..Default::default()
        };
        let input = ctx.view_or_empty("input");
        ctx.draw(&pipeline, &output.view, &u, &[&input]);
        Ok(OpResult::Image)
    }
}

operator!("texture.color_map", ColorMap);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn gray(g: &mut History, v: f32) -> projekt_graph::NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([v, v, v, 1.0]));
        c
    }

    /// Two colors: red then blue.
    fn two_colors(g: &mut History, k: projekt_graph::NodeId) {
        param(g, k, "count", ParamValue::Int(2));
        param(g, k, "color_1", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(g, k, "color_2", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn gradient_follows_luma() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let black = gray(&mut g, 0.0);
        let white = gray(&mut g, 1.0);
        let middle = gray(&mut g, 0.25);
        let k1 = add_node(&mut g, "texture.color_map");
        let k2 = add_node(&mut g, "texture.color_map");
        let k3 = add_node(&mut g, "texture.color_map");
        for (k, s) in [(k1, black), (k2, white), (k3, middle)] {
            link(&mut g, s, k, "input");
            two_colors(&mut g, k);
        }
        e.evaluate(g.graph(), 0.0, &[k1, k2, k3]).unwrap();
        // Black -> color 1, white -> color 2 (the last one of the ring, reached at 1).
        assert!(approx_eq(e.read_rgba8(k1).unwrap().get_pixel(2, 2).0[0], 255));
        assert!(approx_eq(e.read_rgba8(k2).unwrap().get_pixel(2, 2).0[2], 255));
        // Luminance 0.25: 1/4 of the way from red to blue, i.e. (0.75; 0; 0.25).
        let m = e.read_rgba8(k3).unwrap().get_pixel(2, 2).0;
        assert!(approx_eq(m[0], 191) && m[1] == 0 && approx_eq(m[2], 64), "{m:?}");
    }

    #[test]
    fn posterization_to_two_levels() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gray(&mut g, 0.3);
        let d = gray(&mut g, 0.7);
        let k1 = add_node(&mut g, "texture.color_map");
        let k2 = add_node(&mut g, "texture.color_map");
        for (k, s) in [(k1, c), (k2, d)] {
            link(&mut g, s, k, "input");
            two_colors(&mut g, k);
            param(&mut g, k, "posterize", ParamValue::Int(2));
        }
        e.evaluate(g.graph(), 0.0, &[k1, k2]).unwrap();
        // 0.3 falls to the low level (red), 0.7 to the high level (blue).
        assert_eq!(e.read_rgba8(k1).unwrap().get_pixel(2, 2).0, [255, 0, 0, 255]);
        assert_eq!(e.read_rgba8(k2).unwrap().get_pixel(2, 2).0, [0, 0, 255, 255]);
    }

    #[test]
    fn animated_offset_changes_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = gray(&mut g, 0.25);
        let k = add_node(&mut g, "texture.color_map");
        link(&mut g, s, k, "input");
        two_colors(&mut g, k);
        param(&mut g, k, "speed", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let before = e.read_rgba8(k).unwrap().get_pixel(2, 2).0;
        e.evaluate(g.graph(), 0.25, &[k]).unwrap();
        let after = e.read_rgba8(k).unwrap().get_pixel(2, 2).0;
        assert_ne!(before, after, "the offset must scroll the map");
    }
}
