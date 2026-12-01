//! `texture.blur`: separable Gaussian blur in two passes (horizontal then vertical),
//! or directional blur in a single pass along an angle.

use crate::{Context, Operator, Params, OpResult, NodeTexture, Uniforms, header, operator};

// u.p.xy = step of one sample in uv coordinates, u.p.z = number of samples on each side.
// The weights are Gaussian (standard deviation = one third of the radius); the average is
// weighted by alpha so that transparent areas do not darken the edges.
const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = max(i32(u.p.z), 1);
    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    var weights = 0.0;
    for (var i = -n; i <= n; i++) {
        let t = f32(i) / f32(n);
        let w = exp(-4.5 * t * t);
        let c = textureSampleLevel(input, smp, in.uv + f32(i) * u.p.xy, 0.0);
        rgb += w * c.rgb * c.a;
        alpha += w * c.a;
        weights += w;
    }
    return vec4<f32>(rgb / max(alpha, 1e-6), alpha / weights);
}
"#;

/// Samples on each side of the center, according to the quality.
const SAMPLES: [i32; 4] = [4, 8, 16, 32];

#[derive(Default)]
struct Blur {
    /// Result of the first pass, kept from one frame to the next.
    work: Option<NodeTexture>,
}

fn step(radius: f32, n: i32, dir: [f32; 2], width: u32, height: u32) -> [f32; 4] {
    let pixels = radius / n as f32;
    [pixels * dir[0] / width as f32, pixels * dir[1] / height as f32, n as f32, 0.0]
}

impl Operator for Blur {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        false
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline = ctx.pipeline("texture.blur", &["input"], || format!("{}{}", header(&["input"]), FRAGMENT))?;
        let radius = ctx.params.float("radius").max(0.0);
        let n = SAMPLES[ctx.params.int("quality").clamp(0, 3) as usize];
        let input = ctx.view_or_empty("input");
        let (l, h) = (output.width, output.height);
        if ctx.params.bool("directional") {
            let a = ctx.params.float("angle").to_radians();
            let u = Uniforms::p(step(radius, n, [a.cos(), -a.sin()], l, h));
            ctx.draw(&pipeline, &output.view, &u, &[&input]);
            return Ok(OpResult::Image);
        }
        let same = |t: &NodeTexture| (t.width, t.height, t.format) == (l, h, output.format);
        if !self.work.as_ref().is_some_and(same) {
            self.work = Some(ctx.create_texture(l, h, output.format));
        }
        let work = self.work.as_ref().expect("work texture");
        ctx.draw(&pipeline, &work.view, &Uniforms::p(step(radius, n, [1.0, 0.0], l, h)), &[&input]);
        ctx.draw(&pipeline, &output.view, &Uniforms::p(step(radius, n, [0.0, 1.0], l, h)), &[&work.view]);
        Ok(OpResult::Image)
    }
}

operator!("texture.blur", Blur);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Small white 2x2 pixel square at the center of a 64x36 image, on a black background.
    fn point(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let d = abs(uv - vec2<f32>(0.5)); \
                 let v = select(0.0, 1.0, d.x < 1.0 / 64.0 && d.y < 1.0 / 36.0); return vec4<f32>(v, v, v, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn red(img: &image::RgbaImage, x: u32, y: u32) -> u8 {
        img.get_pixel(x, y).0[0]
    }

    #[test]
    fn a_point_spreads_in_both_directions() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = add_node(&mut g, "texture.blur");
        param(&mut g, f, "radius", ParamValue::Float(6.0));
        link(&mut g, p, f, "input");
        e.evaluate(g.graph(), 0.0, &[p, f]).unwrap();
        assert_eq!(e.error(f), None);
        let sharp = e.read_rgba8(p).unwrap();
        assert_eq!(red(&sharp, 31, 17), 255);
        assert_eq!(red(&sharp, 28, 17), 0);
        let blurred = e.read_rgba8(f).unwrap();
        assert!(red(&blurred, 31, 17) < 255 && red(&blurred, 31, 17) > 0, "the center must fade");
        assert!(red(&blurred, 28, 17) > 0, "horizontal spread");
        assert!(red(&blurred, 31, 14) > 0, "vertical spread");
        assert!(red(&blurred, 34, 20) > 0, "diagonal spread (two passes)");
        assert_eq!(red(&blurred, 0, 0), 0, "far from the point, nothing");
        // The further away, the less light.
        assert!(red(&blurred, 29, 17) >= red(&blurred, 27, 17));
    }

    #[test]
    fn a_zero_radius_changes_nothing() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = add_node(&mut g, "texture.blur");
        param(&mut g, f, "radius", ParamValue::Float(0.0));
        link(&mut g, p, f, "input");
        e.evaluate(g.graph(), 0.0, &[p, f]).unwrap();
        assert_eq!(e.read_rgba8(p).unwrap(), e.read_rgba8(f).unwrap());
    }

    #[test]
    fn directional_blur_follows_the_angle() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = add_node(&mut g, "texture.blur");
        param(&mut g, f, "radius", ParamValue::Float(6.0));
        param(&mut g, f, "directional", ParamValue::Bool(true));
        link(&mut g, p, f, "input");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        let h = e.read_rgba8(f).unwrap();
        assert!(red(&h, 28, 17) > 0 && red(&h, 31, 14) == 0, "angle 0: horizontal only");
        param(&mut g, f, "angle", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        let v = e.read_rgba8(f).unwrap();
        assert!(red(&v, 31, 14) > 0 && red(&v, 28, 17) == 0, "angle 90: vertical only");
    }
}
