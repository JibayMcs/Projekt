//! `channels.lag`: each channel approaches its input exponentially (time constants `rise` and
//! `fall`, in seconds), never faster than `max_rise` or `max_fall` units per second (0: no
//! limit). The speed limit is what `channels.smoothing` (rise, fall and low-pass) cannot do.
//!
//! The response to a held input is computed exactly over each `dt` step: at the maximum speed
//! while the exponential would be faster, exponential afterwards. It does not depend on the frame
//! rate. A channel starts at its input value; when time goes backwards it starts over.

use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct Lag {
    state: Vec<(String, f32)>,
    time: Option<f32>,
}

/// Value after `dt` seconds going from `from` towards a held `target`.
fn approach(from: f32, target: f32, dt: f32, tau: f32, max_speed: f32) -> f32 {
    let gap = (target - from).abs();
    let direction = (target - from).signum();
    if gap == 0.0 {
        return target;
    }
    if tau <= 0.0 {
        return if max_speed > 0.0 && max_speed * dt < gap { from + direction * max_speed * dt } else { target };
    }
    // Distance to the target under which the exponential is slower than the limit.
    let knee = if max_speed > 0.0 { max_speed * tau } else { f32::INFINITY };
    let limited_time = if gap > knee { (gap - knee) / max_speed } else { 0.0 };
    if dt < limited_time {
        return from + direction * max_speed * dt;
    }
    target - direction * gap.min(knee) * (-(dt - limited_time) / tau).exp()
}

/// Time constant and maximum speed for a move from `from` to `target`.
fn settings(p: &Params<'_>, from: f32, target: f32) -> (f32, f32) {
    let (tau, speed) = if target > from { ("rise", "max_rise") } else { ("fall", "max_fall") };
    (p.float(tau).max(0.0), p.float(speed).max(0.0))
}

impl Operator for Lag {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if self.time.is_none_or(|prev| ctx.time < prev) {
            self.state.clear();
        }
        self.time = Some(ctx.time);
        let p = ctx.params;
        let output: Vec<(String, f32)> = ctx
            .channels("input")
            .iter()
            .map(|(name, target)| {
                let value = match self.state.iter().find(|(n, _)| n == name) {
                    None => *target,
                    Some((_, from)) => {
                        let (tau, speed) = settings(&p, *from, *target);
                        approach(*from, *target, ctx.dt, tau, speed)
                    }
                };
                (name.clone(), value)
            })
            .collect();
        self.state.clone_from(&output);
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.lag", Lag);

#[cfg(test)]
mod tests {
    use super::approach;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == "x").unwrap().1
    }

    #[test]
    fn speed_limit_then_exponential() {
        // Without limit: exponential. Without time constant: straight line.
        assert_approx_eq(approach(0.0, 1.0, 1.0, 1.0, 0.0), 1.0 - (-1.0f32).exp());
        assert_approx_eq(approach(1.0, 0.0, 0.5, 0.0, 0.5), 0.75);
        // Both: limited to 1 per second until 0.5 from the target (1.5 s), exponential afterwards.
        assert_approx_eq(approach(0.0, 2.0, 1.0, 0.5, 1.0), 1.0);
        assert_approx_eq(approach(0.0, 2.0, 2.0, 0.5, 1.0), 2.0 - 0.5 * (-1.0f32).exp());
        // One long step or two short ones: same value.
        let half = approach(0.0, 2.0, 1.2, 0.5, 1.0);
        assert_approx_eq(approach(half, 2.0, 0.8, 0.5, 1.0), approach(0.0, 2.0, 2.0, 0.5, 1.0));
    }

    #[test]
    fn rise_and_fall_are_separate() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let n = add_node(&mut g, "channels.lag");
        param(&mut g, n, "rise", ParamValue::Float(0.0));
        param(&mut g, n, "fall", ParamValue::Float(0.5));
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 0.5, &[n]).unwrap();
        assert_approx_eq(channel(&e, n), 1.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n), (-1.0f32).exp());
    }

    #[test]
    fn same_result_at_30_60_and_144_frames_per_second() {
        let Some(mut e) = engine() else { return };
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let c = add_node(&mut g, "channels.constant");
            param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
            let n = add_node(&mut g, "channels.lag");
            param(&mut g, n, "rise", ParamValue::Float(0.5));
            param(&mut g, n, "max_rise", ParamValue::Float(1.0));
            link(&mut g, c, n, "input");
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            param(&mut g, c, "channels", ParamValue::Text("x = 2".into()));
            for i in 1..=2 * frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[n]).unwrap();
            }
            assert_approx_eq(channel(&e, n), 2.0 - 0.5 * (-1.0f32).exp());
        }
    }
}
