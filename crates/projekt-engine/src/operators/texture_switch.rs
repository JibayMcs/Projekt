//! `texture.switch`: shows one of eight inputs, with an optional cross-fade between two inputs.
//!
//! The index is an integer parameter: a bound channel is rounded by the engine. When it changes
//! and `fade` > 0, the previous input fades out over `fade` seconds (progress advances with
//! `dt`, so the duration does not depend on the frame rate). Only the chosen input (and the
//! one fading out) is read by the node; the engine itself still evaluates every linked
//! upstream node, since evaluation order is computed from the links.

use crate::{Context, Operator, OpResult, Uniforms, header, operator};

const INPUTS: usize = 8;

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return mix(textureSampleLevel(a, smp, in.uv, 0.0), textureSampleLevel(b, smp, in.uv, 0.0), u.p.x);
}
"#;

#[derive(Default)]
struct Switch {
    /// Input currently chosen.
    current: Option<usize>,
    /// Input fading out, and progress (0..1) of the cross-fade towards `current`.
    from: Option<usize>,
    progress: f32,
}

impl Switch {
    /// Updates the cross-fade state for the requested `index`.
    fn step(&mut self, index: usize, fade: f32, dt: f32) {
        match self.current {
            None => self.current = Some(index),
            Some(c) if c != index => {
                self.from = (fade > 0.0).then_some(c);
                self.progress = 0.0;
                self.current = Some(index);
            }
            _ => {}
        }
        if self.from.is_some() {
            self.progress += if fade > 0.0 { dt / fade } else { 1.0 };
            if self.progress >= 1.0 {
                self.from = None;
            }
        }
    }
}

impl Operator for Switch {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        self.from.is_some()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline = ctx.pipeline("texture.switch", &["a", "b"], || format!("{}{}", header(&["a", "b"]), FRAGMENT))?;
        let index = ctx.params.int("index").clamp(0, INPUTS as i32 - 1) as usize;
        self.step(index, ctx.params.float("fade"), ctx.dt);
        let to = ctx.view_or_empty(&format!("input_{index}"));
        let (from, factor) = match self.from {
            Some(f) => (ctx.view_or_empty(&format!("input_{f}")), self.progress.clamp(0.0, 1.0)),
            None => (to.clone(), 1.0),
        };
        ctx.draw(&pipeline, &output.view, &Uniforms::p([factor, 0.0, 0.0, 0.0]), &[&from, &to]);
        Ok(OpResult::Image)
    }
}

operator!("texture.switch", Switch);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn setup(g: &mut History) -> projekt_graph::NodeId {
        let s = add_node(g, "texture.switch");
        for (i, r) in [0.2f32, 0.6, 1.0].into_iter().enumerate() {
            let c = add_node(g, "texture.color");
            param(g, c, "color", ParamValue::Color([r, 0.0, 0.0, 1.0]));
            link(g, c, s, &format!("input_{i}"));
        }
        s
    }

    fn red(e: &crate::Engine, n: projekt_graph::NodeId) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(10, 10).0[0]
    }

    #[test]
    fn the_index_selects_the_input() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = setup(&mut g);
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(approx_eq(red(&e, s), 51));
        param(&mut g, s, "index", ParamValue::Int(1));
        e.evaluate(g.graph(), 1.0, &[s]).unwrap();
        assert!(approx_eq(red(&e, s), 153));
        param(&mut g, s, "index", ParamValue::Int(2));
        e.evaluate(g.graph(), 2.0, &[s]).unwrap();
        assert!(approx_eq(red(&e, s), 255));
        // Unlinked input: transparent.
        param(&mut g, s, "index", ParamValue::Int(5));
        e.evaluate(g.graph(), 3.0, &[s]).unwrap();
        assert_eq!(red(&e, s), 0);
    }

    #[test]
    fn the_cross_fade_follows_the_duration_not_the_frame_count() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = setup(&mut g);
        param(&mut g, s, "fade", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        param(&mut g, s, "index", ParamValue::Int(2));
        // Switching frame: progress 0 (dt = 0 is not yet elapsed time on the change itself).
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        e.evaluate(g.graph(), 0.5, &[s]).unwrap();
        // Half way between 0.2 and 1.0 = 0.6 (153).
        assert!(red(&e, s).abs_diff(153) <= 2, "{}", red(&e, s));
        e.evaluate(g.graph(), 1.5, &[s]).unwrap();
        assert!(approx_eq(red(&e, s), 255));
    }
}
