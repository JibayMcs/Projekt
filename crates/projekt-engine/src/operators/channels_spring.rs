//! `channels.spring`: a damped spring (mass, stiffness, damping) follows each channel of the
//! input. Integrated with sub-steps of at most 1/240 s (more when the spring is stiff), so the
//! result does not depend on the frame rate. A channel is born at its input value (no
//! overshoot at start); when time goes backwards the springs restart from the input.

use crate::{Context, OpResult, Operator, Params, operator};

/// Largest sub-step, in seconds.
const MAX_SUBSTEP: f32 = 1.0 / 240.0;
/// Upper bound on the sub-steps of one frame (very stiff springs are then less accurate).
const MAX_SUBSTEPS: u32 = 10000;

#[derive(Clone)]
struct Spring {
    name: String,
    position: f32,
    velocity: f32,
}

#[derive(Default)]
struct SpringNode {
    state: Vec<Spring>,
    time: Option<f32>,
}

/// Stiffness, damping and mass, with the mass kept strictly positive.
fn constants(params: &Params<'_>) -> (f32, f32, f32) {
    (params.float("stiffness").max(0.0), params.float("damping").max(0.0), params.float("mass").max(1e-4))
}

/// Advances `(position, velocity)` by `dt` seconds towards `target` (semi-implicit Euler).
fn advance(position: f32, velocity: f32, target: f32, dt: f32, (stiffness, damping, mass): (f32, f32, f32)) -> (f32, f32) {
    let omega = (stiffness / mass).sqrt();
    let needed = (dt / MAX_SUBSTEP).ceil().max((dt * omega / 0.2).ceil());
    let steps = (needed.max(1.0) as u32).min(MAX_SUBSTEPS);
    let h = dt / steps as f32;
    let (mut x, mut v) = (position, velocity);
    for _ in 0..steps {
        let acceleration = (stiffness * (target - x) - damping * v) / mass;
        v += acceleration * h;
        x += v * h;
    }
    (x, v)
}

impl Operator for SpringNode {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let constants = constants(&ctx.params);
        let reset = self.time.is_none_or(|t| ctx.time < t);
        let mut next = Vec::new();
        let mut output = Vec::new();
        for (name, target) in ctx.channels("input") {
            let previous = if reset { None } else { self.state.iter().find(|s| &s.name == name) };
            let (position, velocity) = match previous {
                None => (*target, 0.0),
                Some(s) => advance(s.position, s.velocity, *target, ctx.dt, constants),
            };
            next.push(Spring { name: name.clone(), position, velocity });
            output.push((name.clone(), position));
        }
        self.state = next;
        self.time = Some(ctx.time);
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.spring", SpringNode);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn channel(e: &crate::Engine, n: projekt_graph::NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Undamped step response from 0 to 1: x(t) = 1 - cos(omega t), with omega = sqrt(k / m) = 2.
    #[test]
    fn undamped_step_follows_the_cosine() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let s = add_node(&mut g, "channels.spring");
        param(&mut g, s, "stiffness", ParamValue::Float(4.0));
        param(&mut g, s, "damping", ParamValue::Float(0.0));
        param(&mut g, s, "mass", ParamValue::Float(1.0));
        link(&mut g, c, s, "input");
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        let frames = 60;
        for i in 1..=frames {
            e.evaluate(g.graph(), i as f32 / frames as f32, &[s]).unwrap();
        }
        // The spring is born at 0 (first input) and sees the step to 1 before its first integration
        // step, so after one second of simulated time x(1) = 1 - cos(2).
        let expected = 1.0 - 2.0f32.cos();
        assert!((channel(&e, s, "x") - expected).abs() < 0.02, "{} != {expected}", channel(&e, s, "x"));
    }

    /// Critically damped (zeta = 1): no overshoot above the target.
    #[test]
    fn critical_damping_does_not_overshoot() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let s = add_node(&mut g, "channels.spring");
        param(&mut g, s, "stiffness", ParamValue::Float(100.0));
        param(&mut g, s, "damping", ParamValue::Float(20.0));
        link(&mut g, c, s, "input");
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        let mut peak = 0.0f32;
        for i in 1..=180 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[s]).unwrap();
            peak = peak.max(channel(&e, s, "x"));
        }
        assert!(peak <= 1.001, "overshoot {peak}");
        assert!((channel(&e, s, "x") - 1.0).abs() < 0.01);
    }

    /// Same damped response at 30, 60 and 144 frames per second.
    #[test]
    fn same_result_at_30_60_and_144_frames_per_second() {
        let Some(mut e) = engine() else { return };
        let mut results = Vec::new();
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let c = add_node(&mut g, "channels.constant");
            param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
            let s = add_node(&mut g, "channels.spring");
            param(&mut g, s, "stiffness", ParamValue::Float(50.0));
            param(&mut g, s, "damping", ParamValue::Float(4.0));
            link(&mut g, c, s, "input");
            e.evaluate(g.graph(), 0.0, &[s]).unwrap();
            param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
            for i in 1..=frame_rate / 2 {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[s]).unwrap();
            }
            results.push(channel(&e, s, "x"));
        }
        for (frame_rate, r) in [30, 60, 144].iter().zip(&results) {
            assert!((r - results[1]).abs() < 1e-2, "{frame_rate} i/s : {r}, 60 i/s : {}", results[1]);
        }
    }
}
