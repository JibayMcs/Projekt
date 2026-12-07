//! `texture.switch`: shows one of eight inputs, with an optional cross-fade between two inputs.
//!
//! The index is an integer parameter: a bound channel is rounded by the engine. When it changes
//! and `fade` > 0, the previous input fades out over `fade` seconds (progress advances with
//! `dt`, so the duration does not depend on the frame rate). Only the chosen input (and the
//! one fading out) is needed: the engine evaluates the upstream nodes of these inputs alone
//! (see `Operator::needed_inputs`).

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

    /// The selected input, and the one fading out: the one just left when this frame starts a
    /// cross-fade (same rule as [`Switch::step`]), or the one of a cross-fade in progress.
    fn needed_inputs(&self, params: &crate::Params<'_>) -> Option<Vec<String>> {
        let index = params.int("index").clamp(0, INPUTS as i32 - 1) as usize;
        let mut ports = vec![format!("input_{index}")];
        if let Some(c) = self.current
            && c != index
            && params.float("fade") > 0.0
        {
            ports.push(format!("input_{c}"));
        }
        if let Some(f) = self.from {
            ports.push(format!("input_{f}"));
        }
        Some(ports)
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
    use projekt_graph::{Binding, Command, Graph, History, NodeId, ParamValue};

    /// Switch `s` with three colour inputs (`inputs[i]` on `input_i`, red 0.2, 0.6 and 1.0).
    fn setup_inputs(g: &mut History) -> (NodeId, Vec<NodeId>) {
        let s = add_node(g, "texture.switch");
        let mut inputs = vec![];
        for (i, r) in [0.2f32, 0.6, 1.0].into_iter().enumerate() {
            let c = add_node(g, "texture.color");
            param(g, c, "color", ParamValue::Color([r, 0.0, 0.0, 1.0]));
            link(g, c, s, &format!("input_{i}"));
            inputs.push(c);
        }
        (s, inputs)
    }

    fn setup(g: &mut History) -> NodeId {
        setup_inputs(g).0
    }

    fn red(e: &crate::Engine, n: NodeId) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(10, 10).0[0]
    }

    /// True if the node was evaluated during the frame (recomputed or reused).
    fn walked(r: &crate::EvalReport, n: NodeId) -> bool {
        r.recomputed.contains(&n) || r.reused.contains(&n)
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

    #[test]
    fn only_the_selected_input_is_evaluated() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (s, inputs) = setup_inputs(&mut g);
        let r = e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(walked(&r, s) && walked(&r, inputs[0]));
        assert!(!walked(&r, inputs[1]) && !walked(&r, inputs[2]), "unselected inputs are not evaluated");
        // Nothing else to evaluate: the next frame reuses the selected input.
        let r = e.evaluate(g.graph(), 0.1, &[s]).unwrap();
        assert!(!walked(&r, inputs[1]) && !walked(&r, inputs[2]));
    }

    #[test]
    fn switching_the_index_evaluates_the_new_input_in_the_same_frame() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (s, inputs) = setup_inputs(&mut g);
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        param(&mut g, s, "index", ParamValue::Int(2));
        let r = e.evaluate(g.graph(), 1.0, &[s]).unwrap();
        assert!(r.recomputed.contains(&inputs[2]), "the new input is evaluated in this frame");
        assert!(!walked(&r, inputs[0]), "no fade: the previous input is not needed any more");
        assert!(approx_eq(red(&e, s), 255), "no stale frame: {}", red(&e, s));
    }

    #[test]
    fn the_outgoing_input_stays_evaluated_during_the_fade() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (s, inputs) = setup_inputs(&mut g);
        param(&mut g, s, "fade", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        param(&mut g, s, "index", ParamValue::Int(2));
        let r = e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(walked(&r, inputs[0]) && walked(&r, inputs[2]), "both ends of the cross-fade");
        assert!(!walked(&r, inputs[1]));
        let r = e.evaluate(g.graph(), 0.5, &[s]).unwrap();
        assert!(walked(&r, inputs[0]), "the outgoing input is evaluated until the fade ends");
        // The frame that ends the fade still walks the outgoing input (its end is only known from
        // `dt`, during `evaluate`); the following frame does not.
        // The frame that ends the fade still walks the outgoing input (its end is only known from
        // `dt`, during `evaluate`); the following frame does not.
        let r = e.evaluate(g.graph(), 2.0, &[s]).unwrap();
        assert!(walked(&r, inputs[0]), "the frame ending the fade");
        assert!(approx_eq(red(&e, s), 255));
        let r = e.evaluate(g.graph(), 2.5, &[s]).unwrap();
        assert!(!walked(&r, inputs[0]), "fade over: the outgoing input is no longer evaluated");
        assert!(approx_eq(red(&e, s), 255));
    }

    #[test]
    fn a_node_still_needed_by_another_path_or_an_output_is_evaluated() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (s, inputs) = setup_inputs(&mut g);
        // Second switch, selecting `inputs[1]` (unselected by `s`); `inputs[2]` is an output.
        let s2 = add_node(&mut g, "texture.switch");
        link(&mut g, inputs[1], s2, "input_0");
        let r = e.evaluate(g.graph(), 0.0, &[s, s2, inputs[2]]).unwrap();
        assert!(walked(&r, inputs[0]), "selected by s");
        assert!(walked(&r, inputs[1]), "selected by s2: reached through another path");
        assert!(walked(&r, inputs[2]), "an output itself");
        assert!(walked(&r, s2));
    }

    #[test]
    fn a_channel_bound_index_selects_the_input_of_the_same_frame() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (s, inputs) = setup_inputs(&mut g);
        let ch = add_node(&mut g, "channels.constant");
        param(&mut g, ch, "channels", ParamValue::Text("sel = 0".into()));
        g.apply(Command::BindParam { node: s, param: "index".into(), binding: Binding::new(ch, "sel") }).unwrap();
        let r = e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(walked(&r, inputs[0]) && !walked(&r, inputs[1]) && !walked(&r, inputs[2]));
        assert!(approx_eq(red(&e, s), 51));
        // The channel moves to 2: the input is evaluated in the frame of the change.
        param(&mut g, ch, "channels", ParamValue::Text("sel = 2".into()));
        let r = e.evaluate(g.graph(), 1.0, &[s]).unwrap();
        assert!(r.recomputed.contains(&inputs[2]), "new input evaluated at once");
        assert!(!walked(&r, inputs[1]));
        assert!(approx_eq(red(&e, s), 255), "no stale frame: {}", red(&e, s));
    }
}
