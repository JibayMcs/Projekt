//! `texture.feedback`: previous frame (n-1) of a target node, without a cycle in the graph.
//!
//! With a target located downstream (classic case: feedback, transform, composite,
//! target = composite), the engine evaluates the feedback before the target: the target's
//! texture still holds its image from the end of the previous frame, which is copied. Without
//! a target (or if the target is already evaluated), the operator keeps in its state a copy of
//! the source image (the target, otherwise its input) and returns it on the next frame. The
//! first frame (and as long as "reset" is checked) is the input.
//!
//! "Persistence (seconds)" > 0: the previous image is attenuated (RGB multiplied by
//! exp(-dt / persistence)), so a trail lasts the same time at 30 or 144 fps. At 0, no
//! attenuation: persistence then depends on the downstream nodes and on the frame count.

use projekt_graph::NodeId;

use crate::{Context, Operator, Params, OpResult, NodeTexture, Uniforms, header, operator};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(input, smp, in.uv, 0.0);
    return vec4<f32>(c.rgb * u.p.x, c.a);
}
"#;

#[derive(Default)]
struct Feedback {
    /// Previous image of the source (target already evaluated, or input).
    state: Option<NodeTexture>,
    /// The state holds an image to return.
    valid: bool,
}

impl Operator for Feedback {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline =
            ctx.pipeline("texture.feedback", &["input"], || format!("{}{}", header(&["input"]), FRAGMENT))?;
        // Plain copy (state, input); previous image attenuated according to the elapsed time.
        let u = Uniforms::p([1.0, 0.0, 0.0, 0.0]);
        let attenuated = Uniforms::p([attenuation(ctx.params.float("persistence"), ctx.dt), 0.0, 0.0, 0.0]);
        let reset = ctx.params.bool("reset");
        let target = Some(ctx.params.int("target")).filter(|c| *c > 0).map(|c| NodeId(c as u64));
        let input = ctx.view_or_empty("input");

        // Downstream target: its texture still holds image n-1.
        if let Some(c) = target.filter(|c| ctx.pending(*c)) {
            let previous = if reset { None } else { ctx.previous_texture(c).map(|t| t.view.clone()) };
            match &previous {
                Some(p) => ctx.draw(&pipeline, &output.view, &attenuated, &[p]),
                None => ctx.draw(&pipeline, &output.view, &u, &[&input]),
            }
            return Ok(OpResult::Image);
        }

        // Otherwise: state owned by the node.
        let (l, h, f) = (output.width, output.height, output.format);
        if !self.state.as_ref().is_some_and(|t| (t.width, t.height, t.format) == (l, h, f)) {
            self.state = Some(ctx.create_texture(l, h, f));
            self.valid = false;
        }
        let state = self.state.as_ref().expect("feedback state");
        let source = target.and_then(|c| ctx.node_texture(c)).map_or_else(|| input.clone(), |t| t.view.clone());
        if self.valid && !reset {
            ctx.draw(&pipeline, &output.view, &attenuated, &[&state.view]);
        } else {
            ctx.draw(&pipeline, &output.view, &u, &[&input]);
        }
        ctx.draw(&pipeline, &state.view, &u, &[&source]);
        self.valid = true;
        Ok(OpResult::Image)
    }
}

/// Factor applied to the previous image: exp(-dt / persistence), 1 if the persistence is zero
/// (historical behavior, per frame) or if time has not advanced.
fn attenuation(persistence: f32, dt: f32) -> f32 {
    if persistence > 0.0 && dt > 0.0 { (-dt / persistence).exp() } else { 1.0 }
}

operator!("texture.feedback", Feedback);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn red(e: &crate::Engine, n: projekt_graph::NodeId) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(10, 10).0[0]
    }

    fn color(g: &mut History, n: projekt_graph::NodeId, r: f32) {
        param(g, n, "color", ParamValue::Color([r, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn without_target_frame_n_is_the_input_of_n_minus_1() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let r = add_node(&mut g, "texture.feedback");
        link(&mut g, c, r, "input");
        color(&mut g, c, 0.2);
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert!(approx_eq(red(&e, r), 51), "first frame: the input");
        color(&mut g, c, 0.6);
        e.evaluate(g.graph(), 1.0, &[r]).unwrap();
        assert!(approx_eq(red(&e, r), 51), "frame 1: the input of frame 0");
        color(&mut g, c, 1.0);
        e.evaluate(g.graph(), 2.0, &[r]).unwrap();
        assert!(approx_eq(red(&e, r), 153), "frame 2: the input of frame 1");
        // Reset: back to the current input.
        param(&mut g, r, "reset", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.0, &[r]).unwrap();
        assert!(approx_eq(red(&e, r), 255));
    }

    /// Feedback -> composite (with a source) -> target: each frame keeps half of the previous
    /// one, hence trails that fade out (1, 0.5, 0.25...).
    #[test]
    fn the_classic_chain_produces_trails() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.color");
        let r = add_node(&mut g, "texture.feedback");
        let c = add_node(&mut g, "texture.composite");
        param(&mut g, c, "opacity", ParamValue::Float(0.5));
        link(&mut g, s, r, "input");
        link(&mut g, r, c, "bottom");
        link(&mut g, s, c, "top");
        param(&mut g, r, "target", ParamValue::Int(c.0 as i32));
        color(&mut g, s, 1.0);
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(approx_eq(red(&e, c), 255), "frame 0");
        color(&mut g, s, 0.0);
        e.evaluate(g.graph(), 1.0, &[c]).unwrap();
        assert!(approx_eq(red(&e, c), 128), "frame 1: trail at half");
        e.evaluate(g.graph(), 2.0, &[c]).unwrap();
        assert!(approx_eq(red(&e, c), 64), "frame 2: trail at a quarter");
        e.evaluate(g.graph(), 3.0, &[c]).unwrap();
        assert!(approx_eq(red(&e, c), 32), "frame 3");
        // Reset restarts from the source.
        color(&mut g, s, 0.0);
        param(&mut g, r, "reset", ParamValue::Bool(true));
        e.evaluate(g.graph(), 4.0, &[c]).unwrap();
        assert!(approx_eq(red(&e, c), 0));
    }

    #[test]
    fn attenuation_depends_only_on_the_duration() {
        assert_eq!(super::attenuation(0.0, 1.0 / 60.0), 1.0, "zero persistence: per frame");
        assert_eq!(super::attenuation(0.5, 0.0), 1.0, "frozen time: nothing fades");
        // Two 1/60 s steps equal one 1/30 s step.
        let a60 = super::attenuation(0.5, 1.0 / 60.0).powi(2);
        let a30 = super::attenuation(0.5, 1.0 / 30.0);
        assert!((a60 - a30).abs() < 1e-6, "{a60} != {a30}");
    }

    /// Trail of the classic chain (composite "Éclaircir", opacity 1) after half a second
    /// of black source, evaluated at `fps` frames per second.
    fn trail_after_half_a_second(e: &mut crate::Engine, fps: u32) -> u8 {
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.color");
        let r = add_node(&mut g, "texture.feedback");
        let c = add_node(&mut g, "texture.composite");
        param(&mut g, c, "mode", ParamValue::Int(7));
        link(&mut g, s, r, "input");
        link(&mut g, r, c, "bottom");
        link(&mut g, s, c, "top");
        param(&mut g, r, "target", ParamValue::Int(c.0 as i32));
        param(&mut g, r, "persistence", ParamValue::Float(0.5));
        color(&mut g, s, 1.0);
        let t0 = 100.0;
        e.evaluate(g.graph(), t0, &[c]).unwrap();
        color(&mut g, s, 0.0);
        for i in 1..=fps / 2 {
            e.evaluate(g.graph(), t0 + i as f32 / fps as f32, &[c]).unwrap();
        }
        red(e, c)
    }

    #[test]
    fn persistence_gives_the_same_trail_at_30_and_60_fps() {
        let Some(mut e) = engine() else { return };
        let a30 = trail_after_half_a_second(&mut e, 30);
        let Some(mut e) = engine() else { return };
        let a60 = trail_after_half_a_second(&mut e, 60);
        // exp(-0.5 / 0.5) = 0.37, i.e. 94 out of 255.
        assert!(a30.abs_diff(94) <= 2, "30 fps: {a30}");
        assert!(a60.abs_diff(94) <= 2, "60 fps: {a60}");
        assert!(a30.abs_diff(a60) <= 2, "30 fps: {a30}, 60 fps: {a60}");
    }

    #[test]
    fn an_unknown_target_behaves_like_no_target() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        let r = add_node(&mut g, "texture.feedback");
        link(&mut g, c, r, "input");
        param(&mut g, r, "target", ParamValue::Int(9999));
        color(&mut g, c, 0.2);
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        color(&mut g, c, 0.6);
        e.evaluate(g.graph(), 1.0, &[r]).unwrap();
        assert!(approx_eq(red(&e, r), 51));
    }
}
