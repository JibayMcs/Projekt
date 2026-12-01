//! `texture.channel_mix`: each output channel is a weighted sum of the input channels, with
//! an offset added to it, using a 4x4 matrix. Presets give grayscale, inversion and channel
//! permutations.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct ChannelMix;

/// Rows of the matrix (output R, G, B, A) and the offsets, for the preset `preset`. The custom
/// preset (0) reads the matrix parameters `rr`...`aa` (`xy`: output `x` takes input `y`).
fn matrix(ctx: &Context<'_>) -> ([[f32; 4]; 4], [f32; 4]) {
    let gray = [0.2126, 0.7152, 0.0722, 0.0];
    let alpha = [0.0, 0.0, 0.0, 1.0];
    match ctx.params.int("preset") {
        1 => ([gray, gray, gray, alpha], [0.0; 4]),
        2 => ([[-1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], alpha], [1.0, 1.0, 1.0, 0.0]),
        3 => ([[0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], alpha], [0.0; 4]),
        4 => ([[0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], alpha], [0.0; 4]),
        5 => ([[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], alpha], [0.0; 4]),
        // Each channel takes the next one: R from G, G from B, B from R.
        6 => ([[0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 0.0], alpha], [0.0; 4]),
        _ => {
            let p = &ctx.params;
            let row = |c: &str| [p.float(&format!("{c}r")), p.float(&format!("{c}g")), p.float(&format!("{c}b")), p.float(&format!("{c}a"))];
            (
                [row("r"), row("g"), row("b"), row("a")],
                [p.float("offset_r"), p.float("offset_g"), p.float("offset_b"), p.float("offset_a")],
            )
        }
    }
}

impl Fullscreen for ChannelMix {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p, u.q, u.r, u.s: the rows of the matrix; u.t: the offsets.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(input, smp, in.uv, 0.0);
    return vec4<f32>(dot(u.p, c), dot(u.q, c), dot(u.r, c), dot(u.s, c)) + u.t;
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let (rows, offsets) = matrix(ctx);
        Uniforms { p: rows[0], q: rows[1], r: rows[2], s: rows[3], t: offsets, ..Default::default() }
    }
}

fullscreen!("texture.channel_mix", ChannelMix);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn mix(g: &mut History, color: [f32; 4], preset: i32) -> NodeId {
        let source = add_node(g, "texture.color");
        param(g, source, "color", ParamValue::Color(color));
        let n = add_node(g, "texture.channel_mix");
        link(g, source, n, "input");
        param(g, n, "preset", ParamValue::Int(preset));
        n
    }

    #[test]
    fn grayscale_gives_the_same_value_on_every_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = mix(&mut g, [1.0, 0.0, 0.0, 1.0], 1);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(10, 10).0;
        assert!(approx_eq(p[0], 54) && p[0] == p[1] && p[1] == p[2] && p[3] == 255, "{p:?}");
    }

    #[test]
    fn swapping_red_and_green_moves_the_red_to_green() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = mix(&mut g, [1.0, 0.0, 0.0, 1.0], 3);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 10).0, [0, 255, 0, 255]);
    }

    #[test]
    fn inversion_maps_black_to_white_and_keeps_alpha() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = mix(&mut g, [0.0, 0.0, 0.0, 0.5], 2);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(10, 10).0;
        assert!(approx_eq(p[0], 255) && approx_eq(p[1], 255) && approx_eq(p[2], 255) && approx_eq(p[3], 128), "{p:?}");
    }

    #[test]
    fn custom_identity_keeps_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = mix(&mut g, [0.2, 0.4, 0.6, 1.0], 0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 10).0, [51, 102, 153, 255]);
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.channel_mix");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
