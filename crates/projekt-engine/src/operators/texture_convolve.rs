//! `texture.convolve`: a 3x3 or 5x5 kernel (emboss, sharpen, edges, blur presets, or custom),
//! with a bias, mixed with the input by a strength.
//!
//! A 5x5 kernel has 25 coefficients and a pass has 20 uniform slots, so the kernel runs in
//! two passes: the first sums rows 0 to 3 into a 16-bit work texture (negative values are
//! kept), the second adds row 4, the bias and the mix with the input.

use crate::{Context, FullscreenPipeline, NodeTexture, OpResult, Operator, Uniforms, header, operator};
use projekt_graph::TextureFormat;

/// First pass: coefficients 0 to 19 (rows 0 to 3, row-major, `row = dy + 2`).
const FIRST: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p, u.q, u.r, u.s, u.t: the coefficients 0 to 19. u.globals.y / .z: width / height.
    let texel = vec2<f32>(1.0 / u.globals.y, 1.0 / u.globals.z);
    var ks = array<vec4<f32>, 5>(u.p, u.q, u.r, u.s, u.t);
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 20; i++) {
        let k = ks[i / 4][i % 4];
        let o = vec2<f32>(f32(i % 5 - 2), f32(i / 5 - 2)) * texel;
        acc += k * textureSampleLevel(input, smp, in.uv + o, 0.0);
    }
    return acc;
}
"#;

/// Second pass: row 4 (coefficients 20 to 24), the bias and the mix with the input.
const SECOND: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p = coefficients 20 to 23, u.q.x = coefficient 24, u.s.x = strength, u.s.y = bias.
    // `work` holds the sum of the first pass.
    let texel = vec2<f32>(1.0 / u.globals.y, 1.0 / u.globals.z);
    let kb = array<f32, 5>(u.p.x, u.p.y, u.p.z, u.p.w, u.q.x);
    var acc = textureSampleLevel(work, smp, in.uv, 0.0);
    for (var i = 0; i < 5; i++) {
        let o = vec2<f32>(f32(i - 2), 2.0) * texel;
        acc += kb[i] * textureSampleLevel(input, smp, in.uv + o, 0.0);
    }
    let src = textureSampleLevel(input, smp, in.uv, 0.0);
    let conv = vec4<f32>(acc.rgb + vec3<f32>(u.s.y), src.a);
    return mix(src, conv, u.s.x);
}
"#;

/// Presets are 3x3 kernels (row-major) and their bias; they sit at the centre of the 5x5 grid.
const PRESET_RELIEF: ([f32; 9], f32) = ([-2.0, -1.0, 0.0, -1.0, 1.0, 1.0, 0.0, 1.0, 2.0], 0.5);
const PRESET_SHARPEN: ([f32; 9], f32) = ([0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0], 0.0);
const PRESET_EDGES: ([f32; 9], f32) = ([-1.0, -1.0, -1.0, -1.0, 8.0, -1.0, -1.0, -1.0, -1.0], 0.0);
const PRESET_BLUR: ([f32; 9], f32) = ([1.0, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0], 0.0);

/// The 5x5 kernel (row-major, 25 coefficients) and the bias: the preset, or the custom
/// parameters `k<row><column>`. With the 3x3 size the outer ring is set to zero.
fn kernel(ctx: &Context<'_>) -> ([f32; 25], f32) {
    let p = &ctx.params;
    let mut k = [0.0f32; 25];
    let preset = match p.int("preset") {
        1 => Some(PRESET_RELIEF),
        2 => Some(PRESET_SHARPEN),
        3 => Some(PRESET_EDGES),
        4 => Some(PRESET_BLUR),
        _ => None,
    };
    let bias = match preset {
        Some((inner, bias)) => {
            for row in 0..3 {
                for column in 0..3 {
                    k[(row + 1) * 5 + column + 1] = inner[row * 3 + column];
                }
            }
            bias
        }
        None => {
            for row in 0..5 {
                for column in 0..5 {
                    k[row * 5 + column] = p.float(&format!("k{row}{column}"));
                }
            }
            p.float("bias")
        }
    };
    if p.int("size") == 0 {
        for row in 0..5 {
            for column in 0..5 {
                if row == 0 || row == 4 || column == 0 || column == 4 {
                    k[row * 5 + column] = 0.0;
                }
            }
        }
    }
    (k, bias)
}

/// Four consecutive coefficients of the kernel, from `at`.
fn slot(k: &[f32; 25], at: usize) -> [f32; 4] {
    [k[at], k[at + 1], k[at + 2], k[at + 3]]
}

#[derive(Default)]
struct Convolve {
    /// Pipeline of the first pass, with a 16-bit target (compiled on first use).
    first: Option<FullscreenPipeline>,
    /// Sum of the first twenty taps, kept from one frame to the next.
    work: Option<NodeTexture>,
}

impl Operator for Convolve {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        if self.first.is_none() {
            let source = format!("{}{}", header(&["input"]), FIRST);
            let pipeline = FullscreenPipeline::compile(ctx.device, "texture.convolve.first", &source, 1, wgpu::TextureFormat::Rgba16Float)?;
            self.first = Some(pipeline);
        }
        let second = ctx.pipeline("texture.convolve.second", &["input", "work"], || {
            format!("{}{}", header(&["input", "work"]), SECOND)
        })?;

        let (w, h) = (output.width, output.height);
        if !self.work.as_ref().is_some_and(|t| (t.width, t.height) == (w, h)) {
            self.work = Some(ctx.create_texture(w, h, TextureFormat::Rgba16Float));
        }
        let work = self.work.as_ref().unwrap();

        let (k, bias) = kernel(ctx);
        let strength = ctx.params.float("strength");
        let input = ctx.view_or_empty("input");
        // `draw` does not fill `globals` (only the fullscreen operators do): the texel size needs it.
        let globals = [0.0, w as f32, h as f32, 0.0];
        let first_uniforms = Uniforms {
            p: slot(&k, 0),
            q: slot(&k, 4),
            r: slot(&k, 8),
            s: slot(&k, 12),
            t: slot(&k, 16),
            globals,
            ..Default::default()
        };
        ctx.draw(self.first.as_ref().unwrap(), &work.view, &first_uniforms, &[&input]);
        let second_uniforms = Uniforms {
            p: slot(&k, 20),
            q: [k[24], 0.0, 0.0, 0.0],
            s: [strength, bias, 0.0, 0.0],
            globals,
            ..Default::default()
        };
        ctx.draw(&second, &output.view, &second_uniforms, &[&input, &work.view]);
        Ok(OpResult::Image)
    }
}

operator!("texture.convolve", Convolve);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn colour(g: &mut History, v: f32) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([v, v, v, 1.0]));
        c
    }

    /// The default kernel is the identity: the output is the input.
    #[test]
    fn the_identity_kernel_keeps_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.gradient");
        let n = add_node(&mut g, "texture.convolve");
        link(&mut g, source, n, "input");
        e.evaluate(g.graph(), 0.0, &[n, source]).unwrap();
        assert!(e.error(n).is_none(), "{:?}", e.error(n));
        let (src, out) = (e.read_rgba8(source).unwrap(), e.read_rgba8(n).unwrap());
        for (a, b) in src.as_raw().iter().zip(out.as_raw()) {
            assert!(approx_eq(*a, *b), "{a} != {b}");
        }
    }

    /// The edges kernel sums to zero: a flat image gives black.
    #[test]
    fn edges_of_a_flat_image_are_black() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let flat = colour(&mut g, 0.5);
        let n = add_node(&mut g, "texture.convolve");
        link(&mut g, flat, n, "input");
        param(&mut g, n, "preset", ParamValue::Int(3));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 10).0, [0, 0, 0, 255]);
    }

    /// Strength 0 gives the input back, even with a preset that changes the pixels.
    #[test]
    fn strength_zero_keeps_the_input_whatever_the_preset() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let flat = colour(&mut g, 0.25);
        let n = add_node(&mut g, "texture.convolve");
        link(&mut g, flat, n, "input");
        param(&mut g, n, "preset", ParamValue::Int(1));
        param(&mut g, n, "strength", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(10, 10).0;
        assert!(approx_eq(p[0], 64), "{p:?}");
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.convolve");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
